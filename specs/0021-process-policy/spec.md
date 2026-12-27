# SPEC-0021: Process policy

| | |
| --- | --- |
| Status | Draft |
| Milestone | M2 · Tracker and loop |
| Owner | @salvo8519 |
| Related | ADR 0026, ADR 0009, ADR 0008, ADR 0032; #356, #370, #372, #540; SPEC-0001, SPEC-0002, SPEC-0004 |
| Commit scope | core |

## Problem
A project run by agents stays traceable only if names, links, labels, release notes,
documentation and parallel work follow rules that are checked every time. Kept as scripts
around a project, these rules are copied, drift and stop being tested. Wayloop must carry them
as a capability: declared once, evaluated by the engine, remembered in the ledger.

## Scope
**In scope:** the policy registry, rule evaluation, waivers, generated files derived from the
registry, `wayloop check`, policy events in the ledger, migration of this repository from its
process scripts. The members of the policy contract that hold the autonomy of the loop (ADR
0032): the profile, the overrides and the security-sensitive paths. No migration is needed:
the member `merge_waived_tiers` of ADR 0029 was never released, and the shape of #356 is
extended in place (#372, M2, decided by the maintainer on 2026-11-28).

The word "waiver" has two meanings in the specifications, kept apart by their object: a waiver
of a rule (R2, R7) lifts a check of this policy on one pull request; a waived gate (R11) is a
gate class of SPEC-0002 that the autonomy profile does not keep as a person gate.

**Out of scope:** naming of artifacts and the chain of identifiers (SPEC-0001 R7 to R11, which
this specification reuses); user-defined rule code. The effective set of person gates, the
floor, the waived resolutions and the record of a waiver, which are rules of the state machine
(SPEC-0002 R17, R60 to R66, section Autonomy profiles); this specification holds only the
members of the contract that those rules read. Rollback (#370).

## User stories
- As a maintainer, I want one file that declares labels, scopes, areas, checks and rules, so
  that I review the policy of my project in one place.
- As an agent, I want every violation reported with the field and the fix, so that I correct it
  in one round.
- As a maintainer, I want to see how often each rule is waived, so that I change the rule or
  the habit.
- As a maintainer, I want to state in one word how much the loop may do alone, and to mark the
  paths that always need me, so that the policy I review states that intent.

## Requirements (EARS)
- **R1**: THE ENGINE SHALL read the policy from `wayloop.toml` under `[policy]`, validated by a
  published schema, with defaults equal to the policy of this repository, except its areas,
  which have no default in a project that has a policy (below; #540), and except the members of
  the autonomy (R11), whose defaults are those of `genesis` in SPEC-0002 R53, applied only by
  `wayloop init` (#372, M2, decided by the maintainer on 2026-11-28). The names that commits,
  branches, pull request titles, epics and tasks are checked against are three lists of that
  section: `types` (names, at most 32, recorded in `policy_set`, SPEC-0002 R53), `scopes`
  (names, at most 256, a set given in any order; read by `wayloop validate` and not recorded
  in `policy_set`, since no decision of the loop reads a scope; a change that makes a decision
  read scopes records them with that change) and `areas` (entries `{name, paths, tier}`, at
  most 256, whose names are the areas). `wayloop validate` reads the three from the effective
  configuration with the functions of `wayloop init`, under SPEC-0001 R21 and its section
  Project policy: the default policy applies whole only to a project without a policy; in a
  project with one, an absent list of types or scopes takes its default list, reported at
  `/policy/<member>` with the reason `engine_default`, and absent areas have no default, since
  the default areas are names without paths or tiers (#540, decided by the maintainer on
  2026-12-27).
- **R2**: THE ENGINE SHALL declare for each rule the paths it applies to, the evidence it
  requires and the waiver that lifts it, as a label or a commit trailer, with or without a
  required reason.
- **R3**: THE ENGINE SHALL evaluate rules as pure functions of a snapshot assembled by
  adapters: changed paths, commit messages, pull request title, body and labels, plan, tracker
  state and workflow definitions.
- **R4**: THE ENGINE SHALL provide rules for: release note fragments, documentation impact,
  translations current, the pull request closing one planned task, breaking changes declared,
  roadmap consistency, tracker links, sprint lanes and required checks.
- **R5**: THE ENGINE SHALL report every violation with the error report of ADR 0009.
- **R6**: THE ENGINE SHALL generate from the registry the labeler configuration, the area list
  of the issue forms, the required checks list, the labels table of the conventions page and
  the labels on the tracker, and refuse a derived file that differs from the registry.
- **R7**: THE ENGINE SHALL record every evaluation on a pull request and every waiver used as
  ledger events with rule, result, pull request, commit, author and reason; for a waiver given
  by a label, `waiver_used` names as its giver the actor that the tracker event of the label
  reports; a waiver given by a commit trailer names no giver, since the author of a commit is free
  text that anyone can write, and never counts as given by a recorded approver (#372, decided by the maintainer on 2026-11-29,
  review of #375, item 2); this record is a precondition of the widening of the enabled autonomy
  profiles (SPEC-0002 R65, R66, Q34; #372, decided by the maintainer on 2026-11-28).
- **R8**: WHEN a rule is waived more often than its threshold in a period, THE ENGINE SHALL
  produce a reconciliation proposal (SPEC-0007).
- **R9**: THE ENGINE SHALL allow a rule to be disabled in the registry only with a recorded
  reason.
- **R10**: THE ENGINE SHALL run the whole policy with `wayloop check`, offline or with the
  tracker, in the JSON envelope.
- **R11**: THE ENGINE SHALL hold the autonomy of the loop in the policy contract as members at
  its root: `autonomy_profile`, one of `supervised`, `critical` and `delegated`; the overrides
  `waived_gates`, which remove gate classes, and `kept_gates`, which add them, each a list of flat
  entries `{kind, tiers, categories}`; and `security_sensitive_paths`, a list of path patterns;
  the gate classes, the content of each profile and the order of the overrides are those of
  SPEC-0002 section Autonomy profiles, never restated here (#372, ADR 0032 D1, decided by the
  maintainer on 2026-11-28; the flat members and the two lists of overrides, SPEC-0002 Q24 and
  M4, decided by the maintainer on 2026-11-28). THE ENGINE SHALL also hold in the policy contract,
  at its root, `required_checks` and `verify_checks`, the names of checks, sorted, each once,
  `verify_checks` never empty, whose rules are SPEC-0002 R78 and R87 (#426, decided by the
  maintainer on 2026-12-21: the members are already in the contract `config/project` v1 and in
  `policy_set`, and this text names them, SPEC-0002 Q78).
- **R12**: WHEN the policy is changed through `wayloop.toml`, THE ENGINE SHALL treat a move to a
  narrower profile, an added entry of `kept_gates`, a removed entry of `waived_gates` and a newly
  marked security-sensitive path as tightening, recorded at once, and the opposite changes as
  loosening, applied only through a gate of kind `configuration` that a recorded approver
  resolves (SPEC-0002 R45, table Direction of a configuration change) (#372, ADR 0032 D3, decided
  by the maintainer on 2026-11-28).
- **R13**: THE ENGINE SHALL keep the merge gate of a pull request whose changed paths, deleted
  and renamed paths included, match a path of `security_sensitive_paths`, or that uses a waiver
  of a rule (R2) that no recorded approver gave, under every profile and every override
  (SPEC-0002 R66); the patterns follow the path patterns of this policy, prefixes in M1; the
  list holds `wayloop.toml` in every revision, and `wayloop init` writes the default paths of
  SPEC-0002 section Autonomy profiles when none is given (SPEC-0002 R52, R53); a waiver counts as
  given by a recorded approver only when it is a label whose application the tracker reports
  with a recorded approver as actor (R7); a waiver by a commit trailer never does (#372, ADR 0032
  D3, decided by the maintainer on 2026-11-28; B2 and B3, decided by the maintainer on
  2026-11-28; the trailer and the default paths, #372, decided by the maintainer on 2026-11-29).

## Acceptance criteria
- **AC1** (R4, R5): Given a change to engine sources without a fragment and without the waiver, when
  checked, then the release note rule fails with pointer and fix. Verification: TDD.
- **AC2** (R2, R7): Given the waiver label, when checked, then the rule passes and a waiver event is
  recorded. Verification: TDD.
- **AC3** (R6): Given a label added to the registry, when generation runs, then every derived file
  changes and a hand-edited derived file is refused. Verification: TDD.
- **AC4** (R4): Given the fixtures of the process scripts of this repository, when the engine checks
  them, then it reports the same problems. Verification: contract test.
- **AC5** (R8): Given three waivers of one rule in a month above a threshold of two, when
  reconciled, then one proposal reaches the maintainer. Verification: TDD.
- **AC6** (R11): Given a policy with `autonomy_profile` `critical`, `kept_gates` holding
  `{kind: question, categories: [decision]}` and `security_sensitive_paths` holding
  `.github/workflows/` and `wayloop.toml`, when it is validated, then it passes and its
  canonical form keeps each member at the root, the lists sorted; given `kept_gates` holding
  `{kind: merge}` without `tiers`, then it is refused with the reason `requires` at
  `/kept_gates/0`; given `kept_gates` holding `{kind: question, categories: [decision], tiers:
  [small]}`, then it is refused with the reason `conflict` at `/kept_gates/0`, since `tiers` is
  given only for `merge`; given the profile `autonomous`, then it is refused with the reason
  `enum` at `/autonomy_profile` and the three profiles in `expected` (one reason and one pointer
  per case, #372, decided by the maintainer on 2026-11-29, review of #375, item 10). Verification: TDD.
- **AC7** (R12): Given a recorded policy with the profile `critical` and the paths
  `.github/workflows/` and `wayloop.toml` marked, when `wayloop.toml` names the profile
  `supervised` and adds the path `deny.toml`, then both changes are recorded at once; when it names `delegated` or removes
  `.github/workflows/`, then a gate of kind `configuration` holds the change and the recorded
  policy is unchanged until a recorded approver approves it. Verification: TDD.
- **AC8** (R13): Given the profile `delegated` and the security-sensitive paths
  `.github/workflows/` and `wayloop.toml`, when a pull request of tier `small` changes, deletes or renames
  `.github/workflows/ci.yml`, then the merge gate is opened; given a change of `docs/index.md`
  only, then the merge is waived; given the same change with a waiver of a rule given by an
  agent account, or by a commit trailer, then the merge gate is opened. Verification: TDD.

## Conditions of the acceptance criteria

The acceptance criteria AC6 to AC8 run with the constant of SPEC-0002 R65 that enables the
three profiles; while it enables only `supervised`, a profile other than `supervised` is refused
with `policy_waiver_not_allowed` (SPEC-0002 AC52).

## Interfaces
- `wayloop check [--online] [--pr <n>]`; `wayloop policy generate`; schema of `[policy]`;
  reusable CI workflow.
- Policy contract: the members `autonomy_profile`, `waived_gates`, `kept_gates` and
  `security_sensitive_paths` (R11), and `required_checks` and `verify_checks` (names, sorted,
  each once; `verify_checks` never empty; R11, SPEC-0002 R78 and R87; #426, decided by the
  maintainer on 2026-12-21), recorded by `policy_set` (SPEC-0002 section Events). The
  profiles `critical` and `delegated`, and every entry of `waived_gates` other than `merge` of
  the tier `small`, are accepted only when the constant `ENABLED_AUTONOMY_PROFILES` of
  `wayloop-core` lists them, widened by the pull request that delivers rollback (#370,
  SPEC-0023; SPEC-0002 R65; ADR 0032 D7; #372, Q30 and B9, decided by the maintainer on
  2026-11-28).

## Open questions
- [ ] Is the registry a section of `wayloop.toml` or a separate `policy.toml` beside it?
- [ ] Which waivers require a reason by default?
