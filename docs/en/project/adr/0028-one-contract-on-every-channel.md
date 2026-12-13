# ADR 0028: One contract on every channel, translation adapters and a channel reconciler

Status: Accepted · 2026-11-17 (decided by the maintainer in #231)

## Context

Wayloop is reached through many channels: the command line, the Python and Node SDKs, the MCP
server, the function-calling formats of model providers, and the plugins and skills of coding
agents. ADR 0001 keeps decision logic in the core and ADR 0018 makes the bindings cross a JSON
boundary, but neither states what every channel must return, and nothing checks it. A channel
that decides, filters or cuts a result gives a different answer for the same request, and the
difference is found by a user. A second contract per channel would be a maintenance cost that
grows with every channel and drifts from the first.

## Options

1. **A contract per channel**, each tested on its own. Many contracts to keep in step; the
   channels drift.
2. **One contract and adapters kept thin by review.** Cheap, but the rule is enforced by
   discipline only.
3. **One contract, adapters that are translation functions only, and a channel reconciler
   that checks every channel against the engine.**

## Decision

Option 3.

- **One contract.** The command schemas under `schemas/` (input, and output in the envelope of
  ADR 0009) are the only contract. Everything a channel exposes is generated from them (ADR
  0024) and never written by hand.
- **One entry point.** The core exposes one function: command, canonical input and context in,
  envelope out. Every channel calls it.
- **Adapters are translation functions.** Each channel has one translation from its native
  form (arguments, a Python dict, a JavaScript object, an MCP tool call, a provider function
  call) to the canonical input, and one inverse from the envelope to its native form (exit
  code, typed exception carrying the envelope, MCP error result carrying the envelope). An
  adapter never decides, filters, reorders or cuts a result.
- **Channel settings are engine parameters.** Output budget, read-only mode and dry run are
  part of the context passed to the entry point; their effect is computed by the engine and
  reported in `meta.defaults_applied` and `diagnostics`.
- **Parity.** The same input and the same context give the same envelope, byte for byte in
  canonical JSON (RFC 8785), on every channel and platform. The envelope therefore holds no
  value that depends on the machine or the moment: no clock time, host name or absolute path.
- **Channel reconciler.** One component sends every golden contract case through the
  translation of each channel, rebuilds the canonical envelope from the native output with the
  inverse translation, and compares it with the envelope of the engine. A difference fails
  with the channel and the JSON pointer. It runs in CI as a required check and locally with
  one command.

## Amendments

- 2026-11-20, decided by the maintainer with the review of #256: the version of a command is
  not in its input. The channel passes the requested version in the context of the entry
  point; when it requests none, the engine runs the current version and lists it in
  `meta.defaults_applied`; a version the engine does not run is refused with the code
  `command_input`, reason `enum`, and the known versions in `expected` (SPEC-0004, Errors).
  The command line passes it with `--command-version <n>`.
- 2026-12-06, decided by the maintainer with #53 (SPEC-0004 Q3, Q15, Q19 and Q20; Q19 and Q20
  on the orchestrator's recommendation under the maintainer's authorization of that day): the
  entry point takes five arguments. After the command, the canonical input and the context, the
  fourth is the ledger as the runtime loaded it, for a command that reads state (SPEC-0004 R20);
  the core reads no file to obtain it. Placing the state inside the context would give the
  context two meanings. The fifth is the layers of the configuration, in the members and forms
  of the input of `config show` (`project`, `user`, `environment`, `flags`), which the engine
  resolves before it reads the input (SPEC-0004 R36, R40). The context keeps the settings of the
  channel only (output budget, read-only mode, dry run, requested version, person terminal),
  and for the settings it carries it wins over every layer of the configuration, in the one
  order of precedence stated in SPEC-0004 R36. Only the command line and the MCP server read `wayloop.toml`, the user file
  and the `WAYLOOP_` variables; an SDK is called by a program that owns its settings and passes
  a context only, with no layer. Parity extends accordingly: the same input, context, loaded
  ledger and layers give the same envelope on every channel, so a command that reads state
  answers the same on every channel for one ledger. The pointers of the errors of a layer are
  those of `config show` and point into the fifth argument, not into the input of the command.
  The channel reconciler passes the layers of a case as its member `config`, only to the entry
  point, to the command line in-process and to the driver of the MCP server, which pass it in
  place of what they would read; never to the built binary or to an SDK. The built binary runs
  only the cases without `config`, with a working directory without `wayloop.toml`, an empty
  home folder and no `WAYLOOP_` variable (SPEC-0004 R37, Q31, Q35).
- 2026-12-13, decided by the maintainer with #54 (plan of SPEC-0004, PQ7): the input argument
  of the entry point is the canonical input as a JSON value, its text as received, or the fact
  that it could not be read with its reason, and the ledger argument is the result of loading
  the ledger, with its errors. The core then decides the whole order of checks of SPEC-0004 R40:
  the version, the configuration, `person_only` and read-only mode before the input is read,
  and the errors of the load at their own class. A channel reads, the core decides; no channel
  checks a class before calling the entry point.

## Consequences

- A new channel costs one translation function and its inverse; the cases and the reconciler
  are shared.
- Logic that slips into an adapter is found in CI, not by a user.
- Some features usually built in adapters, such as truncation to a token budget, move into the
  engine.
- Events and results must carry clock times and paths outside the envelope, or as values the
  input supplies.
- ADR 0018 becomes the binding-specific case of this decision.
- Commands that read state fall under parity: one loaded ledger gives one envelope on every
  channel, so the reconciler checks them with a fixture ledger like any other case (amendment
  of 2026-12-06).
- An error of the configuration points into the fifth argument of the entry point, with the
  same pointer as in `config show`, not into the input of the command (amendment of
  2026-12-06).
