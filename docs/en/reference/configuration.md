# Configuration

Wayloop reads its settings from five layers. A value given by a higher layer replaces the whole
value of that key in the lower ones, a list included; lists are never merged. From the highest:

| Layer | Where | Who sets it |
| --- | --- | --- |
| Flags | `--set <section>.<key>=<value>` on the command line, once per key | A person, for one call |
| Environment | Every variable whose name starts with `WAYLOOP_` | A person or a job |
| User file | `config.toml` in the folder of the user configuration, personal keys only | A person, for every project |
| Project file | `wayloop.toml` at the root of the project, committed and reviewed | The project |
| Defaults | The engine | Wayloop |

`wayloop config show` lists the value of every key with the
layer it comes from ([reference](config-show.md)).

This page describes the configuration as built from source. Its contracts are the schema
snapshots `schemas/config/project/v1.json` (the project file) and `schemas/config/user/v1.json`
(the user file), generated from one type of `wayloop-schemas` (ADR 0030).

## The files

The project file is `wayloop.toml` in the current folder, the root of the project. The user
file is, in this order:

1. `$XDG_CONFIG_HOME/wayloop/config.toml`, when `XDG_CONFIG_HOME` holds an absolute path, on
   every platform;
2. `$HOME/.config/wayloop/config.toml`, when `HOME` holds an absolute path, on platforms other
   than Windows;
3. `%APPDATA%\wayloop\config.toml`, when `APPDATA` holds an absolute path, on Windows.

When none applies, there is no user layer: every command warns with `user_config_absent`, whose
message names the missing variables, and runs, so that a container or a CI job without a home
folder still works. A file that does not exist is no layer.

Both files are TOML 1.1 documents, read within these bounds:

| Bound | Value | When it is passed |
| --- | --- | --- |
| Size of a file | 1 MiB | `config_schema`, reason `length`, without a line |
| Counted bytes of its document | 8 MiB: the text of every key and string, the pointer of every value, and 128 bytes for every value | `config_schema`, reason `length`, without a line |
| Nesting | 64 levels: the root is level 1, each table and array adds one | `config_schema`, reason `syntax`, with the line |

The parser is stopped at the bound of nesting, so a file nested deeper is refused without
exhausting the stack. Text that is not UTF-8 or not TOML, a key or a table defined twice, an
integer beyond 64 bits and a float beyond a double are refused with `config_schema`, reason
`syntax`, and the line of the fault. A date, a time, a date-time, `nan` and `inf` have no JSON
form: each is refused with `config_schema`, reason `type`, at its pointer.

A symbolic link in place of `wayloop.toml` is not followed: the project file is part of the
project, and a link could point outside it. A link, or anything other than a regular file, is
refused with `input_unreadable`, reason `state`, exit code 3. The user file is a person's own
file: a link to it is followed, and anything other than a regular file is refused the same way.
The path and the cause are written to standard error, never to the envelope. A known limit on
Windows: the platform cannot refuse a link when it opens a file, so a `wayloop.toml` replaced by
a link between the check of its path and its opening is followed.

Reading a file holds, for the time it is parsed, the tokens of its text and the events of the
parser beside its document: at most about six times the 8 MiB of a document for a file of
1 MiB, in proportion to its size.

## Sections and keys

| Section | Keys in version 1 | Personal |
| --- | --- | --- |
| (root) | `approvers` | no |
| `project` | `name` | no |
| `limits` | the limits of an issue, such as `attempts` and `turns_per_issue` | no |
| `budgets` | the token budgets of the steps | no |
| `ledger_budgets` | the budgets of the documents of the ledger | no |
| `policy` | the policy of the project, such as `autonomy_profile`, and the names that `wayloop validate` accepts: `types`, `scopes` and `areas` | no |
| `channel` | `output_budget_tokens`, `read_only` | yes |
| `roles`, `tracker` | none yet | no |
| `executors`, `routing`, `notifications` | none yet | yes |

`wayloop config show` lists every key, its value and its default. An unknown section or key is
refused with `config_schema`, reason `unknown_field`, and the closest name in `fix`. The user
file holds personal sections only: a project key in it, at the root or in a section, is refused
with `config_not_personal`, reason `conflict`. A limit or a budget below its minimum is refused
with `limit_range` on every layer that gives it, even one a higher layer replaces.

The keys `policy.types`, `policy.scopes` and `policy.areas` are the policy that
[`wayloop validate`](validate.md#the-policy-of-the-project) reads: the types and the scopes of
commits, lists of names, and the areas of epics and tasks, entries `{name, paths, tier}` whose
names are the areas. `policy.types` holds at most 32 names, `policy.scopes` and `policy.areas`
at most 256 entries each; a longer list is refused with `config_schema`, reason `length`, for
every command. Each is a set, written in any order. `policy.types` and `policy.scopes` have the
lists of the default policy as their defaults, sorted by code point; `policy.areas` has no
default. `wayloop init` records the types and the areas in the ledger, and only checks the
scopes for a repeated entry: no decision of the loop reads a scope.

Neither file holds a secret. A key that needs one is named `<name>_env` and holds the name of
the environment variable that holds the secret; a name that starts with `WAYLOOP_` is refused,
since every such variable enters the input of the engine.

## Environment variables

Every key `<section>.<key>` has one variable, `WAYLOOP_<SECTION>_<KEY>` in upper case, such as
`WAYLOOP_LIMITS_ATTEMPTS` for `limits.attempts`; a key at the root has `WAYLOOP_<KEY>`, such as
`WAYLOOP_APPROVERS`. The value of a variable of a string key is its text; any other value is
read as JSON text, such as `4` or `["@alice"]`. The command line passes every variable whose
name starts with `WAYLOOP_`, and no other. A variable that names no key is a warning,
`config_variable_unknown`, with the closest name in `fix`; the command runs. A variable of the
configuration whose name or value is not Unicode text cannot be read: the command line passes
its name only, and the command stops with `input_unreadable`, reason `state`, at `/environment`,
exit code 3, the message naming the variable and never its value.

No value of a variable or of a flag appears in any field of an error, and the input hash of
`config show` does not depend on the values of the variables.

## Flags

`--set <section>.<key>=<value>` sets one key for one call, with the value read as for a
variable. It may be given more than once; the same key given twice is refused with
`config_schema`, reason `duplicate`, at `/flags/<i>/key` of the second. A `--set` without `=` is
a usage error, exit code 2.

## A refused configuration

The configuration is checked before the input of a command, after its version. A refused layer
stops the command with its errors, exit code 1, or 3 for `input_unreadable`; the command reads
no input, and `meta.input_hash` is the SHA-256 of no bytes. The errors point into the layers, as
`config show` reports them: `/project/document/limits/attempts`, `/user`,
`/environment/WAYLOOP_LIMITS_ATTEMPTS`, `/flags/0/value`. An error of the project file carries
`source` with `file` `wayloop.toml` and the line of its key; an error of the user file or of the
environment carries none.

One exception: `wayloop version`, `wayloop steps` and `wayloop validate` run without a refused
user file, so that a person can always ask the version and check the project. They report one
warning `user_config_ignored` at `/user`, with the reason of the first error of the file and the
number of its errors in `found`; `wayloop config show` lists those errors. A refused project
file, environment or flag still stops them.
