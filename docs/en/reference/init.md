# wayloop init

`wayloop init` creates the structure of a project and its ledger. It writes the folders where
artifacts live, the constitution and the templates of a specification, and records the first
configuration of the project in a new ledger. A person runs it once per clone, at an
interactive terminal. It prints one envelope on one line of standard output, like every command
([ADR 0009](../project/adr/0009-contract-guidelines.md), C1).

This page describes version 1 of the command, as built from source. Its contracts are the schema
snapshots `schemas/commands/init/v1.json` (input) and `schemas/commands/init/v1.output.json`
(output), generated from the types of `wayloop-schemas` (ADR 0030).

## Usage

```console
$ wayloop init --run-by <handle> [--dry-run] [--set <section>.<key>=<value>]... [--command-version <n>]
$ wayloop init --input <file|-> [--dry-run] [--command-version <n>]
```

Run it at the root of a git repository. In a repository without `wayloop.toml`, it writes a
guide `wayloop.toml` and nothing else: the approvers hold the handle of `--run-by`, the name of
the project is deduced from the name of the root folder when it gives a valid name, and every
token budget and the checks of `verify` are left as comments marked `TO FILL`, since Wayloop
never chooses a budget and the names of the checks are the project's own. The section
`[policy]` of the guide also shows `types`, `scopes` and `areas` as commented examples, which
are not values to fill: they are the names that `wayloop validate` accepts
([validate](validate.md#the-policy-of-the-project)). The data lists the
keys still to fill in `to_fill`. Fill them and run `wayloop init` again: before they are
filled, the run is refused with the codes of the missing members (`budget_missing`,
`verify_checks_empty`). A filled `wayloop.toml` names the approvers, the name of the project,
every token budget and the checks of `verify`:

```toml
approvers = ["@maintainer"]

[project]
name = "demo"

[budgets]
council = 1000000
planning = 1000000
sprint = 1000000
milestone = 1000000
issue = 1000000

[policy]
verify_checks = ["rust"]
```

The token budgets and the checks of `verify` have no default: without them the command is
refused and nothing is written. Every limit, budget of the ledger and member of the autonomy
that the file does not give takes its default, listed in `meta.defaults_applied`
([Configuration](configuration.md)). So do the types of commits and branches, `policy.types`:
without them, the first policy records the types of the default policy (`build`, `chore`, `ci`,
`docs`, `feat`, `fix`, `perf`, `refactor`, `revert`, `test`). Given, they hold at least one
type: an empty list is refused with `policy_types_empty`.

The scopes of commits, `policy.scopes`, and the names of the areas, `policy.areas`, are read by
`wayloop validate` from the same file. `wayloop init` records the areas and does not record
the scopes, for which it lists no default: no decision of the loop reads a scope. A project
that gives no area has none, and `wayloop validate` then refuses every epic and task, so give
the areas of the project before its plan is written.

These lists of the policy are sets: `areas` with the `paths` of each area, `skips` with the
`steps` of each skip, `waived_gates` and `kept_gates` with the `tiers` and `categories` of each
entry, `security_sensitive_paths`, `required_checks`, `verify_checks`, `scopes` and `types`. Write them
in any order, and the policy records them sorted. An entry given twice, such as one type, one scope, one
check, one path or one tier written twice, two areas with one name or two entries of one kind,
is refused with `policy_entry_duplicate` at the later entry. `path_tiers` is not a set: it is
recorded as given.

## What it creates

| Path | Content |
| --- | --- |
| `plan/briefs/README.md` | What the folder of briefs holds |
| `plan/council/README.md` | What the folder of council reports holds |
| `plan/items/README.md` | What the folder of plan items holds |
| `specs/constitution.md` | A constitution to adapt |
| `specs/_templates/spec.md`, `plan.md`, `tasks.md` | The templates of a specification, its plan and its tasks |
| The ledger under `<git common dir>/wayloop/` | `ledger_created`, the first `limits_set` and the first `policy_set`, written together, then the projection `state.yaml` of their state ([Ledger](../concepts/ledger.md)); a projection the storage refuses is reported with the warning `projection_not_current`, and the ledger stays created |

`wayloop validate` reads none of these files as an artifact, so a project after `wayloop init`
passes it.

A file that exists is never written. When it holds the same content, nothing happens; when it
holds other content, or is not a regular file reached without a symbolic link, it is kept and
reported with the warning `init_conflict`, and the rest of the structure is still created. No
file is written outside the root of the project or through a symbolic link. Known limit: each
folder is checked before the next level is created by its path, so a process that runs at the
same time and replaces a checked folder by a symbolic link can make one creation go through
it; an existing file is still never overwritten.

When a ledger exists, the command records nothing in it and says so with `ledger_exists` true;
the ledger is still loaded, so that a broken or unsupported ledger is reported with its own
code. A second run on the same project therefore changes nothing.

## Input

Without `--input`, the command line gathers the input:

| Member | Meaning |
| --- | --- |
| `run_by` | The tracker handle of the person who runs the command, from `--run-by`; the approver of the first configuration. Without it the command is refused at `/run_by` |
| `ledger_id` | The identifier of the new ledger, a UUID of version 4 from random bytes of the operating system |
| `at` | The time of the genesis events, from the clock, in whole seconds of UTC |
| `ledger` | `absent`, or `present` when a ledger exists and was loaded |
| `root_name` | The name of the folder at the root of the project, from which the name of the project of a guide `wayloop.toml` is deduced |
| `found` | The files of the structure that exist, each `{path, sha256}`; `sha256` is absent for a path that is not a regular file reached without a symbolic link, that cannot be read, or that is larger than 1 MiB |

With `--input`, the input is read from the file or from standard input, and the run is applied
the same way; when its `ledger` or its `found` contradicts what exists on the disk, it is
refused with `command_input`, reason `conflict`, at `/ledger` or `/found`, before anything is
written. The minimal and maximal inputs are those of the contract cases
[`minimal.json`](https://github.com/salvo8519/wayloop/blob/main/tests/contract/init/v1/minimal.json)
and
[`maximal.json`](https://github.com/salvo8519/wayloop/blob/main/tests/contract/init/v1/maximal.json).

## Data

| Member | Meaning |
| --- | --- |
| `changes` | The changes of the run in the order they are applied: each file to create, `{target: file, action: create, path}`, then each event of a new ledger, `{target: ledger, action: append, kind}`; empty when the structure and the ledger exist |
| `ledger_exists` | Whether a ledger existed before the run |
| `to_fill` | Present only when the project has no `wayloop.toml`: the run writes the guide (on a dry run, would write it) as its only change. The keys still to fill, such as `budgets.sprint`, sorted |

A dry run (`--dry-run`) lists the same changes with `meta.dry_run` true and applies none.

```console
$ wayloop init --run-by @maintainer --dry-run
```

lists the seven files and the three events, and writes nothing.

## Errors and exit codes

| Exit code | When |
| --- | --- |
| 0 | The envelope has `data`; a file kept is a warning `init_conflict`; a guide `wayloop.toml`, written or, on a dry run, to write, lists `to_fill` |
| 1 | The configuration is refused (by its schema, or by the checks of the first configuration: `approvers_empty`, `budget_missing`, `limit_range`, `project_name_invalid`, `verify_checks_empty` and the codes of the policy), the input is refused (`command_input`), the channel is not a person at an interactive terminal (`person_only`), or read-only mode is in force (`read_only`) |
| 2 | The command line is not understood, for example `--run-by` with `--input` (`usage`) |
| 3 | The project is not in a git repository, the clock or the random bytes cannot be read, or the file of `--input` cannot be read (`input_unreadable`); a file or the ledger cannot be written (`storage_failed`); the ledger is locked (`ledger_locked`); the ledger exists and does not load, because it is broken or this version cannot read it (a code of its loader, such as `ledger_line_malformed` or `ledger_format_unknown`); or standard output cannot be written |
| 5 | The engine failed (`internal_error`) |

A ledger that exists and cannot be loaded is reported with its own code, such as
`ledger_line_malformed`, located at the line of the ledger that stopped the loader in `source`,
with exit code 3, in place of the data; nothing is written. When a write fails, what was written before stays,
and a second run completes the structure. The codes are described in [Errors](errors.md).

| Code | Reason | Severity | Pointer | Meaning |
| --- | --- | --- | --- | --- |
| `init_conflict` | `conflict` | warning | `/found/<i>` | The file of the structure at that entry of `found` exists with other content, or is not a regular file reached without a symbolic link: it is kept, and nothing is written at its path |

## Registry

`init` reads no ledger as its input, changes files and the ledger, runs no loop and has no
pageable list; its data belong to SPEC-0001; it is person-only, not idempotent, not destructive,
and in status `preview`. No channel other than the command line at an interactive terminal
exposes it, so it has no tool definition.
