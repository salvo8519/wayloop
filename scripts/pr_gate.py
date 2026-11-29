"""The gate of a pull request, run before it is opened: the checks of CI that `just check` cannot
run, because they read the title, the body, the labels or the base of the pull request.

    uv run just pr check --title "<header>" --body <file> [--base origin/main] [--label <name>]
    uv run just pr open --title "<header>" --body <file> [--base origin/main] [--label <name>]
        [--draft]
    uv run just pr update --number <n> --body <file> [--title "<header>"]
    uv run python scripts/pr_gate.py fragment --base origin/main   # the CI step of the fragment

`check` runs, in order, and stops at the first step that fails:

1. title and branch conventions, with the linked issue (`conventions.check_pull_request`);
2. the roadmap with the body (`roadmap.problems_of`, as `roadmap.py check --pr-body`);
3. the release fragment: a change under `crates/<crate>/src/` or `schemas/` needs a fragment in
   `changes/` (`towncrier check` against the base), unless the label `no-release-note` is
   passed; CI runs this very step (`fragment`), so the rule has one source;
4. Clippy as CI runs it, on every target, with the toolchain pinned in `rust-toolchain.toml`;
   when that toolchain cannot be installed, with the installed one, and the output says so.

`open` and `update` send the pull request to GitHub (`gh api`) only after `check` passes, and
only when the branch is pushed and the working tree holds no uncommitted change. The branch is
always the current one.
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import tomllib
from collections.abc import Callable, Sequence
from pathlib import Path

import _git
import _github
from _labels import NO_RELEASE_NOTE, label_names
from conventions import check_pull_request

import roadmap

ROOT = Path(__file__).resolve().parents[1]
TOOLCHAIN_FILE = ROOT / "rust-toolchain.toml"
DEFAULT_BASE = "origin/main"
REMOTE = "origin"
# The changes that users see, which need a release fragment (docs/en/project/conventions.md).
USER_FACING = re.compile(r"^(crates/[^/]+/src/|schemas/)")
# The command of CI and of `just rust`; a test keeps the three equal.
CLIPPY = ("cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings")
# rustup marks the default toolchain in `rustup toolchain list` with this suffix.
DEFAULT_MARK = "(default)"
# Installing the pinned toolchain stops after this many seconds: a network that refuses the
# download often hangs instead of failing.
INSTALL_TIMEOUT = 600


def run(command: Sequence[str], env: dict[str, str] | None = None) -> int:
    """Exit code of `command`, run at the root with its output shown as it comes."""
    return subprocess.run(list(command), cwd=ROOT, env=env, check=False).returncode


def current_branch() -> str:
    return _git.output("rev-parse", "--abbrev-ref", "HEAD", cwd=ROOT)


# ---- the steps


def conventions_problems(title: str, branch: str, body: str, labels: list[str]) -> list[str]:
    """Title, branch, labels and linked issue, as the workflow PR hygiene checks them. The author
    is a person: bots do not open pull requests with this gate."""
    return check_pull_request(title, branch, body, labels, author="")


def roadmap_problems(body: str) -> list[str]:
    """The roadmap with the body, as `roadmap.py check --pr-body` reads them."""
    return roadmap.problems_of(roadmap.load(), body)


def first_user_facing(paths: Sequence[str]) -> str | None:
    """The first path that users see, or None."""
    return next((p for p in paths if USER_FACING.match(p)), None)


def fragment_problems(base: str, labels: Sequence[str]) -> list[str]:
    """The release fragment rule against `base`: towncrier finds a new fragment when the branch
    changes what users see, unless the label `no-release-note` waives it."""
    if NO_RELEASE_NOTE in labels:
        print(f"Release fragment waived by the label {NO_RELEASE_NOTE}.")
        return []
    paths = _git.changed(base, cwd=ROOT)
    first = first_user_facing(paths)
    if first is None:
        print("No user-facing source changes.")
        return []
    if run([sys.executable, "-m", "towncrier", "check", "--compare-with", base]) == 0:
        return []
    return [
        f"the branch changes what users see ({first}, and every path under crates/<crate>/src/"
        f" or schemas/ in `git diff --name-only {base}...HEAD`) without a fragment: add"
        f" changes/<issue>.<type>.md (changes/README.md), or pass --label {NO_RELEASE_NOTE}"
        " when the change is not visible to users."
    ]


def pinned_toolchain() -> str:
    """The channel of `rust-toolchain.toml`."""
    data = tomllib.loads(TOOLCHAIN_FILE.read_text(encoding="utf-8"))
    return str(data["toolchain"]["channel"])


def _is(name: str, channel: str) -> bool:
    """Whether the toolchain `name` (`1.97.0-x86_64-unknown-linux-gnu`) is `channel`."""
    return name == channel or name.startswith(f"{channel}-")


def clippy_toolchain(
    pinned: str, environment: str | None, installed: Sequence[str] | None
) -> tuple[str | None, str | None]:
    """The toolchain to set in RUSTUP_TOOLCHAIN (None: leave the environment as it is) and the
    note to print when Clippy will not run with the pinned one. `installed` is the output of
    `rustup toolchain list`, one toolchain per line, after an attempt to install the pinned one;
    None when rustup is not installed."""
    differs = "CI runs the pinned toolchain and may find lints that this run does not."
    if installed is None:
        return None, (
            "rustup is not installed: Clippy runs with the cargo on PATH, which this gate"
            f" cannot compare with the pinned {pinned}. {differs}"
        )
    if environment:
        if _is(environment, pinned):
            return None, None
        return None, (
            f"Clippy runs with RUSTUP_TOOLCHAIN={environment}, not the pinned {pinned}"
            f" of rust-toolchain.toml. {differs}"
        )
    names = [line.split()[0] for line in installed if line.split()]
    if any(_is(name, pinned) for name in names):
        return None, None
    if not names:
        return None, (
            f"The pinned toolchain {pinned} is not installed and rustup lists no toolchain;"
            " Clippy runs with whatever cargo rustup provides."
        )
    marked = [line.split()[0] for line in installed if DEFAULT_MARK in line]
    chosen = marked[0] if marked else names[0]
    return chosen, (
        f"The pinned toolchain {pinned} is not installed and could not be installed here;"
        f" Clippy runs with the installed {chosen}. {differs}"
    )


def installed_toolchains() -> list[str]:
    """`rustup toolchain list`, after one attempt to install the pinned toolchain with Clippy;
    a failed attempt is reported by the note of `clippy_toolchain`, never hidden."""
    pinned = pinned_toolchain()
    try:
        subprocess.run(
            ["rustup", "toolchain", "install", pinned, "--profile", "minimal", "-c", "clippy"],
            cwd=ROOT,
            capture_output=True,
            check=False,
            timeout=INSTALL_TIMEOUT,
        )
    except subprocess.TimeoutExpired:
        print(f"Installing the toolchain {pinned} took more than {INSTALL_TIMEOUT} seconds.")
    out = subprocess.run(
        ["rustup", "toolchain", "list"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    return out.stdout.splitlines() if out.returncode == 0 else []


def clippy_problems() -> list[str]:
    """Clippy as CI runs it, with the pinned toolchain or, when it cannot be installed, with the
    installed one, said in a note."""
    pinned = pinned_toolchain()
    env = dict(os.environ)
    environment = env.get("RUSTUP_TOOLCHAIN")
    rustup = environment is not None or shutil.which("rustup") is not None
    installed = installed_toolchains() if rustup and not environment else []
    toolchain, note = clippy_toolchain(pinned, environment, installed if rustup else None)
    if toolchain is not None:
        env["RUSTUP_TOOLCHAIN"] = toolchain
    if note:
        print(f"Note: {note}")
    if run(CLIPPY, env=env) == 0:
        return []
    return [f"`{' '.join(CLIPPY)}` failed: fix the lints above (CI runs it with {pinned})."]


# ---- the gate


def check(title: str, branch: str, body: str, base: str, labels: list[str]) -> bool:
    """Every step in order; stops at the first that fails, with its problems."""
    steps: list[tuple[str, Callable[[], list[str]]]] = [
        (
            "Title, branch and linked issue",
            lambda: conventions_problems(title, branch, body, labels),
        ),
        ("Roadmap with the body", lambda: roadmap_problems(body)),
        ("Release note fragment", lambda: fragment_problems(base, labels)),
        ("Clippy on every target", clippy_problems),
    ]
    for number, (name, step) in enumerate(steps, start=1):
        print(f"[{number}/{len(steps)}] {name}")
        problems = step()
        if problems:
            print(f"Pull request gate failed at step {number}, {name}:")
            for problem in problems:
                print(f"  - {problem}")
            return False
    print(f"Pull request gate passed for {branch} against {base}.")
    return True


def publish_problems(branch: str) -> list[str]:
    """What keeps the pull request from holding what was checked: uncommitted changes, or a
    branch not pushed as it is."""
    problems = []
    dirty = _git.changed(untracked=True, cwd=ROOT)
    if dirty:
        problems.append(
            f"the working tree has {len(dirty)} uncommitted path(s) (first: {dirty[0]}; see"
            " `git status`), which the pull request would not hold: commit or stash them."
        )
    head = _git.output("rev-parse", "HEAD", cwd=ROOT)
    pushed = _git.output("rev-parse", "--verify", "-q", f"refs/remotes/{REMOTE}/{branch}", cwd=ROOT)
    if head != pushed:
        problems.append(
            f"{REMOTE}/{branch} is not HEAD: push the branch first (git push -u origin HEAD)."
        )
    return problems


def _refuse(problems: list[str]) -> int:
    print("Nothing sent to GitHub:")
    for problem in problems:
        print(f"  - {problem}")
    return 1


def open_pull_request(
    title: str, branch: str, body: str, base: str, labels: list[str], draft: bool
) -> int:
    if not check(title, branch, body, base, labels):
        return 1
    if problems := publish_problems(branch):
        return _refuse(problems)
    repo = _github.repository()
    payload = {
        "title": title,
        "head": branch,
        "base": base.removeprefix(f"{REMOTE}/"),
        "body": body,
        "draft": draft,
    }
    pull = _github.api(f"repos/{repo}/pulls", method="POST", payload=payload)
    if labels:
        _github.api(
            f"repos/{repo}/issues/{pull['number']}/labels",
            method="POST",
            payload={"labels": labels},
        )
    print(f"Opened pull request #{pull['number']}: {pull['html_url']}")
    return 0


def update_pull_request(number: int, branch: str, body: str, title: str | None) -> int:
    repo = _github.repository()
    pull = _github.api(f"repos/{repo}/pulls/{number}")
    head = pull["head"]["ref"]
    if head != branch:
        return _refuse([f"pull request #{number} is the branch {head}, not the current {branch}."])
    base = f"{REMOTE}/{pull['base']['ref']}"
    labels = sorted(label_names(pull))
    if not check(title or pull["title"], branch, body, base, labels):
        return 1
    if problems := publish_problems(branch):
        return _refuse(problems)
    payload = {"body": body} if title is None else {"body": body, "title": title}
    _github.api(f"repos/{repo}/pulls/{number}", method="PATCH", payload=payload)
    print(f"Updated pull request #{number}.")
    return 0


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    sub = parser.add_subparsers(dest="cmd", required=True)
    for name in ("check", "open"):
        p = sub.add_parser(name)
        p.add_argument("--title", required=True)
        p.add_argument("--body", type=Path, required=True, metavar="FILE")
        p.add_argument("--base", default=DEFAULT_BASE)
        p.add_argument("--label", action="append", default=[])
        if name == "open":
            p.add_argument("--draft", action="store_true")
    u = sub.add_parser("update")
    u.add_argument("--number", type=int, required=True)
    u.add_argument("--body", type=Path, required=True, metavar="FILE")
    u.add_argument("--title")
    f = sub.add_parser("fragment")
    f.add_argument("--base", default=DEFAULT_BASE)
    f.add_argument("--label", action="append", default=[])
    args = parser.parse_args(argv)

    if args.cmd == "fragment":
        problems = fragment_problems(args.base, args.label)
        for problem in problems:
            print(f"Release note fragment: {problem}")
        return 1 if problems else 0
    body = roadmap.body_text(args.body, "pull request body") or ""
    branch = current_branch()
    if args.cmd == "update":
        return update_pull_request(args.number, branch, body, args.title)
    if args.cmd == "open":
        return open_pull_request(args.title, branch, body, args.base, args.label, args.draft)
    return 0 if check(args.title, branch, body, args.base, args.label) else 1


if __name__ == "__main__":
    sys.exit(main())
