# Contract cases

Golden contract cases of the engine commands (ADR 0009 C5, plan of SPEC-0001 D6): a fixed
input sent to a command and the result an agent can rely on. A case is part of the contract:
once it is on `main` it is never edited, renamed or deleted; new behaviour gets a new case, and
a released case that is wrong is a question for the maintainer and, if confirmed, a new command
version with new cases.

Layout: `tests/contract/<command>/v<N>/<case>.json`, one file per case, one folder per command
of the registry (`wayloop_schemas::contract::COMMANDS`, SPEC-0004 R19) and one per version of
it. Every command version keeps a case `minimal.json` and a case `maximal.json`, whose inputs
are the examples of section Commands of SPEC-0004 and of the tool definition of that version
(SPEC-0004 R38; ADR 0024). Expected values come from the specification and the ADRs, never from
running the code under test.

## Format

| Member | Meaning |
| --- | --- |
| `description` | What the case shows, in one or two sentences |
| `covers` | The requirements and acceptance criteria it covers, for example `SPEC-0001 R16` |
| `context` | Optional: the settings of the channel passed to the entry point: `command_version` (an integer from 1), `dry_run`, `read_only` and `person_terminal` (booleans). The command line passes `command_version` as `--command-version <n>` and `dry_run` as `--dry-run`; it has no flag for `read_only`, which it takes from `channel.read_only` of its configuration, nor for `person_terminal`, which it takes from its standard input, so a case that gives either runs on the entry point only |
| `config` | Optional: the layers of the configuration, in the form of the input of `config show`, passed to the entry point as its layers (SPEC-0004 R36, R37); the built binary reads its layers from its files and its environment, so a case that gives it runs on the entry point only |
| `same_as_without_config` | Optional, only `true` and only beside `config`: the layers of the case give the envelope that no layers give, such as a project file whose section `policy` holds no key. The runner compares every case that gives `config` with the same case under no layers: the envelopes differ, unless the case declares this member, and then they are equal (review of #551, S2; authorised by the maintainer on 2026-12-28) |
| `input` | The canonical input, as a JSON value; or |
| `input_text` | The input as text, for inputs a JSON value cannot hold (a repeated key, a number beyond a double, text that is not JSON) |
| `expect.exit_code` | The exit code of the envelope (ADR 0009 C7) |
| `expect.values` | Values of the envelope, keyed by their RFC 6901 pointer |
| `expect.absent` | Pointers that must not resolve in the envelope |
| `expect.lengths` | Lengths of lists of the envelope, keyed by their pointer, so that no extra entry passes unnoticed |

A case does not assert `meta.engine_version`, the wording of `message`, or the lists
`diagnostics.checks` and `diagnostics.not_done`, which change as the checks of the engine are
built.

A case with `input` asserts `/meta/input_hash`. Its value was computed apart from the engine,
with Python 3: `json.dumps` of the input without its members set to null, with
`sort_keys=True`, `separators=(",", ":")` and `ensure_ascii=False`, then `hashlib.sha256`.
For the inputs of these cases (ASCII keys, integers only) that text is the canonical JSON of
RFC 8785. The runner recomputes it with a second implementation of its own (canonical JSON
written in the test, SHA-256 of the `sha2` crate), so that a case with a float or a non-ASCII
key cannot pass unnoticed.

For `config show`, the input hashed is the input with each value of `environment` replaced by
the empty string, so that the hash never depends on the value of a variable (SPEC-0004 R41); the
Python computation and the runner replace them the same way before they hash.

A case whose command is refused before its input is read (a refused layer of `config`, a
`person_only` command through a channel that is not a person's, read-only mode: classes 2 to 4
of SPEC-0004 R40) asserts the SHA-256 of no bytes, since no input was read.

A case with `input_text` asserts `/meta/input_hash` too: the engine refuses such text before
it reads it as JSON, so the hash is the SHA-256 of the bytes received (SPEC-0004 R11),
computed with `hashlib.sha256` of the text in UTF-8 and recomputed by the runner.

## Runner

`crates/wayloop-cli/tests/contract.rs` reads the cases of every version of every command of the
registry. It fails on a folder that names no command of the registry or no version of its
command, and on a command version without its cases `minimal.json` and `maximal.json`. It sends
every case to the entry point of the core and to the built binary, named by the words of its
command (its identifier split at underscores), through a file and through standard input, in an
empty working folder with an empty home folder and no `WAYLOOP_` variable. A case that gives
`config`, `context.read_only` or `context.person_terminal`, or whose command is `person_only`,
runs on the entry point only: the command line has no flag for them, and the cases of a
`person_only` command need a terminal, which comes with the runner crate (SPEC-0004 plan, D9
and D10; T4-Q1, decided by the orchestrator on 2026-12-22). `init`, the first command that changes
files and the ledger, has a test of the binary with `--set channel.read_only=true` under a
pseudo-terminal (`crates/wayloop-cli/tests/init.rs`, on Linux), so that read-only mode is also
checked on the command line through its configuration. It
checks the expectation on the envelope of the entry point; the envelope against the open output
snapshot of its command version and, for the current version, against the schema of the same
type generated for the input direction, where every object is closed, so that the engine writes
no member its contract does not describe (a test, not a contract, with no file of its own); for
the current version, each envelope read back into its type and each accepted input, without its
members set to null, into the input type of its command (ADR 0030 G1); the input hash of every
case against its own computation; and that the binary prints that envelope byte for byte and
exits with its code. Every envelope of the entry point has `command`, exactly one of `data`
and `error`, the three lists of `diagnostics` and the members of `meta`, every default with its
pointer, value and reason, and `meta.revision` only for a command that reads the ledger
(SPEC-0004 AC38, R12). It also checks that a command line not understood (exit code 2) and an
input file that cannot be read (exit code 3) print an envelope.
