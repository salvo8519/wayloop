# ADR 0032: Configurable autonomy: profiles of the loop, with verification and rollback in place of person gates

Status: Accepted · 2026-11-28 (milestone M1 · Engine core; decided by the maintainer on 2026-11-28 in #369; rollback specification planned in #370; supersedes ADR 0029)

## Context

Wayloop exists to make agentic development cyclic, verified and automatic, with control and
rollback, for agents and for people. Constitution principle IV, as amended by ADR 0029, makes
every approval state a gate that the loop cannot pass, with one exception: the merge of a change
of tier `small`, waived by the project policy and recorded as `gate_waived`.

SPEC-0002 opens person gates of the kinds `brief`, `council_report`, `roadmap`,
`roadmap_change`, `specification`, `merge`, `configuration` and `question` (section Approval
states). With all of them in force, a project of ordinary size stops at every report, every plan,
every specification and every merge that is not `small`. The loop becomes an approval workflow:
the person reviews outputs one by one, and the cycle the product exists for does not happen.

The forces are:

- **Purpose.** The loop must be able to run without a person at each step, or it has no
  advantage over a chat with an agent.
- **Control.** A person must decide how much the loop may do alone, see what it did, and stop or
  undo it.
- **Audit.** The ledger is the audit record (ADR 0003). It must say what happened: a step taken
  by the engine under a policy is never recorded as the act of a person (ADR 0029).
- **No self-promotion.** An agent, or the engine account, must never widen its own autonomy
  (ADR 0029, SPEC-0002 R44, R45, R46).
- **Different projects, different risk.** A library maintained by one person, a product with
  contracts used by others and an exploratory prototype need different amounts of supervision.

ADR 0029 answered these forces for one gate and one tier. This record generalises it and
supersedes it.

### Options considered

**(a) Keep the gates as today.** Every approval state is a person gate; the only waiver is the
merge of tier `small`.

- For: the simplest model; the specifications already describe it; every decision has a person
  in the ledger.
- Against: the loop stops at every phase, so throughput is bounded by the attention of one
  person. The safety it gives is partly nominal: a person who approves twenty pull requests a day
  reads none of them closely. It contradicts the purpose stated above.
- Rejected.

**(b) A per-gate list only.** The policy lists, gate kind by gate kind, which gates are waived.

- For: maximum precision; one mechanism; a direct extension of `merge_waived_tiers`.
- Against: every project must reason about every gate kind, and the list grows with each new
  kind. Two projects that mean "stop me only when it matters" write two different lists, and
  neither states that intent. A new gate kind added by a later version has no defined behaviour
  in an existing list: it is either waived silently or stops the loop unexpectedly. The list is
  hard to review as a whole, so a widening hides in it.
- Rejected as the sole mechanism; kept as the override layer of option (c).

**(c) Named profiles plus per-gate overrides.** The policy names a profile, which states the
intent and fixes the default of every gate kind, including kinds added later; overrides add or
remove single gate classes on top of it.

- For: the intent is readable in one word and reviewable; new gate kinds get a defined default
  from each profile; the common cases need no list; the uncommon ones remain expressible. The
  order of profiles gives a direction of change (wider or narrower), which the configuration
  gate needs.
- Against: two layers to understand instead of one; the profiles become part of the contract and
  their content changes only with a new version of the policy contract; the precedence of
  overrides over profiles must be specified exactly.
- Chosen.

**(d) Adaptive autonomy.** The engine widens or narrows autonomy from the history of the
project (for example, the rate of passed reviews).

- For: autonomy follows the evidence.
- Against: the engine would widen its own autonomy, which this record forbids; the result depends
  on history in a way a reviewer cannot check at a glance. It can be reconsidered later as a
  reconciliation proposal (SPEC-0007) that a person approves, never as an automatic change.
- Rejected.

## Decision

Option (c). All decisions below were taken by the maintainer on 2026-11-28 (#369). The
granularity of overrides (D1), the content of the profile `critical` (D1), the merge of
security-sensitive paths in the floor (D3), the resolutions of waived questions (D4) and the
enabling of profiles together with rollback (D7) were proposed in the draft of this record and
confirmed by the maintainer on the same day.

### D1. Autonomy is a profile plus overrides in the project policy

- The project policy (SPEC-0021) holds `autonomy` with a `profile` and a list of `overrides`.
  Each override adds or removes one gate class. A gate class is a gate kind of SPEC-0002,
  refined where the kind has a variant that matters: `merge` by tier (`small`, `substantial`,
  `contract`) and `question` by category (decided by the maintainer on 2026-11-28).
- The effective set of person gates is the set of the profile, then the overrides applied in the
  order written, then the floor of D3 applied last. An override cannot remove a gate of the floor;
  a policy that tries is refused, and nothing is recorded.
- The profiles, from the narrowest to the widest:

| Gate class | `supervised` | `critical` | `delegated` |
| --- | --- | --- | --- |
| `brief`, `council_report`, `roadmap`, `roadmap_change`, `specification` | Person gate | Waived | Waived |
| `merge` of tier `small` | Person gate | Waived | Waived |
| `merge` of tier `substantial` | Person gate | Waived | Waived |
| `merge` of tier `contract` | Person gate | Person gate | Waived |
| `question` of the categories `repeated_failure`, `needs_validation`, `decision`, `methodology_choice`, `broken_plan`, `outside_worktree`, `invalid_tracker_block`, `lane_overlap`, `rollback_blocked` | Person gate | Person gate | Waived, with the resolution of D4 |
| Stop `rejected_awaiting_input` after a rejection by a person (R12) | Person action | Person action | Person action |
| Floor of D3 | Person gate | Person gate | Person gate |

- `supervised` is the behaviour of today without any waiver. The waiver of ADR 0029 is written
  as `supervised` with the override that removes `merge` of tier `small`.
- `critical` keeps a person where the loop needs a decision it cannot take from evidence: holds
  that need a decision (repeated failure, questions of agents), review not passed
  (`needs_validation`), rejections, and the merge of contract changes (decided by the
  maintainer on 2026-11-28).
- `delegated` lets the engine proceed: every gate outside the floor is waived.
- A rejection is always a person's act, because a waived gate is never rejected. Once a person
  has rejected, the stop of R12 waits for a person in every profile.
- Amended on 2026-11-28 (#372, decided by the maintainer on 2026-11-28): the policy holds the
  autonomy flat, as members at its root: `autonomy_profile`, and the overrides in two sorted
  lists, `waived_gates` (which remove a gate class) and `kept_gates` (which add one), in place of
  one member `autonomy` with an ordered list `overrides`. A gate class named in both lists is
  refused, not resolved by the order written. Reason: a nested `autonomy` puts an override at a
  fifth level of objects in the `gate_opened` of a configuration gate, beyond ADR 0009 C4, and
  an ordered list breaks the sorted lists of the flat policy of #356. The effective set is the
  profile, then the two lists, then the floor (SPEC-0002 R60).

### D2. Default profile

`wayloop init` records the profile `delegated` in the first `policy_set` unless the person gives
another. The default is listed in `meta.defaults_applied`, as every default of `genesis` is
(SPEC-0002 R53). The person who runs `wayloop init` is the approver of that first revision.
The default holds only with rollback in place: see D7.

**Amendment of 2026-11-28 (#370, decided by the maintainer on 2026-11-28).** While the engine does
not enable the profiles `critical` and `delegated` (D7), the default of `wayloop init` is
`supervised` with the waiver of the merge of tier `small`, as SPEC-0002 R53 states. A project
initialised with `supervised` never moves to `delegated` by itself: a new version of the engine
never changes a recorded profile (SPEC-0002 R53), and a move to a wider profile passes the gate of
kind `configuration` (D3).

### D3. The floor: what no profile or override waives

- **Widening the autonomy or the configuration.** A change of the configuration that loosens it,
  including a move to a wider profile and an override that removes a gate class, opens a gate of
  kind `configuration` that only a recorded approver resolves (SPEC-0002 R45). A change that
  narrows applies at once. The order of profiles is `supervised`, `critical`, `delegated`; a move
  to the right loosens, a move to the left tightens; adding a gate class tightens, removing one
  loosens.
- **Security-sensitive actions.** Questions of the categories `security_sensitive_action` and
  `irreversible_action`, and every action that touches secrets, permissions, or performs a
  destructive or irreversible operation, keep a person gate in every profile. The merge of a
  change whose changed paths match the paths that the policy marks as security-sensitive (for
  example workflow definitions and permission files) keeps its merge gate in every profile
  (decided by the maintainer on 2026-11-28). Marking a path tightens; unmarking it loosens.
- **The engine account is never an approver** (SPEC-0002 R44, R46). No profile changes this.
- Everything else is delegable, contract merges included.
- Amended on 2026-11-29 (#376, decided by the maintainer on 2026-11-29): the floor also keeps the
  merge gate of an issue while the recorded policy lists no required check, since no check on
  the tracker then confirms the head that merges (SPEC-0002 R61, R78). "Everything else is
  delegable" reads with this addition.

### D4. A waiver is recorded as a waiver, and people are informed

- Every waived gate is recorded as `gate_waived` with the gate class, the subject, the profile,
  the policy revision and the approver of that revision. It is never recorded as
  `approval_recorded`, `question_answered` by a person, or `gate_resolved` by a person.
- A waived question takes a fixed resolution, stated per category in the specification and
  recorded in `gate_waived`. No resolution may pass work that neither a deterministic check nor
  an agent review has accepted (resolutions decided by the maintainer on 2026-11-28):
  - `decision`, `methodology_choice`, `broken_plan`, `outside_worktree`: the recommendation of
    the question is taken and reaches the next brief;
  - `repeated_failure`: `stop`; the issue stays held, so that a failing issue never retries
    without bound (SPEC-0002 explorer property E5);
  - `needs_validation` raised by a tally (I38): treated as `uncovered`; the issue returns to
    `build` and the attempt is counted under R27;
  - `needs_validation` raised because the task has no coverage unit (I46): not waivable, because
    the waiver would pass work that no lens can verify; the issue stays held;
  - `invalid_tracker_block`: no answer; the hold remains until a valid `plan_observed` withdraws
    it;
  - `lane_overlap`, raised by the engine when the changed paths of an issue overlap another
    active lane: `rebuild`; the attempt is counted and the issue returns to `build`, so that no
    change that overlaps another lane reaches the merge without a person; at the limits of
    attempts, the `repeated_failure` that follows takes its own resolution (amended on
    2026-11-29, #376, decided by the maintainer on 2026-11-29: a category of its own with fixed
    options `rebuild`, `proceed` and `wait`, so that `broken_plan` keeps its meaning above, a
    recommendation that reaches the next brief; SPEC-0002 R85).
  - `rollback_blocked` (SPEC-0023): `stop`; the rollback stays held (amendment of D7).
- A waived gate of a class that the profile `critical` keeps is a **critical waiver**. The engine
  marks it as such in `gate_waived`, and the adapters notify the approvers. A notification is
  information, never a stop.

### D5. A gate or a hold stops one subject, never the loop

A pending gate or a hold stops only its subject and the work that depends on that subject. Every
other lane continues. A pending `configuration` gate keeps the recorded configuration in force
and stops nothing. This is a rule of the state machine, checked by the explorer.

### D6. The actor rule gains a third case

The actor rule of SPEC-0001, as held as data by #347, states that a transition is allowed only to
the actor it names, the actor being who decides. It gains a third case: a transition whose actor
is a person may be taken by the engine when the recorded policy waives the gate that guards it.
The transition is recorded with the engine as actor and with a reference to the `gate_waived` that
allows it. A transition guarded by a gate of the floor never has this case.

### D7. Without person gates, safety comes from verification and rollback

- The loop relies on the mechanisms already decided: deterministic checks decide when work is
  finished (constitution I); review by agents other than the author, with separate lenses
  (SPEC-0002 R49); the hash-chained ledger (ADR 0003); and the explorer properties of SPEC-0002:
  no merge at an unverified head (E3), no stuck state (E4), no unbounded cycle (E5).
- **Rollback is a required capability.** A person, and the engine on a deterministic trigger, must
  be able to undo the work of an agent. The ledger is never rewritten; a rollback is appended. The
  decision of a rollback narrows the state and opens no gate. Version 1 of the rollback
  specification (SPEC-0023) covers the merge of a pull request: it reverts the merge through a new
  change of the loop. Restoring the status of an artifact through a compensating event belongs to
  a later version of that specification.
- **Profiles and rollback ship together.** The engine enables the profiles `critical` and
  `delegated`, and every waiver beyond the merge of tier `small` that ADR 0029 already allowed,
  only once rollback (#370) is delivered, in the same milestone. No project runs with waived
  gates without rollback (decided by the maintainer on 2026-11-28).
- **Amendment of 2026-11-28 (#370, decided by the maintainer on 2026-11-28).** A configuration is
  rolled back by correcting the project file and starting a run (SPEC-0002 R45), never by a
  rollback. Until the later version covers artifact statuses and plan changes, designed on the
  real case of stopping issues already started, the safety for statuses is `superseded` plus
  `stop_requested`. "Rollback is delivered" means version 1 with its runtime and tracker parts
  (SPEC-0023 R37); until then the constant `ENABLED_AUTONOMY_PROFILES` of SPEC-0002 R65 enables
  only `supervised`, and the default of D2 is `supervised` (amendment of D2). The question
  category `rollback_blocked` of SPEC-0023 is listed in the table of D1 and in D4.

### D8. Constitution principle IV is amended

Principle IV reads, from this record: approval states are person gates unless the recorded project
policy waives them under its autonomy profile; the engine records each waiver with the policy
revision and its approver, never a person's approval; widening the autonomy or the configuration,
and security-sensitive actions, always pass a person. The amendment is in
`specs/constitution.md`, dated 2026-11-28.

### D9. Governance of this repository is unchanged

The rule of `AGENTS.md` that pull requests changing `crates/`, `schemas/` or an SDK wait for the
maintainer governs this repository while the engine does not run itself. This record does not
change it.

### Relation to ADR 0029

This record generalises ADR 0029: its rules hold as the case `supervised` with the override that
removes `merge` of tier `small`, except the rule that only tier `small` may be waived, which this
record replaces. ADR 0029 is therefore `Superseded by ADR 0032` (decided by the maintainer on
2026-11-28); its text is kept as the record of the first step.

## Consequences

### Easier

- The loop runs without a person at each step, which is its purpose. A person sets the intent in
  one word and is called at the points that the profile names.
- The audit record stays true: every step taken under a waiver names the policy revision and the
  person who approved it.
- Projects with different risk use the same engine with a different profile.
- New gate kinds receive a defined behaviour from every profile.

### Harder

- Safety moves from human attention to verification and rollback. The quality of the checks, the
  independence of reviewers and the explorer properties carry more weight; a gap in them is now
  merged without a person seeing it, under `delegated`.
- Once the profiles are enabled, the default `delegated` means a new project merges contract
  changes without a person unless the person narrows it. The floor and the notification of
  critical waivers mitigate this, and the profiles are enabled only with rollback (D7), so the
  delivery of #370 is on the critical path of the milestone that ships them.
- The policy contract and the gate model grow: profiles, overrides, gate classes, security-sensitive
  paths and waived resolutions are new contract surface.

### What follows

Specifications to amend (each change goes through the critic and the maintainer, as AGENTS.md
requires):

- **SPEC-0002.** R12 (the stop after a rejection is a person action in every profile); R14 (a
  gate is resolved by a recorded approver or waived under the policy, never resolved by the
  engine); R17 (generalised from the merge of tier `small` to every waivable gate class, with the
  profile, the critical mark and the waived resolution of questions); R52 (refusal of an override
  that removes a gate of the floor, replacing `policy_waiver_not_allowed` for tiers other than
  `small`); R53 (default profile `delegated` in `meta.defaults_applied`); the table Approval
  states and the gate transition G7 (one row per waivable kind, or a general row); the table
  Direction of a configuration change (profile order, overrides, security-sensitive paths); the
  table Questions (resolution of a waived question). Acceptance criteria AC8, AC13 (the property
  holds for `supervised`; for every profile, no gate of the floor is waived and no person act is
  recorded without a person), AC17 and AC52. A new explorer property: no gate of the floor is
  waived in any reachable state, and D5 holds (a hold on one issue never stops a ready issue of
  another lane).
- **SPEC-0021.** The policy contract gains the autonomy, in the flat shape of the amendment of
  D1 (`autonomy_profile`, `waived_gates`, `kept_gates`), and the security-sensitive paths
  (SPEC-0021 R11 to R13). No migration is needed: `merge_waived_tiers` was never released, and
  the flat policy of #356 is extended in place (#372, decided by the maintainer on 2026-11-28).
- **SPEC-0001.** The actor rule gains the waived case of D6; the transitions held as data by #347
  carry the gate that guards each person transition.
- **Events.** The payload of `policy_set` carries the autonomy in the flat shape of the
  amendment of D1 and the security-sensitive paths; `gate_waived` carries any waivable gate class, the profile, the
  critical mark and, for a question, the resolution taken. Where these contracts are already
  released, the change is a new version (ADR 0030).
- **SPEC-0007.** The notification of critical waivers on the tracker.
- **Rollback.** A new specification for the rollback of the work of an agent (#370), planned in
  the milestone that enables the profiles.
- **Implementation.** The slice of the state machine from T14 onward (`specs/0002-state-machine/tasks.md`)
  is built with profiles from the start, so that no code assumes that only the merge of tier
  `small` can be waived.
