# wayloop version and wayloop steps

`wayloop version` gives the name and the version of the engine. `wayloop steps` gives the steps
of the issue cycle, in their order. Both change nothing and read nothing but their input. Each
prints one envelope on one line of standard output, like every command
([ADR 0009](../project/adr/0009-contract-guidelines.md), C1).

This page describes version 1 of both commands, as built from source. Their contracts are the
schema snapshots `schemas/commands/version/v1.json` and `schemas/commands/steps/v1.json` (input)
and `schemas/commands/version/v1.output.json` and `schemas/commands/steps/v1.output.json`
(output), generated from the types of `wayloop-schemas` (ADR 0030).

## Usage

```console
$ wayloop version [--input <file|->] [--command-version <n>]
$ wayloop --version
$ wayloop steps [--input <file|->] [--command-version <n>]
```

`wayloop --version` is the same command as `wayloop version`: it prints the same envelope, byte
for byte, and takes the same options.

## Input

The input of both commands is the empty object, `{}`. It is both their smallest and their
largest input. Without `--input`, the command line sends `{}`. An input with a member is
refused with the code `command_input` and the reason `unknown_field`, at the pointer of the
member, with exit code 1, as every input is closed
([ADR 0009](../project/adr/0009-contract-guidelines.md), C5).

## Data

| Command | Member of `data` | Meaning |
| --- | --- | --- |
| `version` | `name` | The name of the engine, `wayloop` |
| `steps` | `issue_steps` | Every step of the issue cycle, once, in the order of the cycle, from `claim` to `merge` |

The version of the engine is not in `data`: it is `meta.engine_version`, which every envelope
carries. The version of the command run is `meta.command_version`.

```console
$ wayloop version
{"command":"version","data":{"name":"wayloop"},"diagnostics":{"warnings":[],"not_done":[],"checks":[]},"meta":{"engine_version":"0.0.0","envelope_version":1,"command_version":1,"input_hash":"44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a","dry_run":false,"defaults_applied":[{"pointer":"","value":1,"reason":"current_command_version","message":"No version of the command was requested: version 1 runs."}]}}
$ wayloop steps
{"command":"steps","data":{"issue_steps":["claim","reanalysis","counter_review","checklist","build","verify","review","pull_request","merge"]},"diagnostics":{"warnings":[],"not_done":[],"checks":[]},"meta":{"engine_version":"0.0.0","envelope_version":1,"command_version":1,"input_hash":"44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a","dry_run":false,"defaults_applied":[{"pointer":"","value":1,"reason":"current_command_version","message":"No version of the command was requested: version 1 runs."}]}}
```

The step identifiers are `snake_case` values of the contract, as every enum value of the JSON
contracts ([ADR 0009](../project/adr/0009-contract-guidelines.md), C4), and have the same
spelling in every channel. They are the values of `step` in the hand-over record and the
hand-over input. The steps themselves are described in
[The loop](../concepts/the-loop.md#the-issue-cycle).

A script that read the bare JSON these commands printed before they became commands of the
registry reads `data.name` and `meta.engine_version` of `version`, and `data.issue_steps` of
`steps`.

## Errors and exit codes

| Exit code | When |
| --- | --- |
| 0 | The envelope has `data` |
| 1 | The input has a member, or `--command-version` names a version the engine does not run (`command_input`, reason `enum`, the known versions in `expected`) |
| 2 | The command line is not understood: an unknown option, an option given twice, an argument after the command (`usage`) |
| 3 | The file of `--input` cannot be read (`input_unreadable`), or standard output cannot be written |
| 5 | The engine failed (`internal_error`) |

The codes are described in [wayloop validate](validate.md#errors).

## Registry

Every command is defined once in the registry of `wayloop-schemas`, with its identifier, its
version, whether it reads the ledger, what it changes, whether it runs the loop, its pageable
list, the specification that owns its data, and whether it is person-only, idempotent or
destructive, and its status. `version` and `steps` read no ledger, change nothing, run no loop
and have no pageable list; their data belong to SPEC-0004; they are idempotent, not destructive,
not person-only, and in status `preview`.
