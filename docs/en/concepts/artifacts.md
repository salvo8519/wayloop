# Artifacts

An artifact is one unit of the plan or of the design of a project, written in a fixed
structure: a brief, a council report, a gate issue, a milestone, an epic, a user story, a living
specification, a change delta, a task or a hand-over record. Each has a type, a stable
identifier, a status and links to the artifacts it depends on. Because the structure is fixed,
a person reviews the content and not the formatting, and an agent's output is accepted or
refused with a precise reason.

!!! note "Status"
    This page describes the artifact model of
    [SPEC-0001](https://github.com/salvo8519/wayloop/blob/main/specs/0001-artifact-model/spec.md).
    Today [`wayloop validate`](../reference/validate.md) checks every type of the model, and
    this repository runs it in CI on its own artifacts.
    [`wayloop init`](../reference/init.md) creates the folders of the artifacts of a project.
    The engine does not yet allocate identifiers or record approvals: authors write identifiers
    and statuses themselves. What comes next is in the [roadmap](../project/roadmap.md).

## The kinds of artifacts and how they link

The kinds follow the path of the loop from an idea to merged code: a brief states the idea, the
council answers it, a person approves both on a gate issue, the roadmap breaks the work into
milestones, epics, stories and tasks, and specifications state the rules the code must meet.

| Kind | What it holds | Identifier | Required links |
| --- | --- | --- | --- |
| Brief | An idea or a scope of work: problem, goals, users, what is in and out of scope, open questions | `BRIEF-0001` | None |
| Council report | The answer of the expert council to a brief: decisions, rejected alternatives, dissent, risks, questions for the maintainer | `COUNCIL-0001` | Its brief |
| Gate issue | The tracker issue on which a person approves a brief or a council report | `GATE-0001` | Its subject, the brief or the council report |
| Milestone | A release gate: the observable condition that closes it, and an optional due date | `M0`, `M12` | None; optionally the council report it came from |
| Epic | An outcome inside a milestone, in one area of the project | `EPIC-0003` | Its milestone |
| User story | A need written as "as a, I want, so that", with acceptance criteria | `STORY-0042` | Its epic and milestone; from `approved` on, at least one specification |
| Living specification | The rules of one capability: numbered requirements and acceptance criteria | `SPEC-0003` | Each acceptance criterion names an active requirement of the same specification |
| Change delta | A reviewable change of a living specification: requirements added, modified, removed or renamed | `CHANGE-0012` | Its specification and the requirements it changes |
| Task | One unit of work closed by one pull request, with its verification technique | `TASK-0107` | Its epic and milestone; every specification and requirement it cites |
| Hand-over record | What a session leaves to the next one: step reached, work left, questions, rulings, next step | `HANDOVER-12-3` | Its issue; its task, when it names one |

Two rules keep the hierarchy consistent (SPEC-0001 R9, R15):

- A task or a user story belongs to the milestone of its epic. A task whose milestone differs
  from the milestone of its epic is refused, and the error names both values.
- A task names its epic and its milestone, and every requirement it cites exists, as in
  `SPEC-0003` with `R2` and `R4`.

Links are resolved by identifier, never by path, so a specification moved to another folder
and renamed is still found (SPEC-0001 R2). A link to a superseded artifact is refused while
the artifact that holds it is still open, and the error offers the replacement as the fix
(SPEC-0001 R4).

## Where artifacts live

The plan lives in the issue tracker and the specifications in the repository
([State in the tracker](state-in-the-tracker.md)).

| Kind | Location |
| --- | --- |
| Brief | `plan/briefs/BRIEF-<seq>.yaml`, discussed on its gate issue |
| Council report | `plan/council/COUNCIL-<seq>.yaml`, discussed on its gate issue |
| Gate issue, epic, user story, task | A tracker issue with a structured block in its body; stories and tasks are sub-issues of their epic |
| Milestone | A tracker milestone with a structured block in its description |
| Living specification | `specs/<NNNN>-<capability>/spec.md` |
| Change delta | A folder of the change in the repository, reviewed with the code |
| Hand-over record | A runtime file of the engine, published as a comment on its issue |

A milestone, epic, story or task proposed before its tracker item exists is a file
`plan/items/<id>.yaml`, checked by the same schema as the tracker form. A project that keeps its
plan in `roadmap/roadmap.yaml`, as this repository does, plans its milestones there:
`wayloop validate` reads the identifier of each milestone of that file, so a link to it resolves
(SPEC-0001 R27).

## Two forms, one model

Briefs, council reports and plan items are YAML files in the form of the model. A living
specification is Markdown, written from the template `specs/_templates/spec.md`: its title line,
its header table and its sections are read into the same model before it is checked
(SPEC-0001 R12). For example, the header row `Milestone` with `M0 · Foundations` gives the
milestone `M0`, and the item `- **R2**: <text>` under `## Requirements (EARS)` gives the
requirement `R2`.

Prose is written in the language of the project. Identifiers, keys, values, Markdown headings
and status words stay in English (SPEC-0001 R6): a story whose prose is Italian passes, a story
with the key `titolo` instead of `title` is refused with the fix `title`. A Markdown header
writes the status capitalised (`Draft`); the model holds it in lower case (`draft`).

## Identifiers

An identifier is a type prefix and a sequence number, unique per type within a project
(SPEC-0001 R2, R14).

- The sequence has four digits, zero-padded, up to `9999`, then the number without padding:
  `TASK-0107`, `TASK-10000`. `TASK-107` and `TASK-00107` are refused.
- Milestones are numbered from `M0`, without leading zeros. The number records the order of
  creation, not the order of delivery: a milestone moved in the plan keeps its number.
- An identifier is independent of the file name, the path and the title, and is never reused,
  also after its artifact is superseded or deleted. A file name that differs from the `id` it
  holds gives a warning.
- Parts of an artifact are cited after its identifier: a requirement `SPEC-0003 R2`, an
  acceptance criterion `STORY-0042 AC2`, a decision `COUNCIL-0001 D3`, a question
  `COUNCIL-0001 Q1`. Part numbers have no padding and are never reused within their artifact.
- A tracker item also carries its tracker number once created. The identifier is its identity;
  the tracker number, as in `#269`, is what branches, commits and pull requests cite.

The allocation rule of the model gives a new artifact the highest sequence of its type found on
the default branch and in the tracker, plus one, superseded and removed artifacts included
(SPEC-0001 R23). Two branches can still pick the same identifier: `wayloop validate` refuses
both artifacts that carry it, each error pointing to the other, and the branch not yet merged
takes a new identifier before it merges.

## Statuses and who changes them

An artifact moves through statuses from `draft` to one of the two terminal statuses, `done` or
`superseded`. An artifact in a terminal status is not changed again.

| Status | Meaning |
| --- | --- |
| `draft` | Written, not yet approved |
| `approved` | Approved by a person, or under a waiver of the project policy; work may start |
| `surveyed` | A living specification written by the survey of an existing project, before approval |
| `implementing` | Work has started, for example its first task was claimed |
| `done` | Delivered; terminal |
| `superseded` | Replaced by the artifacts listed in its `superseded_by`; terminal |

Each kind uses only some of them:

| Kind | Statuses | Initial status |
| --- | --- | --- |
| Brief, council report | `draft`, `approved`, `superseded` | `draft` |
| Gate issue | `draft`, `done`, `superseded` | `draft` |
| Milestone, epic, user story, task, change delta | `draft`, `approved`, `implementing`, `done`, `superseded` | `draft` |
| Living specification | all six | `draft`, or `surveyed` when written by the survey |
| Hand-over record | none: a record is never changed | none |

Each transition names who may take it (SPEC-0001, Statuses and transitions):

| Kind | Transitions taken by a person | Transitions taken by the engine |
| --- | --- | --- |
| Brief, council report | `draft` to `approved`, on the gate issue; to `superseded` | None |
| Gate issue | `draft` to `done`, the approval; `draft` to `superseded`, also when a person rejects the gate | `draft` to `superseded` when its subject is superseded |
| Milestone | `draft` to `approved`, the roadmap approval; `implementing` to `done`, the gate met; to `superseded` | `approved` to `implementing`, when the first task is claimed |
| Epic | `draft` to `approved`; to `superseded` | `approved` to `implementing`; `implementing` to `done`, when every task is done or superseded and at least one is done |
| User story | `draft` to `approved`; to `superseded` | `approved` to `implementing`; `implementing` to `done`, by the same rule on the tasks of the story |
| Living specification | `draft` or `surveyed` to `approved`; `implementing` to `done`; to `superseded` | `approved` to `implementing`, when the first task that cites it is claimed |
| Change delta | `draft` to `approved`; to `superseded` | `approved` to `implementing`; `implementing` to `done`, when the delta is merged into its specification |
| Task | `draft` to `approved`; to `superseded`, also when a person approves its expansion into subtasks | `approved` to `implementing`, the claim; `implementing` back to `approved`, when the claim expires before a pull request; `approved` or `implementing` to `done`, when its closing pull request is merged |

A person's transition is an approval: the loop does not take it on its own. The one exception
is a gate that the recorded policy of the project waives
([Gates](gates.md)): the engine may then take the transition, and records it as its own act,
with the reference of the waiver, never as the act of a person. A move to `superseded` and the
move of a milestone or a specification to `done` are always the act of a person.

The status of an artifact is not the state of its issue. A task in `implementing` may be
claimed, blocked or under review in its issue cycle; `blocked` is never an artifact status. A
`done` task whose issue is reopened stays `done`: further work is a new task.

Approval of a brief or a council report is given on its gate issue. In the model, the approval
is recorded as an event of the [ledger](ledger.md), which is the authority on the status; a status
set by hand in the file, with no approval behind it, is a conflict (SPEC-0001 R17).

## How `wayloop validate` checks a project

[`wayloop validate`](../reference/validate.md) reads the artifacts of a project, `plan/briefs/`,
`plan/council/`, `plan/items/` and `specs/`, and checks them as one set. It changes nothing. In
one pass it checks:

- each artifact against the schema of its type and version: required members, unknown keys,
  values, lengths and formats;
- identifiers: their canonical form, and that no two artifacts carry the same one;
- links between artifacts, the hierarchy of milestones and epics, and the parts of each
  artifact, such as requirements and acceptance criteria;
- titles of epics and tasks, and areas against the policy of the project;
- each status against its status on the default branch, when the command finds one: a change
  must be a transition its kind allows, and a new artifact must start in an initial status.
  `validate` checks the form of a change, not who made it.

An artifact in a terminal status keeps its history: a broken link of a `done` task is a
warning, not an error (SPEC-0001 R3). The full list of checks, error codes and reasons is in the
[reference of the command](../reference/validate.md#what-is-checked).

### Example

A small project with one milestone, one epic and one task, each a plan item under
`plan/items/`. The task names an epic that does not exist:

```yaml
# plan/items/TASK-0001.yaml
kind: task
schema_version: 1
id: TASK-0001
title: timesheet record appends one entry to the log
status: draft
epic: EPIC-0002
milestone: M1
verification: [tdd]
area: core
```

Run from the root of the project, `wayloop validate` exits with code 1 and reports the field,
the missing identifier and the line of the file:

```json
{"code": "link_missing", "message": "TASK-0001 links EPIC-0002, which no artifact of the set carries.", "pointer": "/epic", "reason": "missing", "source": {"file": "plan/items/TASK-0001.yaml", "line": 6}, "document": 2}
```

With `epic: EPIC-0001`, the epic of the set, the command exits with code 0 and lists the three
artifacts with their kind, identifier and status. The project has no policy file, so the
default policy applies, and the result says so in `meta.defaults_applied`.
