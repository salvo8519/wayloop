# SPEC-0009: Living specifications and change deltas

| | |
| --- | --- |
| Status | Draft |
| Milestone | M3 · Living specifications and survey |
| Owner | @salvo8519 |
| Related | ADR 0014, #79, #82, #83, #84, #85, #174, #309 |
| Commit scope | specs |

## Problem
Specifications written once stop governing the code. The current behaviour must always be readable, and every change must be a reviewable delta merged at closure.

## Scope
**In scope:** Specifications by capability; change folders with proposal, design, delta and tasks; delta operations (added, modified, removed, renamed); consistency analysis; bounded clarification questions; requirement-quality checklists; convergence of code and specification; verification technique per task.

**Out of scope:** The survey of existing code (SPEC-0010).

## User stories
- As an analyst, I want to read what the system does today in one place, so that I can plan the next change.
- As a reviewer, I want to see only what a change adds, modifies or removes, so that review is fast.

## Requirements (EARS)
- **R1**: THE ENGINE SHALL keep one living specification per capability.
- **R2**: THE ENGINE SHALL represent every change as a delta of requirements with the operations added, modified, removed and renamed.
- **R3**: WHEN a change closes, THE ENGINE SHALL merge its delta into the living specification and archive the change.
- **R4**: THE ENGINE SHALL analyse a change for consistency between specification, plan and tasks without modifying them.
- **R5**: THE ENGINE SHALL ask at most a configured number of clarification questions and write the answers back into the specification.
- **R6**: THE ENGINE SHALL compare the code with the specification and append the missing work as tasks.
- **R7**: THE ENGINE SHALL require a verification technique for every task.
- **R8**: WHERE an acceptance criterion uses the technique judge, THE ENGINE SHALL have an agent other than the implementer score the result against the written rubric, record score and reasons, and open a question after two scores below the threshold.
- **R9**: THE ENGINE SHALL declare an acceptance criterion met only through a `covered` coverage unit (SPEC-0003, Coverage and verification); a passing test whose name refers to the criterion is not sufficient.
- **R10**: WHEN a verdict is `needs_validation`, THE ENGINE SHALL open a question on the issue (SPEC-0007 R1) that states the missing fact, the evidence gathered and who can answer it.
- **R11**: WHEN a convergence run starts, THE ENGINE SHALL verify only the units in `planned`, `uncovered`, `needs_validation` or `stale`, and carry the others forward with their evidence.
- **R12**: THE ENGINE SHALL report the coverage of a specification as the list of its units with their state, their evidence and the commit it was produced on, never as a single figure alone.

## Acceptance criteria
- **AC1** (R2): Given a delta that modifies a missing requirement, when validated, then it fails with the requirement id. Verification: TDD.
- **AC2** (R3): Given a closed change, when archived, then the living specification contains the merged requirements. Verification: TDD.
- **AC3** (R4): Given a plan task without a requirement, when analysed, then it is reported. Verification: TDD.
- **AC4** (R8): Given a criterion with technique judge, when verified, then score and reasons are recorded. Verification: TDD.
- **AC5** (R9): Given a criterion with a passing test and no `covered` unit, when the change is analysed, then the criterion is reported as not met. Verification: TDD.
- **AC6** (R10): Given a `needs_validation` verdict, when processed, then one question is opened with the missing fact and the issue waits at the gate. Verification: TDD.
- **AC7** (R11): Given a second convergence run with no code change, when run, then no verifier is dispatched. Verification: TDD.
- **AC8** (R12): Given a specification with mixed coverage, when reported, then every unit appears with state, evidence and commit. Verification: contract test.

## Interfaces
- wayloop spec new | analyze | clarify | converge | archive.

## Open questions
- [ ] Filtered reading of specifications by requirement id only, or also by tag?
- [ ] Re-anchor cited line ranges along merges? For M1 a covered unit is `stale` when a merge changes a file it cites (SPEC-0003 R16, Q12, decided by the maintainer on 2026-11-22). With this specification, the git adapter could report the changed ranges of each merge and the engine re-anchor the citations of each verdict along the chain of merges, so that fewer units become stale; R16 of SPEC-0003 would then be amended to "a line cited by".
