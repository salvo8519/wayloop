---
hide:
  - navigation
  - toc
---

<div class="wl-hero" markdown>

![Wayloop](assets/brand/mark.svg){ width="96" }

# Wayloop

<p class="wl-tagline">Spec-driven agentic loop.</p>

<p class="wl-promise">From idea to merged code, in your issues, with the autonomy you choose.</p>

Wayloop runs a software project with coding agents, from the first idea to the merged pull
request. Specifications capture intent, a deterministic loop moves the work forward, the plan
lives in your issue tracker, and people decide at the gates the project keeps.

Your agents write the code. Wayloop makes the work around the code a process you can trust:
an engine decides whether the work of an agent is accepted, which step comes next and when a
person must decide, and records every decision.

[How the loop works](concepts/the-loop.md){ .md-button .md-button--primary }
[Architecture](concepts/architecture.md){ .md-button }

</div>

!!! note "Status"
    Pre-alpha, no release yet. Today you can build Wayloop from source, prepare a project with
    `wayloop init`, check its briefs, specifications and roadmap with `wayloop validate`, and
    see the configuration in force with `wayloop config show`
    ([reference](reference/index.md)). The concept pages describe the design and state, on
    each page, what of it exists today. The order of the work is in the
    [roadmap](project/roadmap.md).

## One issue, from start to merge

1. The engine assigns the issue to one agent, in an isolated copy of the code.
2. When the agent says the work is done, the checks and the checklist of the issue decide.
3. A failure goes back to the agent with a precise note; the same failure repeated asks a
   person whether to retry or stop.
4. A different agent reviews the work; a disputed point is redone on its own.
5. Code pushed outside the loop sends the work back to verification.
6. Sensitive changes wait for a person's approval, which lapses when the code changes.
7. Every decision is recorded in a ledger that is only ever appended to.

This cycle is the design being built. The engine already applies about half of its rules in
code, under test; no agent runs through it yet. The first complete run of one issue is the
milestone the work is aimed at now.

## Why not just agents with skills, or an agentic loop

They make one agent work well, but the agent itself decides whether it followed the method,
and rules written as instructions can be skipped or forgotten. Wayloop moves the rules into an
engine and uses the agents and skills you choose: inside a task the agent decides how to do the
work; between tasks the engine decides. Coordinating many agents through the engine (one agent
per issue, lanes, separate roles, hand-overs, budgets) is the direction of the design, not a
shipped feature.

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
in [How the loop works](concepts/the-loop.md).

<div class="grid cards wl-features" markdown>

-   __Work is accepted on evidence__

    ---

    An agent's "done" is checked by deterministic checks, never taken on its word. A state
    machine written in Rust chooses every step, so the same situation always leads to the same
    next step.

    [Architecture](concepts/architecture.md)

-   __Your plan stays in your tracker__

    ---

    Plan, progress, decisions and questions live in your issues; specifications live in the
    repository. Remove Wayloop and the project still reads.

    [State in the tracker](concepts/state-in-the-tracker.md)

-   __You choose where people decide__

    ---

    An autonomy profile sets which gates stay with a person and which the loop passes on its
    own, with every waiver recorded. Questions reach the issue in a fixed format.

    [Gates](concepts/gates.md)

-   __Every decision can be audited__

    ---

    Events are appended to a hash-chained ledger, so a record changed after the fact is
    detected, and the state can be rebuilt from it.

    [Ledger](concepts/ledger.md)

-   __Existing code is understood first__

    ---

    On an existing codebase, a survey maps the code and writes documentation that cites file
    and line for every claim. No embeddings.

    [Brownfield survey](concepts/brownfield-survey.md)

-   __Cost is a budget, not a surprise__

    ---

    Every phase has a token budget, and the ledger measures the cost of each issue, so that the
    cost of the loop is known, not guessed.

    [The loop](concepts/the-loop.md)

</div>

## For agents

This documentation is also published as plain text for agents:
[`llms.txt`](https://salvo8519.github.io/wayloop/llms.txt) and
[`llms-full.txt`](https://salvo8519.github.io/wayloop/llms-full.txt).
