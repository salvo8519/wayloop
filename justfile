# Run with `uv run just <recipe>` (just is installed by uv).

# Floor of line coverage for the pure crates (wayloop-core, wayloop-schemas), in percent (docs/en/project/conventions.md, Code quality).
pure_coverage_floor := "95"
# Test-only code is not measured: the explorer of the state machine (`state/explore`, compiled for
# tests only) runs in full only in release mode (`just explore`), and coverage holds the code that
# ships to the floor, not the tests (#358).
coverage_ignore := '/state/explore/'
# The pure crates: no I/O, all decision logic and contract types (AGENTS.md, Repository map).
pure_crates := "wayloop-core wayloop-schemas"
# The Python of the process: scripts, their tests and the Claude Code hooks.
py_paths := "scripts tests .claude/hooks"

default:
    @just --list

# Full local gate: the checks CI runs on every pull request. Before a pull request an agent runs
# the targeted recipes of what it touches (ADR 0033, C5); this one stays available locally.
check: style i18n python process dup rust schemas validate
    @echo "All checks passed."

# The artifacts of a project valid against their schemas, links and statuses (`wayloop validate`,
# docs/en/reference/validate.md), by default those of this repository; `root` is relative to it.
# The statuses are compared with `base`. Builds the command line interface in the debug profile
# of the other Rust recipes; a non-zero exit code of the envelope fails, and prints the envelope.
validate root="." base="origin/main":
    #!/usr/bin/env bash
    set -uo pipefail
    cargo build --quiet --locked --package wayloop-cli || exit
    bin="${CARGO_TARGET_DIR:-target}/debug/wayloop"
    bin="$(cd "$(dirname "$bin")" && pwd)/wayloop"
    cd {{quote(root)}} || exit
    envelope=$("$bin" validate --base {{quote(base)}})
    status=$?
    if [ "$status" -ne 0 ]; then
        printf '%s\n' "$envelope"
        echo "wayloop validate failed in "{{quote(root)}}" (exit code $status): see the envelope above." >&2
        exit "$status"
    fi
    echo "wayloop validate: the artifacts of "{{quote(root)}}" are valid."

# Python of the process: lint (error handling included), format, strict types. CI passes
# `github` to annotate the findings on the pull request.
python output="full":
    ruff check --output-format {{output}} {{py_paths}}
    ruff format --check {{py_paths}}
    mypy

# Process: tests of the process scripts, YAML, task ids, roadmap, sprint files, no I/O in the core.
process: sprints
    python -m pytest tests/process
    python scripts/check_core_io.py
    python scripts/required_checks.py check
    python scripts/docs_sync.py coverage
    python scripts/docs_sync.py claims
    python scripts/sync_agents.py --check
    python scripts/check_agents.py
    python scripts/check_yaml.py
    python scripts/check_task_ids.py
    python scripts/check_licences.py
    python scripts/roadmap.py check

# Every sprint file valid (sprints/README.md).
sprints:
    for f in sprints/S*.yaml; do [ ! -e "$f" ] || python scripts/sprint.py validate "$f" || exit 1; done

# Duplicated code (jscpd, pinned in package.json and package-lock.json, settings in .jscpd.json).
# Pure crates: no clone beyond .jscpd-baseline.json, which holds only the clones that #299 deals
# with (tests/process/test_duplication.py lists them and keeps the baseline from growing).
# Everything else: at most 1 percent of duplicated lines.
dup:
    npm ls --depth=0 >/dev/null 2>&1 || npm ci --ignore-scripts --no-audit --no-fund
    node_modules/.bin/jscpd --baseline .jscpd-baseline.json --fail-on-new-clones=0 $(printf 'crates/%s ' {{pure_crates}})
    node_modules/.bin/jscpd --threshold 1 crates {{py_paths}}

# Contract snapshots, their histories and their embedded copies, written from the contract types
# (ADR 0030 G6). Deterministic: a second run changes no byte.
generate:
    python scripts/schema_snapshots.py

# Contract snapshots: the committed files equal the generated ones, and against the base only an
# additive change of a current version or a new version (ADR 0030 G5, rule B).
schemas base="origin/main":
    python scripts/schema_snapshots.py --check
    python scripts/schema_snapshots.py --diff-against {{base}}

# Gate of a pull request before it is opened (scripts/pr_gate.py): `just pr check`, `just pr open`
# or `just pr update`, each with the options of the script.
[positional-arguments]
pr *args:
    python scripts/pr_gate.py "$@"

# Regenerate the canonical roadmap file.
roadmap:
    python scripts/roadmap.py render

# Briefing for a new session: branch, issue, journal, pull requests, sprint.
state:
    python scripts/project_state.py

# House style: no icons or emoji anywhere in the repository.
style:
    python scripts/check_style.py

# Italian translations current against their English source.
i18n:
    python scripts/i18n.py check

# Rust: format, lints, tests, API documentation.
rust: && lib-lints rustdoc
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

# Lints of each library alone, as a release builds it (#390). In `--all-targets`, the development
# dependency of a crate on its own `test-support` feature enables the feature for the library
# too, so a warning of the build without it stays hidden. CI runs this recipe.
lib-lints:
    cargo clippy --workspace --lib -- -D warnings

# API documentation of the Rust crates; a warning, such as a broken link, fails (CI runs it too).
rustdoc:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

# Line coverage: Rust tests instrumented (cargo-llvm-cov, needs the llvm-tools-preview component),
# the floor of the pure crates, and the process scripts (pytest-cov). `just coverage 100` tries a floor.
coverage floor=pure_coverage_floor:
    cargo llvm-cov --workspace --no-report
    just coverage-summary
    just coverage-floor {{floor}}
    python -m pytest tests/process --cov=scripts --cov-report=term

# The line coverage of the last instrumented run, test-only code excluded.
coverage-summary:
    cargo llvm-cov report --summary-only --ignore-filename-regex '{{coverage_ignore}}'

# Fails when the line coverage of a pure crate, measured by the last instrumented run, is below the
# floor; each crate is held to the floor on its own, so one cannot hide the gaps of the other. The
# first report of each crate lets an error of the tool through as itself, not as a coverage failure.
coverage-floor floor=pure_coverage_floor:
    #!/usr/bin/env bash
    set -euo pipefail
    for crate in {{pure_crates}}; do
        cargo llvm-cov report --package "$crate" --summary-only --ignore-filename-regex '{{coverage_ignore}}' >/dev/null
        cargo llvm-cov report --package "$crate" --summary-only --ignore-filename-regex '{{coverage_ignore}}' --fail-under-lines {{floor}} >/dev/null || { echo "Line coverage of $crate is below the floor of {{floor}} percent: add the missing tests." >&2; exit 1; }
    done

# The full enumerations of the explorer of the state machine (SPEC-0002 plan rule 10, tasks T15
# and T16), ignored in a debug build: every pair of source state and input kind over every model
# state, a positive and a negative case of each guard, and the search under every configuration,
# breadth first and by random walks from fixed seeds, with the budget of the constants `DEPTH`,
# `WALKS`, `WALK_LENGTH` and `SEED` of `state/explore/search.rs`. Release mode. CI runs the two
# parts in two parallel jobs, each within its step of 10 minutes (#515, decided by the
# orchestrator on 2026-12-25): the conformance is the module `state::explore::conformance`, the
# searches every other test of `state::explore`, so that each test runs exactly once
# (`tests/process/test_explorer_jobs.py`).
explore: explore-searches explore-conformance

# The searches of the explorer and its other tests: every test of `state::explore` but the
# conformance.
explore-searches:
    cargo test --release -p wayloop-core --lib state::explore -- --include-ignored --skip state::explore::conformance

# The conformance of `decide` and `apply` to the model of the explorer.
explore-conformance:
    cargo test --release -p wayloop-core --lib state::explore::conformance -- --include-ignored

# Mutation testing of the pure crates (cargo-mutants); surviving mutants in
# target/mutants/mutants.out/missed.txt. Built with the profile `mutants` of Cargo.toml and run
# with `--include-ignored`, so that the full enumerations of the explorer, ignored in a debug
# build, also catch mutants.
# Arguments pass to cargo-mutants: `--in-diff <file>` for the lines of one change, `--shard k/n`
# for one slice of the run before a release (#471). Mutants run on every core of the machine
# (`--jobs`), each in its own build directory.
# Every mutant runs the tests of every pure crate: the contract cases of wayloop-schemas live in
# wayloop-core/tests, and by default cargo-mutants runs only the tests of the mutated package.
# The baseline that sets the test timeout runs only the mutated package (about 2 seconds for
# wayloop-schemas) while a mutant runs the unit tests of wayloop-core too (about 23 seconds on
# 2026-11-30): a minimum of 60 seconds keeps a caught mutant from being reported as a timeout (#429).
[positional-arguments]
mutants *args:
    mkdir -p target/mutants
    cargo mutants $(printf -- '--package %s ' {{pure_crates}}) $(printf -- '--test-package %s ' {{pure_crates}}) --profile mutants --no-shuffle --minimum-test-timeout 60 --jobs {{num_cpus()}} --output target/mutants "$@" -- -- --include-ignored

# Format everything.
fmt:
    cargo fmt --all
    ruff check --fix {{py_paths}}
    ruff format {{py_paths}}

# Build both documentation sites (English and Italian), strict.
docs:
    python scripts/docs.py build

# Live preview of the documentation: `just docs-serve` or `just docs-serve it`.
docs-serve lang="en":
    python scripts/docs.py serve --lang {{lang}}

# Translation status of every page.
i18n-status:
    python scripts/i18n.py status

# Technical changelog from Conventional Commits.
changelog:
    git-cliff -o CHANGELOG.md

# Preview of the release notes built from the fragments in changes/.
release-notes:
    towncrier build --draft --version Unreleased
