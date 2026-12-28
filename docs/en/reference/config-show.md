# wayloop config show

`wayloop config show` gives the effective configuration: the value of every key, with the layer
it comes from, and the keys that have no value. It changes nothing. It prints one envelope on
one line of standard output, like every command
([ADR 0009](../project/adr/0009-contract-guidelines.md), C1). The layers and their rules are
described on [Configuration](configuration.md).

This page describes version 1 of the command, as built from source. Its contracts are the schema
snapshots `schemas/commands/config_show/v1.json` (input) and
`schemas/commands/config_show/v1.output.json` (output), generated from the types of
`wayloop-schemas` (ADR 0030).

## Usage

```console
$ wayloop config show [--set <section>.<key>=<value>]... [--command-version <n>]
$ wayloop config show --input <file|-> [--command-version <n>]
```

Without `--input`, the command line reads the layers itself, as every command does: the project
file `wayloop.toml` of the current folder, the user file, every variable whose name starts with
`WAYLOOP_`, and the `--set` flags, and sends them as the input. With `--input`, the input is
read whole from the file or from standard input, and nothing else is read: `--set` is then a
usage error.

## Input

The input is the layers, each absent when there is none:

| Member | Meaning |
| --- | --- |
| `project` | The project file: `format` `document` with its `document`, the `lines` of its values and its `foreign_values` (values without a JSON form, each `{pointer, toml_type}`); `unreadable` with the `error` of the parser; or `unopened`, a file the channel found and did not open |
| `user` | The user file, as `project` without `lines`; or `absent` with the `reason` `no_home` when there is no place for it |
| `environment` | The variables whose name starts with `WAYLOOP_`, from the name to its text |
| `flags` | The values of `--set`, each `{key, value}` as text, in the order given |
| `unreadable_variables` | The names of the variables that start with `WAYLOOP_` and whose name or value is not Unicode text, never their values; each is refused with `input_unreadable`, reason `state`, at `/environment` |

The minimal and maximal inputs are those of the contract cases
[`minimal.json`](https://github.com/salvo8519/wayloop/blob/main/tests/contract/config_show/v1/minimal.json)
and
[`maximal.json`](https://github.com/salvo8519/wayloop/blob/main/tests/contract/config_show/v1/maximal.json).

`meta.input_hash` is computed with the value of every variable replaced by the empty string, so
that it does not depend on the values, secrets included; it depends on their names.

## Data

| Member | Meaning |
| --- | --- |
| `values` | Every key with a value, sorted by key: `key`, `value` and `source`, one of `flag`, `environment`, `user_file`, `project_file` and `default` |
| `unset` | The keys without a value, sorted; a key without a value is not an error here |

A key `<name>_env` shows the name of its variable, never the content of that variable.

`policy.types` and `policy.scopes` are listed with the source `default` and the lists of the
default policy, sorted by code point, when no layer gives them: the lists that
[`wayloop validate`](validate.md#the-policy-of-the-project) applies to a project whose policy
does not give them. `policy.areas` has no default and is listed in `unset`.

```console
$ WAYLOOP_LIMITS_ATTEMPTS=4 wayloop config show --set limits.turns_per_issue=30
```

gives `limits.attempts` 4 from `environment`, `limits.turns_per_issue` 30 from `flag`, and every
other key from its file or its default.

## Errors and exit codes

| Exit code | When |
| --- | --- |
| 0 | The envelope has `data` |
| 1 | A layer is refused (`config_schema`, `config_not_personal`, `limit_range`), the input breaks its schema (`command_input`), or `--command-version` names a version the engine does not run |
| 2 | The command line is not understood: an unknown option, a `--set` without `=`, `--set` with `--input` (`usage`) |
| 3 | A configuration file was found and not opened, a variable of the configuration is not text, or the file of `--input` cannot be read (`input_unreadable`), or standard output cannot be written |
| 5 | The engine failed (`internal_error`) |

`config show` returns the errors of every layer, the user file included, where other commands
stop at them or ignore a refused user file. The codes are described in
[Errors](errors.md#codes-of-the-configuration).

## Registry

`config show` reads no ledger, changes nothing, runs no loop and has no pageable list; its data
belong to SPEC-0004; it is idempotent, not destructive, not person-only, and in status
`preview`.
