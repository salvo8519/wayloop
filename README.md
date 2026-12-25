<div align="center">

<a href="https://salvo8519.github.io/wayloop/">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/_shared/assets/brand/banner-dark.svg">
    <img alt="Wayloop. Spec-driven agentic loop." src="docs/_shared/assets/brand/banner-light.svg" width="100%">
  </picture>
</a>

**English** · [Italiano](README.it.md)

<h3>The spec-driven agentic loop for whole software projects.</h3>

Your agents write the code. Wayloop runs the project around it —<br/>
from idea to merged code, in your issues, with the autonomy you choose.

[![CI](https://github.com/salvo8519/wayloop/actions/workflows/ci.yml/badge.svg)](https://github.com/salvo8519/wayloop/actions/workflows/ci.yml)
[![Docs](https://github.com/salvo8519/wayloop/actions/workflows/docs.yml/badge.svg)](https://salvo8519.github.io/wayloop/)
[![Status](https://img.shields.io/badge/status-pre--alpha-0B1F3A)](https://salvo8519.github.io/wayloop/project/roadmap/)
[![License](https://img.shields.io/badge/license-Apache--2.0-F59E0B)](LICENSE)

[![Rust core](https://img.shields.io/badge/core-Rust-12325C?logo=rust)](crates/wayloop-core)
[![Python SDK](https://img.shields.io/badge/SDK-Python%20%C2%B7%20planned-12325C?logo=python&logoColor=white)](https://salvo8519.github.io/wayloop/project/roadmap/)
[![TypeScript SDK](https://img.shields.io/badge/SDK-TypeScript%20%C2%B7%20planned-12325C?logo=typescript&logoColor=white)](https://salvo8519.github.io/wayloop/project/roadmap/)
[![MCP](https://img.shields.io/badge/MCP-planned-12325C)](https://salvo8519.github.io/wayloop/concepts/architecture/)
[![uv](https://img.shields.io/badge/built%20with-uv-12325C)](https://docs.astral.sh/uv/)

[![Spec-driven](https://img.shields.io/badge/development-spec--driven-0F766E)](https://salvo8519.github.io/wayloop/concepts/the-loop/)
[![Agentic loop](https://img.shields.io/badge/agentic%20loop-configurable%20autonomy-0F766E)](https://salvo8519.github.io/wayloop/concepts/gates/)
[![Docs EN IT](https://img.shields.io/badge/docs-English%20%C2%B7%20Italiano-0F766E)](https://salvo8519.github.io/wayloop/)

**[Documentation](https://salvo8519.github.io/wayloop/)** ·
**[How the loop works](https://salvo8519.github.io/wayloop/concepts/the-loop/)** ·
**[Architecture](https://salvo8519.github.io/wayloop/concepts/architecture/)** ·
**[Roadmap](https://salvo8519.github.io/wayloop/project/roadmap/)** ·
**[Contributing](CONTRIBUTING.md)**

</div>

---

> Status: pre-alpha, no release yet. What a user can do today is in
> [What you can do today](#what-you-can-do-today); the order of the work is in the
> [roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## What Wayloop does

Coding agents now write software quickly. What still goes wrong is the work around the code:
what was asked, whether it was really done, who approves what, and what happened along the way.

Wayloop turns that work into a process you can trust. The agents write the code. Wayloop is the
engine that decides whether their work is accepted, which step comes next and when a person
must decide. Every decision is recorded. The plan lives in your issue tracker, and you choose
how much the loop may do without asking.

## One issue, from start to merge

1. **Assignment.** The engine assigns the issue to one agent, in an isolated copy of the code,
   so that its work cannot interfere with any other.
2. **Done is checked, not declared.** When the agent says the work is done, the engine does not
   take its word: the automated checks and the checklist of the issue decide.
3. **Failures go back with a precise note.** A failed check returns the work to the agent with
   what failed and what passed. When the same failure repeats, the engine asks a person whether
   to retry or stop.
4. **Independent review.** A different agent reviews the work. When it disputes a point, only
   that point is redone, not the whole work.
5. **Changes made outside the loop are checked again.** If someone pushes code to the branch
   outside the loop, the work goes back to verification.
6. **Sensitive changes need a person.** They wait for a person's approval, and the approval
   lapses when the code changes after it.
7. **Every decision is recorded** in a ledger that is only ever appended to: any later rewrite
   of it is detected.

This cycle is the design being built. The engine already holds every rule of the cycle as one
table and applies about half of them in code, under test, among them the retries, the code
pushed outside the loop and the approvals that lapse. No agent runs through the cycle yet: the
first complete run of one issue is the milestone the work is aimed at now
([roadmap](https://salvo8519.github.io/wayloop/project/roadmap/)).

## Why not just agents with skills, or an agentic loop

Agents with skills, spec kits and agentic loops make one agent work well: they give it a
method and keep it working until a goal is met. But the agent itself decides whether it
followed the method, and rules written as instructions can be skipped or forgotten.

Wayloop moves the rules into an engine. The agent does the work; the engine decides whether the
work is accepted, which step comes next and when a person is needed. Wayloop does not replace
agents or skills: it uses the ones you choose. Inside a task, the agent decides how to do the
work. Between tasks, the engine decides.

The same engine is the point where many agents coordinate: one agent per issue, lanes of work
that do not overlap, separate roles for building and reviewing, hand-overs between sessions,
and token budgets. This is the direction of the design, not a shipped feature.

## Why Wayloop

Two families of tools address half of the problem each.

- **Spec-driven tools** capture intent before code is written, but stop at the plan file.
- **Agentic loops** keep an agent working until a goal is met, but do not know the plan of the
  project they are working on.

Wayloop is designed to join the two at the scale of a whole project: a deterministic engine
runs the loop, the plan lives in your issue tracker, and an autonomy profile decides where
people stop it. The loop has four movements: decompose an idea or an existing codebase into
milestones, epics, stories, specifications and issues; execute every issue through the same
cycle; reconcile every event into a proposed change to the plan; re-plan once the change is
approved, by a person or under the recorded policy. The design is described
in [How the loop works](https://salvo8519.github.io/wayloop/concepts/the-loop/).

## What you can do today

- **Prepare a project.** `wayloop init` writes a guide configuration file; once you fill in
  the approvers, the budgets and the checks, it creates the folders of the plan, the templates
  of a specification and the ledger of the project.
- **Check the plan before agents use it.** `wayloop validate` checks briefs, specifications
  and the roadmap against their versioned schemas. Every error names the file, the line and
  the correction to write.
- **See the configuration in force.** `wayloop config show` lists every setting with where its
  value comes from.

## How it works

Each concept below has a page with the details.

- **A state machine decides every step.** The same situation always leads to the same next
  step, so the process can be tested and its result repeated.
  [The loop](https://salvo8519.github.io/wayloop/concepts/the-loop/)
- **A ledger records every decision.** You can see what happened, when and why, and a record
  changed after the fact is detected.
  [Ledger](https://salvo8519.github.io/wayloop/concepts/ledger/)
- **JSON contracts.** Agents and tools read results in a fixed, versioned format with stable
  error codes, so nothing is left to interpretation.
  [Architecture](https://salvo8519.github.io/wayloop/concepts/architecture/)
- **Gates.** The points where a person decides are explicit, and agents ask their questions on
  the issue in a fixed format.
  [Gates](https://salvo8519.github.io/wayloop/concepts/gates/)
- **Autonomy profiles.** One setting chooses which gates stay with a person and which the loop
  passes on its own, with every waiver recorded.
  [Gates](https://salvo8519.github.io/wayloop/concepts/gates/)
- **The tracker holds the plan.** The plan and its progress stay readable in your issues, with
  or without Wayloop.
  [State in the tracker](https://salvo8519.github.io/wayloop/concepts/state-in-the-tracker/)

## Install

There is no release yet. Build from source with Rust stable:

```text
git clone https://github.com/salvo8519/wayloop.git
cd wayloop
cargo build --release -p wayloop-cli
```

The binary is `target/release/wayloop`.

## Quickstart

At the root of a git repository, at an interactive terminal:

```text
wayloop init --run-by @your-handle
```

The first run writes a guide `wayloop.toml` and lists in `to_fill` the keys to fill: the token
budgets and the checks of verification. Fill them and run `wayloop init` again: it creates the
folders of the plan, the templates of a specification and the ledger. Then check the plan:

```text
wayloop validate
```

With no path, it reads every brief, specification and roadmap item of the project and prints
one JSON envelope: the documents found, or the errors with their corrections. A misspelt status
in a specification:

```text
$ wayloop validate specs/0001-demo/spec.md
```

```json
{
  "code": "artifact_schema",
  "message": "The value must be one of \"draft\", \"approved\", \"surveyed\", \"implementing\", \"done\", \"superseded\".",
  "pointer": "/status",
  "expected": ["draft", "approved", "surveyed", "implementing", "done", "superseded"],
  "fix": "draft",
  "source": { "file": "specs/0001-demo/spec.md", "line": 5 }
}
```

The output is shortened to the error; the full envelope also carries the command, the
diagnostics and the versions. The exit code is 1.

## Use it from an AI agent

An agent runs the binary and reads its JSON: every command answers in the same envelope, with
stable error codes and exit codes, a JSON pointer to the faulty value and the correction to
write, as in the example above. An MCP server and installable skills, generated from the same
command registry, are in the [roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## Commands

| Command | What it does |
| --- | --- |
| `wayloop init --run-by <handle>` | Writes a guide `wayloop.toml`, then creates the structure of the project and its ledger; run by a person at a terminal |
| `wayloop validate [<path>...]` | Checks briefs, specifications and the roadmap; reports errors with their corrections |
| `wayloop validate --input <file>` | Checks a canonical JSON input, for agents and other channels |
| `wayloop config show` | Every setting of the configuration with its source, and the settings without a value |
| `wayloop version`, `wayloop steps` | The engine version and the steps of the issue cycle |

Every command prints one JSON envelope and accepts `--input`, `--command-version`, `--dry-run`
and `--set`. The [reference](https://salvo8519.github.io/wayloop/reference/) describes each
command; the commands of the loop are in the
[roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## Architecture

One engine decides; thin adapters translate. The engine never calls a model, and agents never
write the state by hand ([ADR 0001](https://salvo8519.github.io/wayloop/project/adr/0001-rust-engine-thin-adapters/)).

| Part | Path | What it does today |
| --- | --- | --- |
| Core | [`crates/wayloop-core`](crates/wayloop-core) | Rust library with no I/O and all the decision logic: the artifact model and its validation, the configuration and its checks, the state machine of the issue cycle with the autonomy profiles, the encoding and verification of the ledger, and the entry point of every command. |
| Contracts | [`crates/wayloop-schemas`](crates/wayloop-schemas) | The types of every versioned JSON contract, from which the schemas in [`schemas/`](schemas) are generated. |
| Runtime | [`crates/wayloop-runtime`](crates/wayloop-runtime) | Reads the stored artifacts of a project and its configuration (files and `WAYLOOP_` variables) for the core, applies the plan of `wayloop init`, and writes the ledger through one locked writer. Decides nothing. |
| Command line | [`crates/wayloop-cli`](crates/wayloop-cli) | The `wayloop` binary, an adapter only: it parses arguments, calls the core and prints JSON. Commands: `init`, `validate`, `config show`, `version` and `steps`. |
| Agent content | [`.agents/`](.agents) | Roles and skills in the open Agent Skills format, with generated mirrors for Claude Code. They are used to build Wayloop itself. |
| Process | [`roadmap/`](roadmap), [`specs/`](specs), [`sprints/`](sprints), [`scripts/`](scripts) | The plan as code, synchronised with the GitHub issues; specifications with numbered requirements; sprint lanes of disjoint paths; the checks run by CI. |

Details in [Architecture](https://salvo8519.github.io/wayloop/concepts/architecture/).

## The loop contract

These rules bind every part of Wayloop. They come from the
[constitution](specs/constitution.md) and the architecture decisions, and a change to any of
them needs a new ADR and the maintainer's approval.

1. **Deterministic decisions.** All decision logic lives in the core. The same state and the
   same event always produce the same next state. A model never declares its own work
   finished: a deterministic check does.
2. **JSON contracts.** Every input and output crossing the engine boundary is JSON with a
   versioned schema; a breaking change is a new version, never an edit of the old one. One
   envelope for every command, with stable error codes and exit codes, is set out in
   [ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/).
3. **Gates.** Approval states (the council report, the roadmap, an approved specification, a
   merge) are person gates unless the autonomy profile of the project waives them
   ([ADR 0032](https://salvo8519.github.io/wayloop/project/adr/0032-configurable-autonomy-profiles/)).
   Each waiver is recorded with the policy that allows it, never as a person's approval;
   widening the autonomy and security-sensitive actions always pass a person. Agents ask
   questions on the issue, in a fixed format.
   In the core today, the autonomy profiles are one table, from which the engine computes
   the gates that stay with a person; a merge approval is withdrawn when a required check
   fails, new code is pushed or the pull request is closed.
4. **Ledger.** The ledger is append-only and hash-chained, and written only by the engine.
   The state is a function of the ledger and is tested by replay. Model output enters the
   state only after schema validation.
5. **The tracker is the database.** The plan lives in the issues, the specifications in the
   repository. A project stays readable without Wayloop.
6. **Cost is measured.** Every phase has a token budget. No embeddings and no vector store
   ([ADR 0004](https://salvo8519.github.io/wayloop/project/adr/0004-no-embeddings/)).

The status of each decision is in the
[ADR index](https://salvo8519.github.io/wayloop/project/adr/).

## Built in the open, spec-first

Wayloop is built with the process it describes. Every change starts from an issue in the
[roadmap](roadmap/roadmap.yaml); behaviour of the engine starts from a specification with
numbered requirements ([`specs/`](specs/README.md)); structural choices start from an ADR.
Agents and people follow the same rules ([AGENTS.md](AGENTS.md)), and CI checks the plan, the
conventions, the house style and the documentation on every pull request.

- Start with [CONTRIBUTING.md](CONTRIBUTING.md).
- The documentation is published in [English](https://salvo8519.github.io/wayloop/) and
  [Italian](https://salvo8519.github.io/wayloop/it/), rebuilt on every change to `main`.
  Agents can read [`llms.txt`](https://salvo8519.github.io/wayloop/llms.txt).

## License

[Apache License 2.0](LICENSE).
