# SPEC-0007: Gates, questions and roadmap reconciliation

| | |
| --- | --- |
| Status | Draft |
| Milestone | M2 · Tracker and loop |
| Owner | @salvo8519 |
| Related | ADR 0012, ADR 0032, #62, #72, #73, #74, #75, #167, #172, #175, #372 |
| Commit scope | state |

## Problem
People decide at the gates, and the plan must follow reality. Questions must reach people where they work, and every event must turn into a proposed change of the plan, never a silent one.

## Scope
**In scope:** Approval states on the tracker (ADR 0012); the question format; answers and resumption; reconciliation of events into proposed roadmap changes; hand-over comments; the merge event that restarts the loop.

**Out of scope:** The council report gate content (SPEC-0012).

## User stories
- As a maintainer, I want questions in a fixed short format on the issue, so that I can answer from my phone.
- As a maintainer, I want every change to the plan proposed as a readable difference, so that I approve it in seconds.

## Requirements (EARS)
- **R1**: WHEN an agent needs a decision, THE ENGINE SHALL label the issue needs-decision and post context, options with cost and a recommendation.
- **R2**: WHEN an answer is posted by an authorised person, THE ENGINE SHALL record it and resume the issue from the waiting step.
- **R3**: WHEN an issue closes, a pull request merges, a request arrives or work is discovered, THE ENGINE SHALL produce a proposed roadmap change.
- **R4**: THE ENGINE SHALL never apply a roadmap change without the approval of a recorded approver, or a waiver of its `roadmap_change` gate under the autonomy profile of the recorded policy, recorded as `gate_waived` and never as an approval (SPEC-0002 R17; #372, ADR 0032 D1 and D4, decided by the maintainer on 2026-11-28). A change is waived only when its reconciliation was opened by the engine or by a request of a recorded approver, while a sprint is active and within `limits.waived_roadmap_changes` per sprint; otherwise its gate waits for a person (SPEC-0002 R67; #372, B1 and M3, decided by the maintainer on 2026-11-28). A waived change applies the validated proposal of the result decided with it, whose `{file, sha256}` `gate_waived` carries (SPEC-0002 Q33, decided by the maintainer on 2026-11-28).
- **R5**: THE ENGINE SHALL publish a hand-over comment at the end of every session, rendered from the validated summary.
- **R6**: THE ENGINE SHALL ignore events produced by its own bot except to create proposals, and group them.
- **R7**: WHEN a merge adds or removes code comments of the form `shortcut: <limit>, <when to revisit>`, THE ENGINE SHALL propose discovered work for the new ones and close the proposals of the removed ones.
- **R8**: WHEN a learning recorded in hand-overs is repeated or confirmed by a reviewer, THE ENGINE SHALL propose it as a pattern in the instruction files of the touched directories for every supported agent (AGENTS.md, CLAUDE.md and the others of SPEC-0017), refusing story-specific notes.
- **R9**: WHEN the loop opens a question, waits at a gate, finishes, fails or exhausts a budget, THE ENGINE SHALL send a notice in controlled English with the issue link to every configured channel.
- **R10**: WHEN `gate_waived` is recorded with the mark `critical` (SPEC-0002 R63), THE ENGINE SHALL notify the recorded approvers on the tracker and on every configured channel, with the gate class, the subject, the profile and the policy revision; the notification is information and never stops the loop or any subject (#372, ADR 0032 D4, decided by the maintainer on 2026-11-28); it is delivered no later than the pull request that widens the constant of SPEC-0002 R65 (#372, B9, decided by the maintainer on 2026-11-28).

## Acceptance criteria
- **AC1** (R2): Given a question answered by a person without permission, when processed, then it is ignored and the reason recorded. Verification: TDD.
- **AC2** (R3): Given a merged pull request that leaves a story incomplete, when reconciled, then a proposal adds the missing task. Verification: end-to-end.
- **AC3** (R6): Given ten bot events in one minute, when processed, then one grouped proposal is created. Verification: TDD.
- **AC4** (R7): Given a merge that adds two shortcuts, when reconciled, then one proposal lists both with file and line. Verification: TDD.
- **AC5** (R8): Given two sessions recording the same learning for a directory, when reconciled, then one proposal adds it to the instruction files of that directory for every supported agent. Verification: TDD.
- **AC6** (R9): Given a question opened in an unattended run, when processed, then one notice reaches each configured channel. Verification: TDD.
- **AC7** (R10): Given a `gate_waived` of `merge` of the tier `contract` under the profile `delegated`, with `critical` true, when processed, then one notice naming the issue, the gate class, the profile and the policy revision reaches the tracker and each configured channel, and the next steps of the engine are unchanged; given a `gate_waived` with `critical` false, then no notice of R10 is sent. Verification: TDD.
- **AC8** (R4): Given a proposed roadmap change whose `roadmap_change` gate the recorded policy waives, when it is processed, then the change is applied with `gate_waived` recorded and no `approval_recorded`; given a policy that keeps that gate, a reconciliation opened by a request of a person who is not a recorded approver, or a sprint whose waived changes reached `limits.waived_roadmap_changes`, then the change waits for an approval. Verification: TDD.

## Interfaces
- Labels needs-decision and approved; reusable GitHub workflow on pull request merge.

## Open questions
- [ ] Approvals by comment keyword, by reaction, or by label only?
