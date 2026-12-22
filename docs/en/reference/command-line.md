# The command line

The `wayloop` binary built from `crates/wayloop-cli` is an adapter: it reads the input of a
command and the layers of the configuration, calls the engine, and prints the envelope the
engine writes. It decides nothing itself
([ADR 0028](../project/adr/0028-one-contract-on-every-channel.md)).

## Commands

```console
$ wayloop <command words> [--input <file|->] [--command-version <n>] [--dry-run] [--set <section>.<key>=<value>]...
$ wayloop validate [<path>...] [--base <ref>] [--command-version <n>] [--dry-run] [--set <section>.<key>=<value>]...
$ wayloop init [--run-by <handle>] [--command-version <n>] [--dry-run] [--set <section>.<key>=<value>]...
$ wayloop --version
```

A command is named by its words, its identifier split at the underscores: `config show` names
`config_show`. The commands are listed in the [reference](index.md).

| Option | Meaning |
| --- | --- |
| `--input <file\|->` | The canonical input of the command as JSON, from a file or from standard input (`-`). A file named here may be a symbolic link, which is followed |
| `--command-version <n>` | The version of the command to run, from 1; without it the current version runs and is listed in `meta.defaults_applied` |
| `--dry-run` | Apply no change, with `meta.dry_run` true, and list in `data.changes` the changes the command would make (`init`); a command that changes nothing runs as usual |
| `--set <section>.<key>=<value>` | One key of the configuration for this call, a layer above the environment; once per key ([Configuration](configuration.md#flags)) |
| `--base <ref>`, `<path>...` | `validate` only, without `--input` ([wayloop validate](validate.md)) |
| `--run-by <handle>` | `init` only, without `--input`: the tracker handle of the person who runs it ([wayloop init](init.md)) |

`--input`, `--command-version`, `--dry-run` and `--run-by` are given at most once. Without
`--input`, `validate` reads the artifacts of the project, `init` reads what exists of its
structure and of its ledger, `config show` sends the layers of the configuration as its input,
and every other command sends the empty object.

## The context

The command line passes the settings of the channel to the engine with the command: the
requested version, the dry run, and whether the channel is a person at an interactive terminal,
true when standard input is a terminal. A command that only a person may run is refused with
`person_only` on any other channel. Read-only mode has no option: `--set channel.read_only=true`,
the variable `WAYLOOP_CHANNEL_READ_ONLY` or the key in a configuration file sets it, and a
command that changes files, the tracker or the ledger is then refused with `read_only`
([Error codes](errors.md#codes-of-the-channel)).

## The configuration

Before each command, the command line reads the layers of the configuration: the project file
`wayloop.toml` of the current folder, the user file, every environment variable whose name
starts with `WAYLOOP_` and no other, and the `--set` flags. It passes them to the engine, which
checks them after the version of the command and before its input
([Configuration](configuration.md)). `config show` with `--input` reads none of them.

## Output

Every outcome prints one envelope on one line of standard output, exactly as the engine writes
it, and the command exits with the exit code of the envelope
([ADR 0009](../project/adr/0009-contract-guidelines.md), C7):

| Exit code | Meaning |
| --- | --- |
| 0 | Success: the envelope has `data` |
| 1 | The input, the configuration or the request in its context is refused (`person_only`, `read_only`) |
| 2 | The command line is not understood (`usage`): an unknown option, an option given twice, a `--set` without `=`, two forms of the input together |
| 3 | The environment: an input, a file or a variable cannot be read (`input_unreadable`), or standard output cannot be written |
| 5 | The engine failed (`internal_error`) |

A message for a person goes to standard error, with its control characters and the characters
ignorable by default escaped: the usage line, the path that could not be read and why, and
why a configuration file was not opened. Nothing is written to standard error when the exit code
is 0. Paths and values of variables never enter the envelope.
