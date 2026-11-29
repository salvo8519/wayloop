# SPEC-0006: Loop runtime: scheduler, workers, worktrees and budgets

| | |
| --- | --- |
| Status | Draft |
| Milestone | M2 · Tracker and loop |
| Owner | @salvo8519 |
| Related | ADR 0013, #11, #61, #66, #67, #68, #76, #178, #309, #376, #395 |
| Commit scope | runtime |

## Problem
Independent work should run in parallel to save time, without making the state non-deterministic or letting agents edit the same files.

## Scope
**In scope:** Asynchronous runtime around the pure core (ADR 0006); queue derived from the state; worker pool with a concurrency limit; one git worktree per issue (ADR 0013); lanes with disjoint paths; single ledger writer; token budgets per phase and per sprint; batching of tracker calls; in-session and unattended modes.

**Out of scope:** The agent executors (SPEC-0008).

## User stories
- As a maintainer, I want independent issues to progress at the same time while I am away, so that the project moves faster.
- As a maintainer, I want a hard cap on cost, so that an unattended run never surprises me.

## Requirements (EARS)
- **R1**: THE ENGINE SHALL derive the queue of ready work from the state, without an external broker.
- **R2**: THE ENGINE SHALL run at most the configured number of workers at once.
- **R3**: THE ENGINE SHALL give each running issue its own git worktree and remove it after merge, with approval.
- **R4**: THE ENGINE SHALL reject a sprint whose lanes declare overlapping paths.
- **R5**: THE ENGINE SHALL send every worker result to one writer that validates it and appends it to the ledger in order.
- **R6**: WHEN a token budget of a scope is exhausted, THE ENGINE SHALL apply SPEC-0002 R29, which defines the scopes and the steps that stop, and report the stop reason `budget_exhausted` naming the scope.
- **R7**: THE ENGINE SHALL run both inside a session, triggered by a stop hook, and unattended, through wayloop run.
- **R8**: WHEN an attempt fails verification, THE ENGINE SHALL record a failure note (what was tried, what failed, the first error, what to try next), discard the branch and worktree, start the next attempt from the notes, and open a question after the configured number of attempts.
- **R9**: WHEN a phase or a sprint starts, THE ENGINE SHALL set its verification reserve, in agent invocations, to the sum of the reserves of R11 of the work it plans, and SHALL spend those invocations only on the dispatches of `review`; the token budgets of its scopes are a separate limit (SPEC-0002 R29). WHEN an issue of the tier `small` leaves `verify` for `review` because SPEC-0002 R72 prevents its skip of `review`, THE ENGINE SHALL raise the reserve of that issue from none to the reserve of the tier `substantial` at that moment, and SHALL apply the check of R10 to the increase at that moment, as to the reserve of the next issue to build: while the reserve left cannot fund it, no dispatch of `review` of that issue starts and the stop reason is `verification_reserve_exhausted` (#376, SPEC-0002 second critic pass, A8, decided by the maintainer on 2026-11-29).
- **R10**: IF the verification reserve left in invocations (R11) cannot fund the reserve of the next issue to build, THEN THE ENGINE SHALL start no new build step, verify the work already built, and report the stop reason `verification_reserve_exhausted` of SPEC-0002 naming the phase or the sprint. An issue that needs a new review pass, because it returns to `build` (SPEC-0002 I14, I19) or repeats `review` after a `needs_validation` answer (SPEC-0002 table Holds), enters this check as the next issue to build and must find its own reserve again. The check is a readiness condition of the core, added to SPEC-0002 together with this specification (M2).
- **R11**: THE ENGINE SHALL count the verification reserve in agent invocations and the token budgets in tokens, as two separate limits with the units of SPEC-0002 section Limits and budgets, and SHALL size the reserve of an issue from its risk tier (SPEC-0002, Risk tier) to one complete review pass with its retries, with the formula of SPEC-0002 section Limits and budgets, Units, from the recorded `limits.executor_retries` (decided by the maintainer on 2026-11-22, SPEC-0002 Q13); with the default of 2, `contract` gives four invocations, `substantial` three and `small` none, except an issue of the tier `small` whose skip of `review` SPEC-0002 R72 prevents, which runs `review` as the tier `substantial` and reserves as that tier, three invocations with the default, from the moment R9 raises its reserve (#376, SPEC-0002 Q43, decided by the maintainer on 2026-11-29). THE ENGINE SHALL also keep, for each issue, a closing reserve of one agent invocation, apart from the verification reserve and from the token budgets: WHEN the checkout of an issue is released with the reason `held` (SPEC-0002 R88), its last holder may run one closing turn, used only to push the work in progress to the branch of the issue and to record its hand-over (SPEC-0002 R90, S5; SPEC-0003 R12); the closing turn is exempt from an exhausted budget scope of the issue, its provider tokens are recorded and counted in the scopes of the issue beyond their budgets, and it is not drawn from the verification reserve of R9. This requirement is the one place that defines the closing reserve (#376, SPEC-0002 second critic pass, A5, decided by the maintainer on 2026-11-29).
- **R12**: THE ENGINE SHALL record the tokens and the cost of every invocation for the cost report (SPEC-0004); WHEN the token budget of a scope of a step is exhausted, THE ENGINE SHALL start no new step in that scope, as SPEC-0002 R29 says, except a dispatch of `review` covered by the verification reserve, which is exempt so that work already built is always verified (decided by the maintainer on 2026-11-22, SPEC-0002 section Limits and budgets, Units), and SHALL NOT stop the steps of other scopes.

## Acceptance criteria
- **AC1** (R2): Given three independent issues and a limit of two, when run, then never more than two workers are active. Verification: TDD.
- **AC2** (R5): Given workers finishing in random order, when the ledger is replayed, then the state is the same for every order. Verification: property test.
- **AC3** (R6, R12): Given a sprint budget of N tokens, when the tokens of the sprint reach N, then no new step of an issue of the sprint starts, except a dispatch of `review` covered by the reserve, and the stop reason is `budget_exhausted` naming the sprint. Verification: TDD.
- **AC4** (R8): Given a failed attempt, when the next attempt starts, then its brief contains the note and the previous branch no longer exists. Verification: TDD.
- **AC5** (R9, R10): Given a plan of several issues, its verification reserve and the token budget of the sprint exhausted after every issue is built, when the next steps are computed, then the dispatches of `review` of every built issue are still proposed and draw on the reserve, and no other step draws on it; given an issue whose review moves it back to `build` (SPEC-0002 I14), then it is the next issue to build and starts only when the reserve left funds its reserve again. Verification: TDD.
- **AC6** (R10): Given a verification reserve left that cannot fund the reserve of the next issue to build, when the next step is computed, then no build step starts, the review of the work already built is still proposed, and the stop reason is `verification_reserve_exhausted` naming the sprint, not `budget_exhausted`. Verification: TDD.
- **AC7** (R9, R10, R11): Given a plan of one issue of each tier, `contract`, `substantial` and `small`, when the phase starts with the default `limits.executor_retries` of 2, then the reserve is seven invocations (4 + 3 + 0); given `limits.executor_retries` of 3, then it is eight (4 + 4 + 0); given the default and the issue of the tier `small` whose `verify` passes with a checked item of the kind `requirement` not confirmed, so that SPEC-0002 R72 prevents its skip of `review`, when it leaves `verify` for `review`, then the reserve of that issue rises from none to three, so that the plan needs ten invocations (4 + 3 + 3), and the three are funded from the reserve left of the phase, checked under R10 at that moment; given a reserve left that cannot fund the three, then no dispatch of `review` of that issue starts and the stop reason is `verification_reserve_exhausted` naming the phase; given an issue whose checkout is released with `held` while its budget scope `issue` is exhausted, then one closing turn of its last holder is accepted with its hand-over, its tokens are counted in the scope, and the verification reserve is unchanged (#376, SPEC-0002 Q43 and second critic pass, A5 and A8, decided by the maintainer on 2026-11-29). Verification: TDD.
- **AC8** (R12): Given no active sprint, the token budget of milestone M1 exhausted and a ready issue of milestone M2 whose budget is not, when the next step is computed, then no step of an issue of M1 is proposed and the stop reason is `budget_exhausted` naming M1, the claim of the issue of M2 is still proposed, and the tokens of every invocation appear in the cost report. Verification: TDD.

## Interfaces
- wayloop run [--unattended] [--max-workers N]; runtime crate built on an asynchronous executor.

## Open questions
- [ ] Default concurrency limit: three, as in the current process, or derived from the budget?
- [ ] Does the runtime realign the worktree of an issue with the recorded head of its pull request before it runs `verify`, and how (fetch and fast-forward only, or refuse to verify and report), when the pull request has moved to a head pushed outside the engine? SPEC-0002 already bounds the case: a `verification_result` that names a head the pull request had before its recorded head is rejected with `result_head_mismatch` (SPEC-0002 I10, R37), its retries are counted under `limits.executor_retries`, and the retries end in the hold `executor_failure` that a person sees (SPEC-0002 I28, I29). The question is whether the runtime avoids that hold by realigning first (raised by the maintainer on 2026-11-28, final check 5 of SPEC-0002; criterion: stability and maintainability).
