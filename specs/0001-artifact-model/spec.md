# SPEC-0001: Artifact model and schemas

| | |
| --- | --- |
| Status | Approved |
| Milestone | M0 · Foundations |
| Owner | @salvo8519 |
| Related | #3, #4, #5, #6, #95, #160, #347, #372, #540; ADR 0002, 0003, 0007, 0008, 0009, 0012, 0014, 0016, 0017, 0032; SPEC-0002, SPEC-0003, SPEC-0004, SPEC-0005, SPEC-0007, SPEC-0009, SPEC-0011, SPEC-0012, SPEC-0013, SPEC-0021 |
| Commit scope | schemas |

## Problem
Every level of the loop must have a validated structure so that the engine can check it, link it to the other levels and refuse what is malformed before an agent builds on it.

## Scope
**In scope:** Brief, council report, gate issue, milestone, epic, user story, living specification, change delta, task, hand-over record: fields, identifiers and their allocation, statuses, initial statuses and allowed transitions, required links, files and their format, and where each lives (repository or tracker). The Markdown form of a living specification. The inputs `pull_request` and `commit` and the naming rules of titles, branches, commits and pull requests (R7 to R11), reused by SPEC-0021. Schema versions and their migration.

**Out of scope:** The state machine (SPEC-0002): triggers, guards and actors of each transition, and the issue-cycle state, including `blocked`. The tracker mapping (SPEC-0005): how fields map to issue fields, labels and the structured block. The content rules of hand-overs (SPEC-0003 R12, R13). Delta merge and the layout of a change folder (SPEC-0009). Generation of artifacts from other artifacts (SPEC-0012, SPEC-0013). The content of gates (SPEC-0007). Commit trailers (`Signed-off-by`, `Refs`, `Docs-impact`), which are rules of the policy (SPEC-0021 R4).

## User stories
- As a maintainer, I want every artifact to have a fixed structure, so that I review content and not formatting.
- As an agent, I want a schema for each artifact, so that my output is accepted or rejected with a precise reason.

## Requirements (EARS)
- **R1**: THE ENGINE SHALL define one versioned JSON Schema for each artifact type, and for the inputs `pull_request`, `commit` and hand-over input.
- **R2**: THE ENGINE SHALL give every artifact a stable identifier that survives renames and moves (ADR 0008).
- **R3**: WHEN an artifact is validated, THE ENGINE SHALL check its schema and, if its status is not terminal, every link it declares to other artifacts; a broken link of an artifact in a terminal status is reported as a warning.
- **R4**: IF a link of an artifact in a non-terminal status points to a missing or superseded artifact, THEN THE ENGINE SHALL report the field, the target and the fix, which for a superseded target lists the identifiers of its `superseded_by`.
- **R5**: THE ENGINE SHALL support the statuses Draft, Approved, Surveyed, Implementing, Done and Superseded where the artifact type allows them, and keep them separate from the issue-cycle state of SPEC-0002.
- **R6**: THE ENGINE SHALL accept artifacts whose prose is written in the language of the project, with identifiers, keys, enum values, Markdown headings and status words in English.
- **R7**: THE ENGINE SHALL refuse an epic or task title with a type prefix, a bracket tag or a final full stop, and accept a title that starts with a command name.
- **R8**: THE ENGINE SHALL refuse two epic or task titles of one project, in any status except `superseded`, that are equal after normalisation.
- **R9**: THE ENGINE SHALL refuse a task in a non-terminal status that has no parent epic, a task in a non-terminal status that has no milestone, and a task in a non-terminal status that cites a specification or a requirement that does not exist.
- **R10**: WHEN a `pull_request` is validated, THE ENGINE SHALL require that its body links exactly one issue, which is a planned task or a gate issue, with a closing keyword or with `Refs`, a planned task with a closing keyword only, and that its branch names the same issue, unless the rule is waived by the label `no-issue` (SPEC-0021 R2). The pull request of a task of the cycle closes its issue; `Refs` links only a gate issue, which a later pull request refers to without completing it (#515, Q3, decided by the maintainer on 2026-12-24). The rule binds the pull requests that `wayloop validate` reads and that the engine makes for the projects it runs, where one task has one pull request; it is not the rule of the process of this repository, whose `scripts/conventions.py` accepts `Refs` for the pull requests of a part of a task, since one task of the repository may take several pull requests (#515, decided by the orchestrator on 2026-12-25).
- **R11**: THE ENGINE SHALL validate and produce branch names and commit headers with the grammar of the section Naming grammar, with the types and scopes of the project policy.
- **R12**: WHEN an artifact stored as Markdown or as a tracker item is validated, THE ENGINE SHALL normalise it into the document model of its type before applying the schema, and report every error with a JSON pointer into the document model and the source location in the field `source`.
- **R13**: IF a status change is not listed among the allowed transitions of the artifact type, THEN THE ENGINE SHALL refuse it with the reason `state` and the allowed target statuses in `expected`.
- **R14**: THE ENGINE SHALL refuse an identifier that is not in the canonical form of its artifact type, and refuse both artifacts that carry the same identifier, each error pointing to the other.
- **R15**: IF a task or a user story in a non-terminal status declares a milestone or an epic that differs from the one reached through its parent, THEN THE ENGINE SHALL refuse it and name both values.
- **R16**: THE ENGINE SHALL validate a document against the schema of its `schema_version` for every known version and migrate it to the current version before checking links; IF the version is unknown, THEN THE ENGINE SHALL refuse it with the reason `enum` and the known versions in `expected`.
- **R17**: WHEN a person approves a brief or a council report on its gate issue, THE ENGINE SHALL record the approval as a ledger event, treat that event as the authority on the status, and write the status to the file through a pull request; IF the status of the file disagrees with the ledger, THEN THE ENGINE SHALL report it with the reason `conflict` and keep the ledger value.
- **R18**: THE ENGINE SHALL refuse a duplicate part identifier within an artifact, a dissent that names a decision that does not exist, a recommendation or an answer that is not among the options of its question, and a dependency of a task on itself, on a superseded task or that closes a cycle.
- **R19**: IF an artifact is created in a status that is not an initial status of its type, THEN THE ENGINE SHALL refuse it with the reason `state` and the initial statuses in `expected`.
- **R20**: THE ENGINE SHALL refuse a change delta with two operations on one requirement, and assign the identifier of every added requirement when the delta is merged, after the highest identifier ever used in the specification, removed ones included.
- **R21**: THE ENGINE SHALL validate types, scopes and areas against one policy, taken in each run from one source (section Project policy, Source of the policy): the member `policy` of the input, or else the project policy, the keys `policy.types`, `policy.scopes` and `policy.areas` of the effective configuration (SPEC-0004 R36), read with the functions `wayloop init` uses for the same lists, and never the ledger. IF the input gives `policy` while the project has a policy, THEN THE ENGINE SHALL refuse the command with `command_input` and the reason `conflict` at `/policy`. IF a list of the policy read, of the project or of the input, holds an entry twice, or its `types` hold no type, THEN THE ENGINE SHALL refuse the command with `policy_entry_duplicate` or `policy_types_empty`, in the order of SPEC-0002 R52 (#540, decided by the maintainer on 2026-12-28), each error of the project policy at the place of its list in the layers (SPEC-0004 R36) and each error of the policy of the input at its member (#540, decided by the maintainer on 2026-12-28). WHERE the project has a policy that does not give `types` or `scopes`, THE ENGINE SHALL apply the default list of that member and list it in `meta.defaults_applied` at `/policy/<member>` with the reason `engine_default`; WHERE the project has a policy that gives no area, THE ENGINE SHALL accept no area and apply no default. WHERE the project has no policy and the input gives none, THE ENGINE SHALL validate types, scopes and areas against the default policy of SPEC-0021 R1 and list it in `meta.defaults_applied` (#540, decided by the maintainer on 2026-12-27).
- **R22**: WHEN an agent submits a hand-over, THE ENGINE SHALL validate the agent input against the hand-over input schema before it fills the engine fields, and refuse an engine field in the input with the reason `unknown_field`.
- **R23**: THE ENGINE SHALL allocate the next identifier of a type as the highest sequence of that type found on the default branch and in the tracker plus one, and check again before merge that the identifier is still unique.
- **R24**: WHEN an epic moves to another milestone, THE ENGINE SHALL change the milestone of every story and task of the epic in a non-terminal status in the same plan change.
- **R25**: WHEN the tracker item of a plan item is created, THE ENGINE SHALL treat the tracker form as the source and remove the plan file in the same change.
- **R26**: WHEN the documents of a validation were discovered in a project and no folder of the locations of Where artifacts live exists there, THE ENGINE SHALL report the warning `artifact_location_missing` and SHALL NOT refuse the set for it (#320, decided by the maintainer on 2026-11-23).
- **R27**: WHERE the input of a validation gives the milestones of the roadmap file in `milestones`, THE ENGINE SHALL resolve a link to a milestone that no artifact of the set carries when one of them has its identifier, and SHALL find a milestone artifact of the set first (#229, decided by the maintainer on 2026-11-29).
- **R28**: IF the input of a validation reports in `roadmap_unreadable` that the roadmap file exists but was not read, THEN THE ENGINE SHALL report the warning `roadmap_unreadable` at `/roadmap_unreadable`, with the reason `syntax` for the fault `syntax`, `length` for the fault `length` (#416, decided by the maintainer on 2026-11-30) and `state` for the others, `source` the roadmap file with the line of the fault when one is given, no `fix`, and the message of the input quoted within 80 characters; SHALL NOT refuse the set for it; and SHALL still resolve links against the milestones given beside it in `milestones` (R27) (#229, decided by the maintainer on 2026-11-29). IF `roadmap_unreadable` gives a `line` with a fault other than `syntax`, THEN THE ENGINE SHALL refuse the input as `command_input` with the reason `conflict` at `/roadmap_unreadable/line`, without `fix` (#229, decided by the maintainer on 2026-11-29).

## Acceptance criteria
- **AC1** (R1, R3, R5, R6, R9, R12, R14): Given one valid and one invalid example per artifact type and per input, when validated, then only the invalid ones fail, each with its field. Verification: TDD, with the files of `examples/` as fixtures.
- **AC2** (R3, R4): Given a story linked to a missing specification, when validated, then the error names the story, the field and the missing identifier. Verification: TDD.
- **AC3** (R1, R16): Given a released schema snapshot under `schemas/artifacts/`, when its content is changed in place, then CI fails; given a schema change, then it ships as a new `v<N+1>.json` beside the unchanged `v<N>.json`. Verification: contract test.
- **AC4** (R7, R8): Given titles with a prefix, a bracket tag, a full stop, or equal to another epic or task title after normalisation, when validated, then each is reported with its pointer and fix. Verification: TDD.
- **AC5** (R9): Given a task citing a missing requirement, when validated, then the error names the task, the field and the requirement. Verification: TDD.
- **AC6** (R2, R14): Given a living specification moved to another folder and renamed, when the artifacts that link to it are validated, then every link still resolves; given two artifacts with the same identifier, then both are refused with the reason `duplicate`, each with the source of the other. Verification: TDD.
- **AC7** (R4): Given a story linked to a superseded specification, when validated, then the error names the field, the superseded identifier and, as the fix, the identifier in its `superseded_by` when there is exactly one (with several, see Errors; decided by the maintainer on 2026-11-25). Verification: TDD, with `story.superseded-link.invalid.yaml`.
- **AC8** (R5, R13): Given a task in status `draft`, when it is moved to `done`, then it is refused with the reason `state` and `expected` lists `approved` and `superseded`; given a brief with status `implementing`, then it is refused with the reason `enum`. Verification: TDD.
- **AC9** (R6): Given a story whose prose is in Italian and whose keys are in English, when validated, then it passes; given the key `titolo` instead of `title`, then it is refused with the reason `unknown_field` and the fix `title`. Verification: TDD.
- **AC10** (R7): Given the task title `wayloop init creates a project structure that validates`, when validated, then it passes. Verification: TDD.
- **AC11** (R10): Given a pull request that links two planned tasks, or whose branch names an issue other than the one it links, when validated, then it is refused with the pointer to the body or to the branch. Verification: TDD.
- **AC12** (R11): Given any issue number, type and title, including titles with accented letters and titles without ASCII letters or digits, when a branch name is produced, then it matches `<type>/<issue>-<slug>`, the slug is ASCII with at most five words, an empty slug is replaced by `work`, and the produced name passes validation. Verification: property test.
- **AC13** (R12): Given a living specification in Markdown with a requirement missing its identifier, when validated, then the error carries the pointer `/requirements/1/id` and `source` with the file and line of the requirement. Verification: TDD.
- **AC14** (R15): Given a task in status `approved` whose milestone is M2 under an epic of M1, when validated, then it is refused and the error names M2 and M1; given the same task in status `done`, then it passes. Verification: TDD.
- **AC15** (R11): Given the branch `sprint/S01/42-ledger-hash-chain`, when validated, then it passes; given `sprint/1/42-ledger-hash-chain`, then it is refused with the reason `syntax`. Verification: TDD.
- **AC16** (R11): Given the branches `dependabot/cargo/serde-1.0.200`, `release/v0.2.0` and `revert-57-feat/12-ledger-hash-chain`, when validated, then all three pass without further checks. Verification: TDD.
- **AC17** (R11): Given the branch `feat/42-one-two-three-four-five-six`, when validated, then it is refused with the reason `length`; given `feat/42-Ledger`, then it is refused with the reason `syntax`. Verification: TDD.
- **AC18** (R11): Given the header `feat(core)!: drop the v1 envelope` with a `BREAKING CHANGE:` paragraph in the body, when validated, then it passes; without that paragraph, then it is refused with the reason `requires`. Verification: TDD.
- **AC19** (R11): Given the header `revert: drop the hash chain`, when validated, then it passes; given `feat: chain events by hash`, then it is refused with the reason `missing` at the scope. Verification: TDD.
- **AC20** (R11): Given a header of 73 characters, when validated, then it is refused with the reason `length`; given one of 72 characters, then it passes. Verification: TDD.
- **AC21** (R11): Given the header `feature(core): add x` or `feat(kernel): add x`, when validated, then it is refused with the reason `enum` and `expected` lists the types or the scopes of the policy. Verification: TDD, with `examples/policy.yaml`.
- **AC22** (R11): Given the header `feat(core): Add the ledger` or `feat(core): add the ledger.`, when validated, then it is refused with the reason `syntax` at the subject; given `feat(ledger): chain events by hash [SPEC-0003 R2]`, then it passes. Verification: TDD.
- **AC23** (R10): Given a pull request that adds a brief and closes its gate issue, when validated, then it passes; given a pull request with `Refs #12` and the branch `feat/12-record-entry`, where the set does not hold issue 12 or gives it as a gate issue, then it passes; given the same pull request where a task of the set carries issue 12, then it is refused with `pull_request_link`, `missing` at `/body` (#515, Q3, decided by the maintainer on 2026-12-24); given a pull request without a linked issue and with the label `no-issue`, then the rule is waived and a waiver event is recorded. Verification: TDD.
- **AC24** (R3, R4): Given a task in status `done` that cites a superseded specification, when validated, then it passes with a warning that names the field and the superseded identifier. Verification: TDD.
- **AC25** (R16): Given a document with `schema_version: 99`, when validated, then it is refused with the pointer `/schema_version`, the reason `enum` and the known versions in `expected`; given a document of an earlier known version, then it is migrated and validated. Verification: TDD.
- **AC26** (R17): Given an approval on the gate issue of a draft brief, when it is processed, then a ledger event is recorded and a pull request sets `status: approved` in the file; given a brief file set to `approved` by hand without an approval event, then it is reported with the reason `conflict` and the ledger status is kept. Verification: TDD.
- **AC27** (R18): Given a council report with two decisions `D1`, a dissent naming `D4`, and an answer outside the options, and a task that depends on itself, when validated, then each is refused with its pointer and the reasons `duplicate`, `missing`, `enum` and `conflict`. Verification: TDD.
- **AC28** (R19): Given a new task created in status `implementing`, when validated, then it is refused with the reason `state` and `expected` lists `draft`; given a new specification created in status `surveyed`, then it passes. Verification: TDD.
- **AC29** (R20): Given a delta with a `modified` and a `removed` operation on R2, when validated, then it is refused with the reason `conflict`; given a specification with R1 to R3 and R4 removed, when a delta that adds one requirement is merged, then the new requirement is R5. Verification: TDD.
- **AC30** (R21): Given a project without a policy, when a commit header with the scope `ledger` is validated, then it passes and `meta.defaults_applied` lists the default policy. Verification: TDD.
- **AC31** (R22): Given a hand-over input that sets `tokens`, when submitted, then it is refused with the reason `unknown_field`; given a valid input, then the record carries the engine fields and validates against the record schema. Verification: TDD.
- **AC32** (R23): Given `TASK-0007` on the default branch and `TASK-0009` in the tracker, when a task is allocated, then it gets `TASK-0010`; given the highest task `TASK-9999`, then the next is `TASK-10000`. Verification: TDD.
- **AC33** (R24): Given an epic of M1 with one done task and two approved tasks, when the epic moves to M2, then one plan change sets M2 on the two approved tasks and leaves the done task in M1. Verification: TDD.
- **AC34** (R25): Given a task proposal file under `plan/items/`, when its issue is created, then the change that records the issue removes the file and later validation reads the tracker form. Verification: TDD.
- **AC35** (R1): Given an acceptance criterion with the verification `judge` and no `rubric`, when validated, then it is refused with the reason `requires`. Verification: TDD.
- **AC36** (R6, R12): Given a living specification in Markdown with the extra section `## Notes`, the verification text `property test for production, TDD for validation`, and the heading `## Requisiti` instead of `## Requirements (EARS)`, when normalised, then `## Notes` and `## Requisiti` are kept as prose, `verification` is `[property, tdd]`, and `/requirements` is reported with the reason `missing`. Verification: TDD.
- **AC37** (R26): Given a discovery that found no folder of a location (`locations: []`), when validated, then the result succeeds with the warning `artifact_location_missing`, reason `missing`, at `/locations`, and the check `artifact_locations` is listed as run; given documents named or sent directly, without `locations`, then the check is listed as not done with the reason `input_absent`. Verification: TDD.
- **AC38** (R13): Given a brief in `draft` and the transition to `approved` asked by the engine with no waiver, when it is checked against the transitions held as data, then it is refused with `transition_refused`, the reason `state` and no target in `expected`; given the same transition asked by the engine with the reference of a `gate_waived` of kind `brief`, then it is allowed and recorded with the engine as actor and that reference; given the move of the brief to `superseded` asked by the engine with a reference of a `gate_waived`, then it is refused, since no gate guards it; given the transition of the brief to `approved` asked by the engine with the reference of a `gate_waived` of kind `council_report`, or of kind `brief` whose subject is another brief, then it is refused with `transition_refused` and the reason `state`; given the gate issue of a waived brief moved to `done` with `waiver` and no `approved_by`, then it is valid, and given it with both, or with neither, then it is refused with the reason `requires` (#372, ADR 0032 D6, decided by the maintainer on 2026-11-28; the negative cases, #372 point 8, and the member `waiver`, Q7, decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC39** (R3, R27): Given a living specification in milestone M2 that no artifact of the set carries, when validated with `milestones: ["M3", "M2"]`, then it passes; given `milestones` without M2, then it is refused with `link_missing` at its milestone; given a milestone M1 of the set in status `superseded` and M1 among `milestones`, then a link to M1 is still `link_superseded`. Verification: TDD and contract test.
- **AC40** (R28): Given `roadmap_unreadable` with the fault `syntax` at line 2, when validated, then the result succeeds with the one warning `roadmap_unreadable`, reason `syntax`, at `/roadmap_unreadable`, whose `source` is `roadmap/roadmap.yaml` at line 2, without `fix`, and a link to a milestone only the file would hold is `link_missing`; given the fault `link`, `not_a_file` or `read`, then the reason is `state` and `source` has no line; given the fault `read` with a message, then the warning carries the message, and a message longer than 80 characters is cut to 80, then `...`; given a living specification in M7, `milestones: ["M7"]` and `roadmap_unreadable` with the fault `link`, then the result succeeds with the one warning and no error; given the fault `link`, `not_a_file` or `read` with a `line`, then the input is refused as `command_input`, reason `conflict`, at `/roadmap_unreadable/line`, without `fix`. Verification: TDD and contract test.
- **AC41** (R21): Given a project file whose `[policy]` holds `types = ["fix", "feat"]`, `scopes = ["api"]` and one area `{name: "api", paths: ["src/"], tier: "small"}`, and an input without `policy`, when a task with the area `api` and the `branch_type` `fix` and a commit with the header `fix(api): close the file` are validated, then the result succeeds and `meta.defaults_applied` holds no entry at `/policy` nor under it; when the commit header is `fix(core): close the file`, then it is refused with the reason `enum` and `expected` is `["api"]`; when the task has the `branch_type` `docs`, then it is refused with `branch_type_outside_policy` and `expected` is `["feat", "fix"]`, sorted by code point. Verification: contract test (#540, decided by the maintainer on 2026-12-27).
- **AC42** (R21): Given a project file whose `[policy]` holds only `verify_checks = ["unit"]`, and an input without `policy`, when a commit with the header `fix(ledger): chain events by hash` is validated, then it passes and `meta.defaults_applied` lists `/policy/scopes` and then `/policy/types`, each with the reason `engine_default` and the list of the default policy sorted by code point, and no entry at `/policy`; when a task with the area `core` is validated, then it is refused with `area_outside_policy`, the reason `enum` at `/area`, `expected` the empty list and a message that says that the project declares no area, and no entry of `meta.defaults_applied` names the areas. Verification: contract test (#540, decided by the maintainer on 2026-12-27).
- **AC43** (R21): Given a project file whose `[policy]` holds `types = ["feat"]` and an input whose `policy` holds any value other than null, equal to the project policy or not, when validated, then the command is refused with the one error `command_input`, reason `conflict`, at `/policy`, without `fix`, exit code 1, and no document is checked; given the same project file and an input whose `policy` is null, then there is no conflict and the project policy applies, since a member set to null is not given (SPEC-0004 R3; #540, counter-review of 2026-12-27, item S2); given the first input and layers that give no key of the section `policy`, then the input policy applies as before. Verification: contract test (#540, decided by the maintainer on 2026-12-27).
- **AC44** (R21): Given, each in its own project file and with an input without `policy`: (1) a section `[policy]` that holds only `types = ["feat"]`, without `verify_checks`, which `wayloop init` refuses with `verify_checks_empty`, when a commit with the header `feat(core): add x` is validated, then `validate` is not refused for the section and the commit passes, with the default scopes listed at `/policy/scopes`; (2) an area `{name: "api", paths: ["src/", "src/"], tier: "small"}`, then the command is refused with `policy_entry_duplicate`, reason `duplicate`, at `/project/document/policy/areas/0/paths/1` with `/project/document/policy/areas/0/paths/0` in `pointers` and the project file in `source`, and no document is checked; (3) two areas of the tier `small`, `api` with the paths `["src/"]` and `web` with the paths `["src/web/"]`, whose paths overlap, then `validate` is not refused for them and both names are areas; (4) `scopes = ["api", "api"]`, then refused with `policy_entry_duplicate` at `/project/document/policy/scopes/1` with `/project/document/policy/scopes/0` in `pointers`; (5) `types = []`, then refused with `policy_types_empty`, reason `missing`, at `/project/document/policy/types`; (6) two areas of the tier `small`, `api` with the paths `["a/", "a/"]` and `api` with the paths `["b/"]`, `scopes = ["x", "x"]` and `types = ["feat", "feat"]`, then one report of four errors `policy_entry_duplicate` in this order: `/project/document/policy/areas/0/paths/1`, `/project/document/policy/areas/1`, `/project/document/policy/scopes/1`, `/project/document/policy/types/1` (#540, decided by the maintainer on 2026-12-28); (7) a section `[policy]` without any key, then the project has no policy and the default policy applies whole, as in AC30. Verification: contract test (#540, decided by the maintainer on 2026-12-27; rewritten after the counter-review, item S1, the order by the maintainer on 2026-12-28, B1).
- **AC45** (R21): Given layers without a project file, a user file refused and no variable or flag of the section `policy`, and an input without `policy`, when a commit header is validated, then the default policy is listed once at `/policy` with the reason `default_policy`, as in AC30; given a project file without the section `policy` and the flag `policy.types` set to `["feat"]`, then the project has a policy, the types are `["feat"]` and the default scopes are listed at `/policy/scopes`; given no project file and the variable `WAYLOOP_POLICY_SCOPES` set to `["api"]`, then the project has a policy, the scopes are `["api"]`, the default types are listed at `/policy/types` and a task is refused for a project without areas (#540, counter-review of 2026-12-27, item N4). Verification: contract test (#540, decided by the maintainer on 2026-12-27).
- **AC46** (R21): Given layers that give no key of the section `policy` and an input whose `policy` holds `types: ["feat", "fix", "feat"]`, when validated, then the command is refused with `policy_entry_duplicate`, reason `duplicate`, at `/policy/types/2` of the input with `/policy/types/0` in `pointers`, and no document is checked; given `types: []`, then with `policy_types_empty`, reason `missing`, at `/policy/types`; given a repeated scope and a repeated area, then one error each, in the order areas, scopes, types; given `scopes: []` or `areas: []`, then the input is accepted and the policy has no scope or no area; given an input policy without a repeated entry, then its lists keep the order given, in `expected` too. Verification: contract test (#540, decided by the maintainer on 2026-12-28).
- **AC47** (R21): Given a living specification whose `commit_scope` is `kernel` and an input policy whose scopes are `core`, `cli` and `docs`, when validated, then it is refused with `commit_scope_outside_policy`, the reason `enum` at `/commit_scope`, `expected` `["core", "cli", "docs"]` and no `fix`; given the same specification in the Markdown form, then the same error with the line of the header row `Commit scope` in `source`; given no policy and the `commit_scope` `ledger`, then it passes and the default policy is listed at `/policy`, although the set holds no epic, task, commit or pull request; given a project policy with `scopes = ["api"]` and the `commit_scope` `core`, then it is refused with `expected` `["api"]`; given a specification in the status `superseded` with a scope outside the policy, then it is refused in the same way. Verification: contract test (#540, decided by the maintainer on 2026-12-28).

## Artifact model

### Common rules

Every artifact, whatever its storage, is validated as one document of the model below (R12).
Markdown files and tracker items are first normalised into this document; the examples in
`examples/` show the normalised form. Keys are English and in `snake_case`; dates follow ISO
8601 (ADR 0009 C4). Prose fields are in the language of the project (R6).

Enum values in the document model and in JSON are `snake_case`, for example `counter_review`
and `end_to_end`. Kebab-case forms such as the label `in-progress` or a command-line value
are spellings of the adapters, which map them to the enum value; the core never reads them.

Absent and null mean not given (ADR 0009 C2): an optional field is left out until it has a
value, never set to an empty string. A list that may be empty is written `[]`.

Fields common to every type (`Set by` says who writes the field: `author` is the person or
agent that writes the artifact, `engine` is the engine only):

| Name | Type | Required | Set by | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | enum: `brief`, `council_report`, `gate`, `milestone`, `epic`, `story`, `specification`, `change`, `task`, `handover` | yes | author | Artifact type; selects the schema |
| `schema_version` | integer, at least 1 | yes | author | Version of the schema of the type the document was written against (R16) |
| `id` | string, canonical form of the type | yes | engine (R23) | Stable identifier (R2, R14) |
| `title` | string, 1 to 120 characters | yes, except `handover` | author | Outcome or name, in sentence case without a final full stop |
| `status` | enum, values allowed by the type | yes, except `handover` | author, then engine for approvals (R17) | Current status (R5) |
| `language` | BCP 47 tag | no | author | Language of the prose; when absent, the language of the project, listed in `meta.defaults_applied` (ADR 0009 C2) |
| `superseded_by` | list of at least one identifier of the same type | when `status` is `superseded` | author | Replacements, used as the fix of R4; an artifact may be replaced by several, for example a task expanded into subtasks |

Statuses in Markdown headers keep their capitalised English form (`Draft`); the document model
uses the lower-case value (`draft`). The status of an artifact is not the issue-cycle state of
SPEC-0002: a task in status `implementing` may be blocked, claimed or under review in its
issue cycle, and `blocked` is never an artifact status.

### Project policy

Types and scopes of commits, and the areas of epics and tasks, come from the project policy
(SPEC-0021 R1). When the project has no policy, the default policy of SPEC-0021 R1 applies,
which equals the policy of this repository, and it is listed in `meta.defaults_applied` (R21).
`examples/policy.yaml` holds the subset of the policy the model reads.

The default policy is listed once, `{pointer: "/policy", reason: "default_policy"}`, with the
policy as its value, and only when a check reads the policy: when the set holds at least one
epic or task, or an input whose check reads types or scopes (decided by the maintainer on
2026-11-25), or a living specification that passed its schema, whose `commit_scope` the check
`commit_scopes` reads (#540, decided by the maintainer on 2026-12-28).

Source of the policy. In each run `validate` reads one policy, from one source, in this order
(#540, decided by the maintainer on 2026-12-27):

1. The member `policy` of the input, when the project has no policy. It is the only source of
   a caller that passes no layer of the configuration, such as an SDK (SPEC-0004 R36).
2. The project policy: the keys `policy.types`, `policy.scopes` and `policy.areas` of the
   effective configuration, which the engine resolves from its layers before the command runs
   (SPEC-0004 R36, R40 class 2). `validate` reads the configuration, never the ledger.
3. The default policy, whole, when neither exists.

The project has a policy when a layer of the configuration, the project file, the environment
or a flag, gives at least one key of the section `policy`, whichever key it is: a project that
`wayloop init` accepts always has one, since `policy.verify_checks` has no default (SPEC-0002
R53). A key that only the defaults of the configuration fill, such as `policy.types` listed by
`config show` with the source `default`, does not make a policy; a project file
without any key of the section `policy` keeps the whole default policy (Q9; #540, decided by
the maintainer on 2026-12-27).

Both sources given. When the project has a policy and the input gives `policy`, the command is
refused with `command_input`, the reason `conflict`, at `/policy` of the input, without `fix`,
whether or not the two policies are equal, and no check of the documents runs; the error is one
of the rules of the input (SPEC-0004 R40, class 6) and is reported with the other errors of that
class (#540, decided by the maintainer on 2026-12-27); the code and the reason are those of the same condition in R28, a member of the
input that conflicts with what the command already holds, and no new code is added (Q10;
#540, decided by the maintainer on 2026-12-27). A caller that wants to check a project against another policy changes a layer
of the configuration, a flag `--set policy.<key>=<value>` or a variable `WAYLOOP_POLICY_<KEY>`
(SPEC-0004 R35, R36), where `config show` names the source of every value.

The lists of the project policy. `validate` reads them with the functions that `wayloop init`
uses to make the same lists sets (SPEC-0002 R52, R53), so that one file gives one answer from
both commands (#540, decided by the maintainer on 2026-12-27):

| List | Read from | Absent in every layer | Given empty | An entry given twice |
| --- | --- | --- | --- | --- |
| Types | `policy.types`, names | The types of the default policy, reported as a default | Refused with `policy_types_empty`, reason `missing`, at the place of `policy.types` in the layers, such as `/project/document/policy/types` | Refused with `policy_entry_duplicate` |
| Scopes | `policy.scopes`, names (SPEC-0021 R1) | The scopes of the default policy, reported as a default | The project has no scope: a header that names a scope is refused with the reason `enum` and an empty `expected`; only a `revert` header without a scope passes (Naming grammar); each living specification is refused by `commit_scopes` with an empty `expected` and a message that says that the project declares no scope and names the key `policy.scopes`, as for the areas (#540, decided by the implementer on 2026-12-28, reading confirmed by the orchestrator). `commit_header` keeps its generic message for an empty list of scopes, a deliberate choice: its message names the grammar of a header, and its empty `expected` already shows that the policy holds no scope | Refused with `policy_entry_duplicate` |
| Areas | the member `name` of each entry `{name, paths, tier}` of `policy.areas`; `paths` and `tier` are not read | The project has no area; no default applies and none is reported | The same as absent | Refused with `policy_entry_duplicate`, the key being the name |

- Each list is a set: it is read sorted by code point, whatever the order given, and that is
  the order of the policy in `expected` for a project policy; the lists of an input policy keep
  the order given.
- A default applied to a list is listed in `meta.defaults_applied` as
  `{pointer: "/policy/<member>", value: <the list, sorted by code point>, reason:
  "engine_default"}`, the form `wayloop init` gives to the same default (SPEC-0002 R53), under
  the condition of the whole default above, that a check reads the policy, in the place of the
  entry `/policy` and in byte order of the members, `scopes` before `types`. The pointer names
  the key of the configuration; it cannot be mistaken for a member of the input, since the input
  has no `policy` whenever the project policy is read (#540, decided by the maintainer on 2026-12-27).
- A project without areas accepts no area: each epic and task is refused by the check `areas`
  with `area_outside_policy`, the reason `enum` at `/area`, `expected` the empty list, no `fix`,
  and a message that says that the project declares no area and names the key `policy.areas`.
  The message of an empty list names where the list is given, by the source of the policy: the
  key `policy.<member>` of the configuration for the project policy, the member
  `/policy/<member>` of the input for a policy of the input, never the other; the lists of the
  default policy are never empty (#540, review of #551, item B1).
  The default areas are names of the Wayloop repository without paths or tiers, which
  `wayloop init` cannot record; the engine records no area for such a project, and an issue
  whose area is not an area of the recorded policy is never ready (`not_in_lane`, SPEC-0002,
  Ready work and lanes) (#540, decided by the maintainer on 2026-12-27).
- `validate` applies only the rules of the lists it reads (#540, decided by the maintainer on 2026-12-27): a
  repeated entry (`policy_entry_duplicate`, reason `duplicate`, at the pointer of each later
  entry with the first in `pointers`) and no type (`policy_types_empty`), with the reasons of
  `wayloop init`; each error points where its list is given, as the errors of the
  configuration (`config_schema`) on the same list do (SPEC-0004 R36): into the project file,
  `/project/document/policy/<member>/...` with the file and the line in `source`, or at the
  text of the variable or the flag that gives the list, `/environment/<name>` or
  `/flags/<i>/value`, without `pointers` and `found`, since a text is never quoted (#540,
  decided by the maintainer on 2026-12-28). One root
  for each place of a list, so that an error of the project policy is never mistaken for an
  error of the member `policy` of the input, which keeps its pointers `/policy/...` (#540,
  decided by the maintainer on 2026-12-28). The errors come in the order of SPEC-0002 R52, in
  which `scopes` stands just before `types`: the `paths` of each area, `areas`, `scopes`,
  `types`, each in the order given, then `policy_types_empty` (#540, decided by the maintainer on 2026-12-28).
  The list `areas` is read with its nested list: the `paths` of an area are a set (SPEC-0002
  R52; #537), so a path given twice in one area is refused by `validate` as by `wayloop init`,
  and the one function of R52 is used as it is for these lists (#540, counter-review of
  2026-12-27, item S1).
- A project policy refused by these rules refuses the command, exit code 1, and no check of
  the documents runs. The errors are reported at class 10 of SPEC-0004 R40, the guards of the
  command, where `wayloop init` reports the same codes: after the configuration (class 2) and
  the input (classes 5 and 6) passed (#540, counter-review of 2026-12-27, item D2).
- The other rules of `wayloop init` are not applied by `validate`: those of the lists it does
  not read (`skips`, `waived_gates`, `kept_gates`, `security_sensitive_paths`,
  `required_checks`, `verify_checks` with `verify_checks_empty`), the autonomy profile, and
  the overlap of the paths of two areas, `area_paths_overlap`, which is not a rule of R52 but
  of the lanes of the recorded policy (SPEC-0002, Ready work and lanes). A person can so check
  the documents of a project that is not yet ready for `wayloop init` (#540, decided by the maintainer on 2026-12-27).
- A pointer `/policy/<member>` of a default applied names the key of the effective
  configuration, whichever layer gave the section, as in `wayloop init`; it is not a pointer
  into the input, which has no member `policy` in that case. The description of the pointer of
  a default applied, "from the root of the input otherwise", states this exception beside the
  one of `current_command_version`, for `validate` and for `wayloop init` (#540,
  counter-review of 2026-12-27, item B3). The errors of the project policy point into the
  layers instead, as above; the description of the pointer of an error states that an error
  of the configuration points into the layers, and that `wayloop init` writes its errors of the
  policy from `/policy`, the key of the configuration (#540, decided by the maintainer on
  2026-12-28; contract audit of #551, B1).
- The whole default policy, of a project without a policy, keeps its lists in the order in
  which the default policy declares them, as before; only a list read from the configuration
  or filled on its own is sorted.

The input policy follows the same rules of a set (#540, decided by the maintainer on 2026-12-28): an
entry given twice in `types`, `scopes` or `areas` is refused with `policy_entry_duplicate`, and
`types` without a type with `policy_types_empty`, the codes, reasons and order above (`areas`,
`scopes`, `types`), at pointers that are those of the input, `/policy/<member>/<i>`. They are
rules of the input (SPEC-0004 R40, class 6), reported with the errors of the schema of the
policy, and no check of the documents runs. An input policy keeps the order given: it is not
sorted, so `expected` lists its names in that order (#529). `scopes` or `areas` given empty are
accepted, as for a project. No contract case on `main` changes for these rules: no input policy
of a case holds a repeated entry or an empty list of types (checked on 2026-12-28).

The guide that `wayloop init` writes when a project has no `wayloop.toml` names the three lists
in its section `[policy]`, as commented lines with an example each (`types`, `scopes`, and
`areas` with `name`, `paths` and `tier`), not marked as values to fill, so that `data.to_fill`
of `wayloop init` and its contract cases do not change, since a section that gives only `verify_checks`
makes a policy without areas, against which every epic and task is refused (#540,
counter-review of 2026-12-27, item S6).
- The bounds of the lists (32 types, 256 scopes, 256 areas, the form of a name) are those of
  the schema of the configuration (SPEC-0004, section Configuration), checked when the
  configuration is resolved, for every command, with `config_schema`.

`meta.input_hash` covers the input only. Two runs with one input hash give different results
when the configuration differs; `wayloop config show` gives the configuration of a run (#540, decided by the maintainer on 2026-12-27).

Known limit. `validate` reads the configuration of the checkout, while the loop decides with
the policy recorded by the latest `policy_set` (SPEC-0002 R7). A change of `wayloop.toml` that
loosens the policy, such as a new type, is recorded only after its gate at the next run start
(SPEC-0002 R45): until then `validate` accepts a task of that type and the claim holds its
issue with `branch_type_outside_policy`, a hold that the `policy_set` removes. The ledger is
not read because it is never committed (SPEC-0003), so that one commit gives one result on
every machine and in CI, and because `validate` must run before `wayloop init` and beside a
ledger that does not load (#540, decided by the maintainer on 2026-12-27).

The schema of the policy bounds its lists and the form of its names: at most 32 types, 256
scopes and 256 areas, and each name is one lower-case word of ASCII letters, digits and hyphens
that starts with a letter (`[a-z][a-z0-9-]*`), of at most 32 characters (#267, decided by the
maintainer on 2026-11-25). The bounds and the form are defined once, as constants and as one
name type of `wayloop-schemas` with the format `policy-name`, read by the schema and by the
core: the schema of a name states its length as `maxLength` beside the format, so a name too
long gets one error of length, and a fix of a name is never longer than the bound. A policy
outside them is refused as a command input, at the list or at the name, and no check of the
documents runs. The `area` of epics and tasks and the `commit_scope` of living specifications
are names of the policy and have the same form.

An `area` value is the area name without the label prefix: `core`, not `area:core`. The
tracker adapter adds the prefix when it writes the label (SPEC-0005).

The check `areas` reads the `area` of each epic and task that passed its schema, in every
status, as the title rules do; an area outside the policy is refused with its own code,
`area_outside_policy`, the reason `enum` at `/area` and the areas of the policy in `expected`:
one code, one meaning, rather than `artifact_schema` with the reason `enum` (#160, decided by
the maintainer on 2026-11-28).

The check `commit_scopes` reads the `commit_scope` of each living specification that passed
its schema, in every status and in both forms, YAML and Markdown, against the scopes of the
policy in force, of the project, of the input or the default, in the same way as `areas`; a
scope outside the policy is refused with its own code, `commit_scope_outside_policy`, the reason
`enum` at `/commit_scope` and the scopes of the policy in `expected`, in the order of the
policy; the error carries no member `fix`, as `area_outside_policy`, and for the Markdown form
its `source` is the header row `Commit scope`. A policy without a scope refuses every living
specification, with an empty `expected`. The code is new: `commit_header`, which refuses a
commit whose scope the policy does not hold at `/header`, means a header out of its grammar,
not a member of an artifact out of the policy, and one code keeps one meaning (#540, decided by the maintainer on 2026-12-28).

The check `branch_types` reads the `branch_type` of each task that passed its schema and gives
one, in every status, against the types of the policy, in the same way; a type outside the
policy is refused with its own code, `branch_type_outside_policy`, the reason `enum` at
`/branch_type` and the types of the policy in `expected`, in the order of the policy; the error
carries no member `fix` (#529, decided by the maintainer on 2026-12-25: one code, one meaning,
as `area_outside_policy`). A task without `branch_type` has the type `feat`, the type its claim
takes (SPEC-0002, Names of a checkout), and is checked in the same way: a policy whose types do
not hold `feat` refuses it with `branch_type_outside_policy` at `/branch_type`, with the types
of the policy in `expected` and a message that names `feat` as the type it takes; `validate`
reports no default for it, since it derives no branch (#529, decided by the maintainer on
2026-12-26: the same meaning for `validate` and the claim).

### Identifiers

The rules below are those of ADR 0008, accepted with its amendment on the roles of the two
identifiers (#4).

- An identifier is a type prefix and a sequence, per type and per project, for example
  `STORY-0042`, `TASK-0107`. The canonical form of the sequence is `[0-9]{4}|[1-9][0-9]{4,}`:
  four digits, zero-padded, up to `9999`, then the number without padding (`TASK-10000`).
  `TASK-107` and `TASK-00107` are refused (R14).
- It is assigned at creation, is independent of the file name, the path and the title, and is
  never reused, also after the artifact is superseded or deleted.
- Parts of an artifact are cited as `<id> <part>`: requirements `SPEC-0003 R2`, acceptance
  criteria of a specification `SPEC-0003 AC1`, of a story `STORY-0042 AC2`, decisions of a
  council report `COUNCIL-0001 D3`, questions `COUNCIL-0001 Q1`. Part numbers are `[1-9][0-9]*`
  without padding, unique within their list (R18) and never reused within their artifact.
- Links are checked by identifier, never by path (ADR 0008).
- Tracker items also carry their tracker number (`issue`) once created. The artifact
  identifier is the identity, kept in the structured block, and what generation uses to find
  the same issue again (ADR 0017); the tracker number is what branches, commits, pull requests
  and release notes cite (ADR 0008, conventions page). The engine records the pair, which
  never changes once recorded.

| Type | Canonical form | Example |
| --- | --- | --- |
| Brief | `BRIEF-<seq>` | `BRIEF-0001` |
| Council report | `COUNCIL-<seq>` | `COUNCIL-0001` |
| Gate issue | `GATE-<seq>` | `GATE-0001` |
| Milestone | `M<n>`, `n` matching `0\|[1-9][0-9]*` | `M0`, `M12` |
| Epic | `EPIC-<seq>` | `EPIC-0003` |
| User story | `STORY-<seq>` | `STORY-0042` |
| Living specification | `SPEC-<seq>` | `SPEC-0003` |
| Change delta | `CHANGE-<seq>` | `CHANGE-0012` |
| Task | `TASK-<seq>` | `TASK-0107` |
| Hand-over record | `HANDOVER-<issue>-<k>`, both matching `[1-9][0-9]*` | `HANDOVER-12-3` |

Allocation (R23). The allocator of the engine gives a new artifact the highest sequence of its
type found on the default branch (files) and in the tracker (structured blocks and milestone
descriptions), plus one; removed and superseded artifacts count. Two branches may allocate the
same identifier; CI checks uniqueness again against the default branch and the tracker before
merge, and both artifacts that carry the identifier are refused, each error pointing to the
other (R14). The branch that is not yet merged then takes a new identifier before it merges (Q4).

Milestones are numbered from `M0`, without leading zeros. The number records the order of
creation, not the order of delivery: moving a milestone in the plan never renumbers it. The
first identifier of a type with a sequence is `<PREFIX>-0001`; a `<PREFIX>-0000` found in the
set counts for the highest number, but is never allocated (#270, decided by the maintainer on
2026-12-06, review of #437).

Hand-over identifiers need no allocator: the engine writes `HANDOVER-<issue>-<k>`, where `k`
is the next number of the hand-overs of that issue. Only the holder of the checkout can end a
session (SPEC-0003 R10), so two hand-overs of one issue are never recorded at the same time.

### Where artifacts live

ADR 0002 puts the plan (roadmap, epics, stories, tasks, progress, decisions, questions) in the
tracker and the specifications in the repository. ADR 0007 makes runtime files the source of
truth of the ledger, the state and the summaries, with SQLite only as a rebuildable index.

| Type | Location | Reason |
| --- | --- | --- |
| Brief | Repository file `plan/briefs/BRIEF-<seq>.yaml`; the engine posts its summary and open questions as a comment on its gate issue, where the person approves it | Decision of the maintainer (Q1): the file stays reviewable with a diff, the gate stays asynchronous in the tracker (ADR 0002) |
| Council report | Repository file `plan/council/COUNCIL-<seq>.yaml`; the engine posts its decisions and questions as a comment on its gate issue, where the person approves it | As for the brief (Q1); a stable input for regenerating the roadmap (ADR 0017) |
| Gate issue | Tracker issue, structured block in the body | ADR 0012: gates are tracker states; Q1: approval is given on the issue |
| Milestone | Tracker milestone, structured block in the description | ADR 0002: the roadmap is in the tracker |
| Epic | Tracker issue with the label `epic`, structured block in the body | ADR 0002: epics are in the tracker |
| User story | Tracker sub-issue of its epic, structured block in the body | ADR 0002: stories are in the tracker; SPEC-0013 R5 |
| Living specification | Repository file `specs/<NNNN>-<capability>/spec.md` | ADR 0002: specifications are in the repository; ADR 0014: one per capability |
| Change delta | Repository folder of the change; its layout is fixed by SPEC-0009, not by this specification | ADR 0002: specifications and their changes are reviewed with the code; ADR 0014 |
| Task | Tracker sub-issue of its epic, structured block in the body, whatever its complexity | ADR 0002: tasks are in the tracker; decision of the maintainer (Q3): a pull request closes one planned task, which needs an issue |
| Hand-over record | JSON file under `<git common dir>/wayloop/`, published as a comment on its issue | ADR 0007: runtime files are the source; ADR 0003: summaries are published on the issue, which is the durable memory |

Brief and council report files are YAML in the normalised form of their type, as in
`examples/`. YAML needs no second parser and no normalisation step, and an agent fills it
against the schema directly (ADR 0009 C4); long prose uses block scalars. The file name carries
the identifier so that a person finds the file; the identity is the `id` field, and a file name
that differs from it gives a warning.

Plan items before their tracker item exists. A milestone, epic, story or task proposed by
SPEC-0013 is a file `plan/items/<id>.yaml` in the normalised form, validated by the same
schema as the tracker form. When the tracker item is created, the tracker form is the source
(ADR 0002) and the change that records the issue or milestone number removes the file (R25):
two writable copies of one item would drift. `wayloop init` creates the folders `plan/briefs/`,
`plan/council/` and `plan/items/`. When a ledger exists, `wayloop init` records nothing in it and
succeeds, its data saying that the ledger exists, after the ledger is loaded, so that a broken or
unsupported ledger is still reported with its own code; a second run changes nothing (#5,
decided by the maintainer on 2026-12-22). On every run `wayloop init` checks the configuration,
a ledger existing or not, creates a missing file of the structure, never writes a file that
exists, and reports a file of the structure that cannot be written with `storage_failed`; with
`--input`, an input whose `ledger` or `found` contradicts the disk is refused with
`command_input`, reason `conflict`, before anything is written (#5, decided by the maintainer on
2026-12-22). In a repository without `wayloop.toml`, `wayloop init` writes a guide
`wayloop.toml` alone, with the values it deduces (the approver who runs it, the name of the
project from the root folder) and every token budget and the checks of `verify` left for the
person to fill, listed in its data; once they are filled, a second run creates the project (#5,
decided by the maintainer on 2026-12-22). The local cache of the tracker is never a source of truth
(ADR 0002).

Milestones of the roadmap file. A project that keeps its plan in the file `roadmap/roadmap.yaml`, as
this repository does, plans its milestones there, one place where milestones live, so `wayloop
validate` reads them too (R27; #229, decided by the maintainer on 2026-11-29). The identifier of
each is the first word of the `title` of an entry of its list `milestones`, kept when it has the
form of a milestone identifier, as the header row `Milestone` of a living specification is read
(`M0 · Foundations` gives `M0`); any other member, entry or title gives none, since the file is
checked by the tools that write it, not by `validate`. The identifiers reach the engine in the
member `milestones` of the input of `validate`, in the order of the file, an additive member of
version 1, which no release holds, so the existing contract cases `maximal` and `null-is-absent`
gain it (#229, decided by the maintainer on 2026-11-29). A milestone of the file has no status of
the model, so it is never superseded; a milestone artifact of the set is found first, so its
status still counts (R27). When the file does not exist, nor its folder, `milestones` is not
given and links to milestones resolve against the set only. The file is read alone, not counted
in the 32 MiB of the set.

A roadmap file that exists but is not read never stops the command and is never ignored
silently (R28): `milestones` is not given, and the fact reaches the engine in the member
`roadmap_unreadable` of the input, `{fault, line, message}`, an additive member of version 1
given to the contract cases `maximal` and `null-is-absent` as `milestones` is. The member is
`fault`, not `reason`, so that `reason` keeps the one vocabulary of the reasons of an error
(ADR 0009 C3). Its `fault` is `syntax` for a file not UTF-8, not valid YAML, empty, holding
several YAML documents or whose root is not a mapping, with the `line` of the fault from 1;
`length`, without a line, for a file larger than 1 MiB or whose document would take more than
8 MiB of counted bytes (#416, decided by the maintainer on 2026-11-30, replacing `syntax` for
these two bounds, decided by the maintainer on 2026-11-29); `link` when the file, or
a folder above it, is a symbolic link; `not_a_file` when something else is in their place, such
as a folder in place of the file; `read` when the platform does not let it be read. `line` is
given with the fault `syntax` only: beside another fault it is refused as a command input, reason
`conflict` at `/roadmap_unreadable/line`, without `fix`, since no value written there is accepted
(R28; #229, decided by the maintainer on 2026-11-29). `line` is absent when no line applies, and
`message` carries what the parser or the platform reported.
The warning `roadmap_unreadable` is a new code for a new meaning (ADR 0009 C8); it has no `fix`,
since no value written at the member makes the file readable, and it quotes the message within
the bound of every quote of the engine, 80 characters. Without `milestones`, links to milestones
resolve against the set only, so a link to a milestone only the file would hold gets its
`link_missing`, and the message of the warning says so. Milestones given beside the member still
resolve: each member keeps its meaning, and the command line never gives both (#229, decided by
the maintainer on 2026-11-29).

### Statuses and transitions

The tables list the transitions the model allows (R13) and the initial statuses (R19).
Triggers and guards are specified in SPEC-0002; a transition marked "person" is an approval
state, which the loop cannot pass unless the recorded project policy waives the gate that guards
it (constitution IV as amended by ADR 0032; the third case of the actor rule below). `done` and `superseded` are terminal for
every type: an artifact in a terminal status is not changed again, and its broken links are
warnings, not errors (R3).

A transition is allowed only to the actor it names, person or engine, so that the engine never
takes an approval and a person never bypasses the guard of an engine transition. The actor is
who decides the change: a transition that the engine records on the approval or the rejection
of a person (SPEC-0002 G2, G3, I34) has the actor person. Where the actor is known, a change by
another actor, or to the status the artifact already has, is not listed and is refused under
R13, with the targets that actor may reach from the current status in `expected`, none from a
terminal status (#347, decided by the maintainer on 2026-11-28).

A third case completes the rule (#372, ADR 0032 D6, decided by the maintainer on 2026-11-28): a
transition whose actor is a person may be taken by the engine when the recorded project policy
waives the gate that guards it (SPEC-0002 R17, row G7). The transition is recorded with the
engine as actor, no person in `by`, and the reference of the `gate_waived` event that allows it
(member `waiver` of `artifact_status_changed`, SPEC-0002 section Events); it is never recorded as
the act of a person. A transition guarded by a gate of the floor of SPEC-0002 R61 never has this
case (today no artifact transition is guarded by one), and a transition that no gate guards, such as a move to `superseded` asked by a person, is
not a waived transition and keeps the actor person. The transitions held as data by #347 carry,
for each person transition, the gate kind that guards it, so that the core decides the third
case from the data (#372, ADR 0032 "What follows"). Which gate guards each person transition is
listed in the table below (#372, Q7, decided by the maintainer on 2026-11-28). The engine takes a waived transition only with the
reference of a `gate_waived` whose kind guards that transition and whose subject is the artifact,
or the subject of the gate issue; any other reference is refused under R13 (#372 point 8,
decided by the maintainer on 2026-11-28).

| Type | Person transition | Gate kind that guards it (SPEC-0002) |
| --- | --- | --- |
| Brief | `draft` to `approved` | `brief` |
| Council report | `draft` to `approved` | `council_report` |
| Gate issue | `draft` to `done` | The gate of its subject, `brief` or `council_report` (Q7) |
| Milestone, epic, user story, task | `draft` to `approved` | `roadmap` or `roadmap_change` |
| Living specification | `draft` or `surveyed` to `approved` | `specification` |
| Change delta | Its person transitions | Owned by SPEC-0009, outside this table until that specification names their gate |
| Every type | A move to `superseded`; a milestone or a living specification to `done` | None: always the act of a person |

This table is derived by #372 from the transitions of this specification and the rows of
SPEC-0002, and confirmed with Q7 (decided by the maintainer on 2026-11-28). Where the class `specification` is waived, the
transition of a living specification to `approved` is taken at the merge of the pull request that
sets it to `Approved` (SPEC-0002, section Gates and approval states).

`validate` checks the form of a change: it compares each artifact with its status on the default
branch and sees a change of a document, not who made it, so it refuses a change that no actor
may take, with the statuses any actor may reach in `expected`, and an unchanged status is no
change. The actor is not checked by `validate`: the engine compares each status change in
the files of a head it observes, against the same base, the default branch, with the ledger, and
holds the issue with `reconciliation_required` and the code `status_change_unapproved` when no
recorded approval or waiver allows it; it holds rather than refuses, since the observation of a
head is never refused (SPEC-0002 R79, R32; #6, decided by the maintainer on 2026-11-28; the hold
and the base, #376, decided by the maintainer on 2026-11-29). The command line
reads the default branch through git; when the root of the project is outside the work tree of a
repository, or is ignored by git there, it gives no base, and a project newly added on a branch
is compared with a default branch that holds none of its artifacts, so each is new (#6, decided
by the orchestrator on 2026-11-28 by the maintainer's criterion).

| Type | Initial statuses |
| --- | --- |
| Brief, council report, milestone, epic, user story, change delta, task, gate issue | `draft` |
| Living specification | `draft`, or `surveyed` when written by the survey (SPEC-0011 R4) |
| Hand-over record | none: it has no status |

A tracker issue of a `done` task that is reopened by a person does not reopen the task: `done`
is terminal, the engine reports the mismatch to reconciliation (SPEC-0007), and further work is
a new task. A reopened task would change the meaning of the pull request that closed it.

### Brief

A short statement of an idea or a scope of work, input of the council (#95).

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `origin` | enum: `light_requirements`, `scope_of_work` | yes | What the brief was written from |
| `owner` | string, tracker handle | yes | Person accountable for the brief |
| `problem` | string | yes | Who needs this and why |
| `goals` | list of strings, at least 1 | yes | Outcomes the project must reach |
| `users` | list of strings, at least 1 | yes | Who uses the result |
| `scope_in` | list of strings, at least 1 | yes | What is included |
| `scope_out` | list of strings | no | What is excluded |
| `constraints` | list of strings | no | Budget, deadlines, technology, regulation |
| `open_questions` | list of strings | no | Questions the council must answer |

- Identifier: `BRIEF-<seq>`.
- Statuses: `draft`, `approved`, `superseded`.
- Transitions: `draft` to `approved` (person, on the gate issue, R17: the brief goes to the council); `draft` or `approved` to `superseded` (person).
- Required links: none. Optional: `superseded_by`.

### Council report

The moderator report of ADR 0016 and SPEC-0012 R4.

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `brief` | `BRIEF` identifier | yes | The brief the council answered |
| `mode` | enum: `one_mind`, `independent` | yes | How the council ran (SPEC-0012 R6) |
| `roles` | list of strings, at least 1 | yes | Roles that gave an opinion |
| `decisions` | list of objects `{id, statement, reason}`, at least 1 | yes | Decisions; `id` is `D<k>`, cited as `COUNCIL-<seq> D<k>` |
| `rejected_alternatives` | list of objects `{option, reason}` | yes, may be empty | Options considered and rejected |
| `dissent` | list of objects `{role, position, decision}` | yes, may be empty | Positions that disagree with a decision; `decision` is the `D<k>` of a decision of this report (R18) |
| `risks` | list of objects `{description, mitigation}` | yes, may be empty | Risks and their mitigation |
| `questions` | list of objects `{id, question, options, recommendation, answer}` | yes, may be empty | Unresolved conflicts for the maintainer; `id` is `Q<k>`, cited as `COUNCIL-<seq> Q<k>`; `options` has at least 2 entries; `recommendation` is one of `options`; `answer` is absent until decided, then one of `options` (R18) |

- Identifier: `COUNCIL-<seq>`.
- Statuses: `draft`, `approved`, `superseded`.
- Transitions: `draft` to `approved` (person, on the gate issue, R17; guard in SPEC-0002: every question answered); `draft` or `approved` to `superseded` (person).
- Required links: `brief`, which must exist and not be superseded (R4).

### Gate issue

The tracker issue on which a person approves a brief or a council report (Q1, ADR 0012). It
makes the approval asynchronous and visible, and gives the pull request that adds the file an
issue to close (R10).

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `subject` | `BRIEF` or `COUNCIL` identifier | yes | The brief or council report submitted for approval |
| `issue` | integer | when `status` is `done`; optional in `draft` and `superseded` (decided by the maintainer on 2026-11-23) | Tracker number |
| `approved_by` | string, tracker handle | when `status` is `done` and the gate was approved by a person; absent when `waiver` is present | Person who approved, as recorded in the ledger (R17) |
| `waiver` | string, SHA-256 of the `gate_waived` event | when `status` is `done` and the gate was waived under the autonomy profile of the policy (SPEC-0002 R17); absent when `approved_by` is present | The waiver that let the engine move the gate issue to `done`; it names no person, since no person approved (#372, Q7, decided by the maintainer on 2026-11-28) |

- Identifier: `GATE-<seq>`.
- Statuses: `draft`, `done`, `superseded`.
- Transitions: `draft` to `done` (person: approval on the issue, recorded by the engine, R17); `draft` to `superseded` (person, also when a person rejects the gate, so that a rejected gate issue never stays in `draft`, the engine recording the rejection; or engine when the subject is superseded; rejection: decided by the maintainer on 2026-11-25, counter-review of SPEC-0002 and SPEC-0003, item 25; the rejection is an action of the person: #347, decided by the maintainer on 2026-11-28). When the subject is superseded, the engine always creates a new gate for the replacement subject; a gate still in `draft` becomes `superseded` with `superseded_by` naming the new gate, while a gate in `done` stays `done`, since it records an approval that took place (decided by the maintainer on 2026-11-23). SPEC-0002 G5 applies this rule, and G3 the rejection (decided by the maintainer on 2026-11-25, item 25).
- Required links: `subject`, which must exist.

Flow. The pull request that adds the brief or the report closes the gate issue (R10). The
engine posts the summary and the questions as a comment on the gate issue. The person approves
there while the pull request is open; the engine records the approval event and commits the
status `approved` to the branch of that pull request, which can then merge. A later status
change, for example to `superseded`, reaches the file through a new pull request that refers to
the gate issue with `Refs #<n>`. Whatever the file says, the ledger event is the authority
(R17); a status set by hand in the file is reported as a conflict.

### Milestone

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `gate` | string | yes | Observable condition that closes the milestone (release gate) |
| `council_report` | `COUNCIL` identifier | no | Report the milestone was generated from (SPEC-0013 R1) |
| `due` | date | no | Planned date |
| `tracker_number` | integer | when `status` is `implementing` or `done` | Number of the tracker milestone |

- Identifier: `M<n>`, stored in the structured block of the milestone description.
- Statuses: `draft`, `approved`, `implementing`, `done`, `superseded`.
- Transitions: `draft` to `approved` (person: roadmap approval); `approved` to `implementing` (engine: first task claimed); `implementing` to `done` (person: gate met); `draft`, `approved` or `implementing` to `superseded` (person).
- Required links: none. Optional: `council_report`, which must exist and be approved. Whether it is approved is checked with the statuses (R13), not with the links (decided by the maintainer on 2026-11-25).

The milestone uses `tracker_number`, not `issue`: a tracker milestone is not an issue, and its
number belongs to a sequence separate from issues and pull requests, so a field named `issue`
would invite citing it as `#<n>`, which links an unrelated issue.

### Epic

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `milestone` | milestone identifier | yes | Milestone the epic belongs to |
| `outcome` | string | yes | What is true when the epic is done |
| `area` | string, an area of the project policy, without the `area:` prefix | yes | Decides what can run in parallel |
| `issue` | integer | when `status` is `implementing` or `done` | Tracker number |

- Identifier: `EPIC-<seq>`. Title rules: R7 and R8.
- Statuses: `draft`, `approved`, `implementing`, `done`, `superseded`.
- Transitions: as for the milestone, except `implementing` to `done`, taken by the engine when every task of the epic is done or superseded and at least one is done. An epic without tasks, or whose tasks are all superseded, never moves to `done` by itself: nothing was delivered, so a person supersedes it or adds tasks.
- Required links: `milestone`.
- Moving the epic to another milestone changes the milestone of its stories and tasks in a non-terminal status in the same plan change (R24); done and superseded items keep the milestone in which they ended.

### User story

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `epic` | `EPIC` identifier | yes | Parent epic |
| `milestone` | milestone identifier | yes | Must equal the milestone of the epic (R15), as for the task |
| `as_a` | string | yes | Role of the user |
| `i_want` | string | yes | Capability wanted |
| `so_that` | string | yes | Benefit |
| `acceptance_criteria` | list of objects `{id, given, when, then}`, at least 1 | yes | Criteria; `id` is `AC<k>`, cited as `STORY-<seq> AC<k>` |
| `specification` | list of at least one `SPEC` identifier | when `status` is `approved`, `implementing` or `done` | Specifications that turn the story into requirements; a story may span capabilities (ADR 0014) |
| `issue` | integer | when `status` is `implementing` or `done` | Tracker number |

- Identifier: `STORY-<seq>`.
- Statuses: `draft`, `approved`, `implementing`, `done`, `superseded`.
- Transitions: `draft` to `approved` (person); `approved` to `implementing` (engine: first task claimed); `implementing` to `done` (engine: every task that names the story is done or superseded, and at least one is done); `draft`, `approved` or `implementing` to `superseded` (person).
- Required links: `epic`, `milestone`; `specification` from `approved` on.

The guard for `done` is the tasks of the story, not a verification record per criterion. Task
states are observable in the tracker; criteria of a story are refined into acceptance criteria
of its specifications, which the tasks verify (SPEC-0009 R7). A record per story criterion would
duplicate that chain and could disagree with it.

### Living specification

One per capability (ADR 0014). The Markdown layout is the template in
`specs/_templates/spec.md`; its normalisation is described below.

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `capability` | string, words of `[a-z0-9]+` joined by single hyphens, as the `<slug>` of a branch (Naming grammar), with no limit on the number of words (decided by the maintainer on 2026-11-24) | yes | Capability described; the folder slug |
| `owner` | string, tracker handle | yes | Person who approves changes |
| `milestone` | milestone identifier | no | Milestone of the first delivery |
| `commit_scope` | string, a scope of the project policy, checked by `commit_scopes` (section Project policy; #540, decided by the maintainer on 2026-12-28) | yes | Scope used by commits that implement it |
| `related` | list of strings | no | Identifiers of ADRs, issues and specifications; a citation `ADR <NNNN>` with no ADR of that number gives the warning `adr_citation_missing` at the entry that holds it, when the numbers of the ADRs of the project are given in `adrs` (Q5; decided by the maintainer on 2026-11-25); a bare number that follows a citation, in the same entry or in the entries right after it, cites an ADR too, so `ADR 0002, 0003` cites two, and a word that opens a bracket ends the run, so `ADR 0014 (2026)` cites one. The command line reads the numbers from the ADRs of the project, for discovered and for named files (decided by the maintainer on 2026-11-25): each file `<number>-<slug>.md` directly in `docs/en/project/adr/`, a fixed folder until the configuration of ADR 0010, is the ADR of that number, where the number is a sequence number from `0001`: four digits, or five or more without a leading zero, and the slug has at least one character; the engine ignores every other file, such as the index or a malformed name; a folder with no file of an ADR gives `adrs: []`, and without that folder `adrs` is not given (#344, decided by the maintainer on 2026-11-25) |
| `problem` | string | yes | Who needs this and why |
| `scope_in` | list of strings, at least 1 | yes | What is specified |
| `scope_out` | list of strings | no | What is left to other specifications |
| `stories` | list of `STORY` identifiers | no | Stories covered, by identifier |
| `user_stories` | list of strings | no | Stories written as prose, before or without a story artifact |
| `requirements` | list of objects `{id, name, text, status}`, at least 1 | yes | EARS requirements; `id` is `R<k>`; `name` optional, changed by a rename (ADR 0008); `status` is `active` or `removed`; absent means `active`, which is not a default and gives no entry in `meta.defaults_applied` (decided by the maintainer on 2026-11-24) |
| `acceptance_criteria` | list of objects `{id, requirements, text, verification, rubric}`, at least 1 | yes | `id` is `AC<k>`; `requirements` lists at least one `R<k>` of an active requirement; `verification` is a list of at least one of `tdd`, `bdd`, `end_to_end`, `property`, `contract`, `benchmark`, `judge`, `model_exploration`, `manual`, `none` (`model_exploration` and `manual`, #229, decided by the maintainer on 2026-11-29), where `none` is never given beside a technique (decided by the maintainer on 2026-11-25), and the order of the values and a repeated value carry no meaning; `rubric` is a string, required when `verification` contains `judge` (SPEC-0009 R8) |
| `interfaces` | list of strings | no | Commands, schemas and events, with versions |
| `open_questions` | list of objects `{id, text, resolved}` | no | `id` is `Q<k>`, optional; `resolved` is a boolean |
| `extra_sections` | list of objects `{heading, text}` | no | Sections outside the template, kept as prose and not validated; `heading` required and not empty, `text` optional, absent when the section has no content (decided by the maintainer on 2026-11-24) |

- Identifier: `SPEC-<seq>`; the folder number is not the identity, and a folder whose number differs from the identifier gives a warning.
- Statuses: `draft`, `approved`, `surveyed`, `implementing`, `done`, `superseded`.
- Transitions: `draft` to `approved` (person); `surveyed` to `approved` (person, SPEC-0011 R4); `approved` to `implementing` (engine: first task that cites the specification claimed); `implementing` to `done` (person, `specs/README.md`); any non-terminal status to `superseded` (person). A change delta updates the content of a specification in any status but `superseded`; it does not change the status.
- Required links: every `requirements` entry of an acceptance criterion names an active requirement of the same document (R3).
- Removed requirements stay in the list with `status: removed`. The record keeps the highest identifier ever used visible, so that an added requirement never reuses one (R20), and lets a task in a terminal status that cites it resolve with a warning. A removed requirement cited by an artifact in a non-terminal status is refused with `link_superseded` and the reason `state`, with no fix, since it has no replacement; an artifact in a terminal status gets the warning `link_broken_terminal` (decided by the maintainer on 2026-11-25).

#### Markdown form of a living specification

Headings, header rows and status words are always in English, whatever the language of the
project (R6); prose is in the language of the project. A section whose heading is not in the
table, including a translated heading, is kept in `extra_sections` as prose; a required field
whose section is missing is then reported with the reason `missing`.

| Markdown | Document model |
| --- | --- |
| `# SPEC-<seq>: <title>` | `id`, `title` |
| Folder `specs/<NNNN>-<capability>/` | `capability` |
| Header row `Status` (`Draft`, `Approved`, `Surveyed`, `Implementing`, `Done`, `Superseded`) | `status`, lower case |
| Header row `Milestone` (`M<n> · <name>`) | `milestone`, the `M<n>` part |
| Header row `Owner` | `owner` |
| Header row `Related` | `related`, split at commas and semicolons |
| Header row `Commit scope` | `commit_scope` |
| Header row `Superseded by` | `superseded_by`, split at commas |
| Header row `Language`, optional | `language` |
| `## Problem` | `problem` |
| `## Scope`, paragraphs `**In scope:**` and `**Out of scope:**` | `scope_in`, `scope_out`: one entry per list item, or the paragraph as one entry |
| `## User stories` | an item that is only a `STORY` identifier goes to `stories`; any other item to `user_stories` |
| `## Requirements (EARS)`, items `- **R<k>**: <text>`, `- **R<k>** *<name>*: <text>`, `- **R<k>** (removed): <text>` | `requirements` |
| `## Acceptance criteria`, items `- **AC<k>** (R<i>, R<j>): <text> Verification: <words>. Rubric: <text>` | `acceptance_criteria`; `Rubric:` is optional |
| `## Interfaces` | `interfaces` |
| `## Open questions`, items `- [ ] <text>` and `- [x] <text>`, optionally starting with `**Q<k>. ...**` | `open_questions` |
| Any other `##` section | `extra_sections` |

Verification words, matched without regard to case in the text after `Verification:` up to
the first full stop, in the order they appear; other words of that text are ignored. A text
with no mapped word is refused with the reason `enum` and the words below in `expected`. The
words `model exploration` and `manual` are read by the same rule as the others (#229, decided
by the maintainer on 2026-11-29). A negation is not read: `not manual` gives `manual` (#229).

| Markdown word | Enum value |
| --- | --- |
| `TDD` | `tdd` |
| `BDD`, `BDD scenario` | `bdd` |
| `end-to-end` | `end_to_end` |
| `property`, `property test` | `property` |
| `contract`, `contract test` | `contract` |
| `benchmark` | `benchmark` |
| `judge` | `judge` |
| `model exploration` | `model_exploration` |
| `manual` | `manual` |
| `none` | `none` |

Cases the tables above leave open (decided by the maintainer on 2026-11-25). Each refusal below
has the code `artifact_schema` and carries the line it names in `source`:

- `kind` and `schema_version`, which the Markdown form does not carry, are written as
  `specification` and the current version of its schema, and listed in `meta.defaults_applied`
  as two entries with `document`, the pointers `/kind` and `/schema_version` and the reason
  `implied_by_form` (SPEC-0004 R3).
- A header row whose label is not in the table, or that repeats a row already read, is refused
  with the reason `unknown_field` at the pointer of the label as written, for example `/Stato`,
  with the line of the row.
- A section of the template given twice is refused with the reason `duplicate` at the member the
  section fills, the first of its two members for `## Scope` (`/scope_in`) and `## User stories`
  (`/stories`), with the line of the second heading; its content is not read. `duplicate` is
  therefore a reason of `artifact_schema` (Errors).
- A paragraph `**In scope:**` or `**Out of scope:**` given twice in `## Scope` is refused with
  the reason `duplicate` at `/scope_in` or `/scope_out`, with the line of the second marker; its
  content is not read.
- Every Markdown file named explicitly is read as a living specification, wherever it is;
  outside a folder `specs/<NNNN>-<capability>/` it has no `capability`, which is then refused
  with the reason `missing`.
- Text outside the title, the header rows and the sections, or in `## Scope` before its
  paragraphs, is refused with the reason `syntax` at the root, with its line.
- A paragraph in a section read as a list is one entry, as a list item is: a requirement
  written without its `**R<k>**` is then refused at its `id`.
- Text of an acceptance criterion after the verification words that does not start with
  `Rubric:` is appended to its `text`, so that nothing written is dropped.
- A title line without a colon is the title, and `id` is missing.
- The root of the document is at line 1, as for a YAML file, so a missing member, and
  `capability`, which comes from the folder, carry line 1.

Two rules correct defects found by the review of #338, approved by the maintainer as fixes of
defects on 2026-11-25:

- A fenced block opens with three or more backticks or tildes and closes only with a run of the
  same character at least as long, followed only by spaces or tabs (as in CommonMark; #416); a
  line inside it is never a title, a heading, a header row, an item or a marker of Scope.
- A row of the header table is skipped only when both its cells are empty or made only of `-`,
  `:` and spaces; any other row is a header row, refused as above when its label is unknown.

Most specifications of this repository predate these rules (acceptance criteria without their
requirements, open questions without identifiers, extra sections). A migration task that
brings them to this form (#229) must be done before `wayloop validate` runs on this repository.

### Change delta

A reviewable change of a living specification (ADR 0014, SPEC-0009 R2).

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `specification` | `SPEC` identifier | yes | Living specification the delta changes |
| `proposal` | string | yes | Why the change is made |
| `design` | string | no | How the change is made, when the proposal does not say it |
| `operations` | list of objects `{op, requirement, name, text}`, at least 1 | yes | `op` is `added`, `modified`, `removed` or `renamed`; `requirement` is the `R<k>` of an existing requirement, required for `modified`, `removed` and `renamed`, refused for `added`; `text` required for `added` and `modified`, refused for `removed` and `renamed`; `name` required for `renamed`, optional for `added` and `modified`, refused for `removed` (decided by the maintainer on 2026-11-24) |
| `tasks` | list of `TASK` identifiers | no | Tasks that implement the change |
| `issue` | integer | no | Tracker issue that requested the change |

- Identifier: `CHANGE-<seq>`.
- Statuses: `draft`, `approved`, `implementing`, `done`, `superseded`.
- Transitions: `draft` to `approved` (person); `approved` to `implementing` (engine); `implementing` to `done` (engine: delta merged and change archived, SPEC-0009 R3); any non-terminal status to `superseded` (person).
- Required links: `specification`, not superseded; for `modified`, `removed` and `renamed`, an active requirement of it. At most one operation per requirement (R20): a rename with a new text is one `modified` operation with `name`.
- A member refused by the `op` of an operation is an error at that member, `/operations/<i>/<member>`, with the code `artifact_schema`, the reason `unknown_field` and `/operations/<i>/op` in `pointers`. The schema cannot state the absence of a member under a condition, so the check of parts enforces it (decided by the maintainer on 2026-11-24).
- An `added` requirement gets its `R<k>` when the delta is merged, after the highest identifier of the specification, removed ones included (R20). Two deltas open at the same time therefore never claim the same number.

### Task

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `epic` | `EPIC` identifier | yes | Parent epic (R9) |
| `milestone` | milestone identifier | yes | Must equal the milestone of the epic (R9, R15) |
| `story` | `STORY` identifier | no | Story the task serves; its epic must be `epic` (R15) |
| `specification` | list of objects `{spec, requirements}` | no | References such as `SPEC-0003` with `R2`, `R4`; each must exist (R9) |
| `verification` | list of at least one enum value, as in the living specification | yes | Verification techniques (SPEC-0009 R7); `none` is never given beside a technique (decided by the maintainer on 2026-11-23); the order of the values and a repeated value carry no meaning |
| `rubric` | string | when `verification` contains `judge` | Rubric of the judge (SPEC-0009 R8) |
| `area` | string, an area of the project policy, without the `area:` prefix | yes | Decides what can run in parallel |
| `depends_on` | list of `TASK` identifiers | no | Blocking tasks; never the task itself, a superseded task, or a cycle (R18); mapped to native dependencies by SPEC-0005 |
| `complexity` | integer, 1 to 10 | no | Score of SPEC-0013 R3 |
| `expanded_from` | `TASK` identifier | no | Task this subtask was expanded from (SPEC-0013 R3); that task is superseded and lists this one in its `superseded_by` |
| `parallel` | boolean | no | Can run in parallel with other tasks of the epic |
| `issue` | integer | when `status` is `implementing` or `done` | Tracker number, cited by branches and pull requests (R10, R11) |
| `branch_type` | a commit type of the project policy (R21), checked by `branch_types` | no | Type of the branch the engine derives for the issue of the task (R11, SPEC-0002 section Names of a checkout); when absent, `feat` (decided by the maintainer on 2026-11-25, SPEC-0002 Q16), reported as a default applied where the engine derives the branch (#529, decided by the maintainer on 2026-12-25; named `branch_type`, not `type`, because `type` names the artifact type of an item of the plan observation of SPEC-0002: decided by the maintainer on 2026-11-25, second counter-review of SPEC-0002 and SPEC-0003, B10) |

- Identifier: `TASK-<seq>`. Title rules: R7 and R8.
- The member `branch_type` is an additive change of the contract `artifacts/task`, and of the items of type `task` of `plan_observed` (SPEC-0002); the claim reads it from the task in the plan, and uses `feat` for a task without it (decided by the maintainer on 2026-11-25, SPEC-0002 Q16; the member and its reading built in #529).
- Statuses: `draft`, `approved`, `implementing`, `done`, `superseded`.
- Transitions: `draft` to `approved` (person: roadmap approval); `approved` to `implementing` (engine: claim); `implementing` to `approved` (engine: lease expired, SPEC-0003 R11, only while no `step_completed` of the step `pull_request` is recorded for the issue, SPEC-0002 R22; decided by the maintainer on 2026-11-25, second counter-review of SPEC-0002 and SPEC-0003, B1); `implementing` to `done` (engine: closing pull request merged); `approved` to `done` (engine: closing pull request merged while the task is `approved`, as when the merge is observed before any claim, SPEC-0002 I24; decided by the maintainer on 2026-11-25, counter-review of SPEC-0002 and SPEC-0003, item 27); `draft`, `approved` or `implementing` to `superseded` (person, also when a person approves the expansion of the task into subtasks through a `roadmap_change` gate, SPEC-0002 I34, the engine recording it; #347, decided by the maintainer on 2026-11-28).
- Required links: `epic`, `milestone`; every cited specification and requirement; `expanded_from`, when present.

### Hand-over record

The hand-over of SPEC-0003 R12, the start of the next brief (SPEC-0003 R13). The agent submits
a hand-over input; the engine validates it against the input schema first (R22), then adds the
fields it owns and records the result, which validates against the record schema (ADR 0003:
model output enters the state only after schema validation). The input schema has no engine
field, so an agent that sends one, for example `tokens`, is refused with `unknown_field`.

| Name | Type | Required | Set by | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | `handover` | yes | engine | Artifact type |
| `schema_version` | integer | yes | agent in the input, engine in the record | Version of the input schema, then of the record schema |
| `id` | `HANDOVER-<issue>-<k>` | yes | engine | Identifier |
| `language` | BCP 47 tag | no | agent | Language of the prose fields (`not_done`, `open_questions`, `rulings`, `next_step`), as in every artifact (Common rules); when absent, the language of the project (decided by the maintainer on 2026-11-24) |
| `issue` | integer | yes | engine | Tracker number of the issue worked, from the checkout |
| `task` | `TASK` identifier | no | engine | Task of the issue, when it has one |
| `session` | string | yes | engine | Session identifier in the ledger |
| `holder` | string | yes | engine | Holder of the checkout (SPEC-0003 R10) |
| `executor` | string | yes | engine | Executor that ran the session, for example `claude_code` |
| `branch` | string | yes | engine | Branch of the checkout, valid under R11 |
| `step` | enum: `claim`, `reanalysis`, `counter_review`, `checklist`, `build`, `verify`, `review`, `pull_request`, `merge` | yes | agent | Step reached in the issue cycle |
| `files_touched` | list of project paths, in the format `project-path` of `origin.file` (plan, Canonical input of `wayloop validate`) | yes, may be empty | agent | Paths changed by the session, relative to the root of the project; a path with `..` or `\` is refused (decided by the maintainer on 2026-11-24) |
| `not_done` | list of strings | yes, may be empty | agent | Work left |
| `open_questions` | list of strings | yes, may be empty | agent | Questions raised |
| `rulings` | list of objects `{decision, reason, cost_if_wrong}`, at most `RULINGS_MAX` (64), the one bound of every list of rulings (SPEC-0002 R94; #426, decided by the maintainer on 2026-12-21, an amendment of version 1 that no release holds) | yes, may be empty | agent | Rulings of the session (SPEC-0003 R5) |
| `next_step` | string | yes | agent | First action of the next session |
| `recorded_at` | date-time in UTC, with the suffix `Z` | yes | engine | When the engine recorded it |
| `tokens` | integer | yes | engine | Size of the record, within the budget of SPEC-0003 R12; counted by the engine as the length in bytes of the canonical JSON (RFC 8785) of the record without the member `tokens`, divided by four, rounded up (Q6), as SPEC-0003 counts a summary; the count never depends on itself (decided by the maintainer on 2026-11-24) |

- Identifier: `HANDOVER-<issue>-<k>`, assigned by the engine when it records the event.
- Statuses: none. A hand-over is immutable; a later one for the same issue takes its place in the next brief.
- Required links: `issue`, a planned issue; `task`, when present, must exist and carry the same `issue`. A hand-over record is never changed, so it is terminal for R3: a missing `task` is a warning, and a superseded one is accepted. That `task` carries the same `issue` and that `issue` is a planned issue need the tracker, and `wayloop validate` does not check them yet (decided by the maintainer on 2026-11-25).

The `step` values are the identifiers of `IssueStep` of `wayloop-schemas`, re-exported by
`wayloop-core` (decided by the maintainer on 2026-11-24), written in `snake_case`, for example
`counter_review` and `pull_request` (#228). Adding a step is an additive change of the enum;
removing or renaming a step is a breaking change and a new version of both hand-over schemas,
with a migration of older records (R16).

The description of each step in `IssueStep` is part of the contract and follows the column
Meaning of the table Issue states of SPEC-0002; the description of `merge`, which says that
only a person merges, follows ADR 0029 instead: a person merges, or the engine under a waiver of
the policy for the tier `small` (decided by the maintainer on 2026-11-25, counter-review of
SPEC-0002 and SPEC-0003, section 2). The descriptions in `crates/wayloop-schemas/src/cycle.rs`
are corrected by task T1 of `specs/0002-state-machine/tasks.md`, a contract change of the
hand-over schemas under the version rules of ADR 0030.


## Inputs

These inputs are not artifacts: they have no `kind`, no identifier and no status; the
`input_kind` of their entry selects their schema. Adapters assemble them from the tracker or
from git (SPEC-0021 R3); the core validates them.

Every input carries `schema_version`, like the artifacts: the version of the schema of the input
it was written against, required, an integer from 1 (decided by the maintainer on 2026-11-24).
An input is checked against the schema of its own version and migrated to the current one, as
an artifact is, so R16 holds for inputs too. The hand-over input carries it already (Hand-over
record).

Pull request and commit inputs carry no `language` (decided by the maintainer on 2026-11-25):
adapters build them from the tracker and from git, which give none, and their prose is in the
language of the project (R6). They therefore do not share the `Header` of the artifacts, and
`schema_version` is a member of each input type on purpose.

The texts `title`, `branch` and `header`, and `body` of a commit when present, have at least
one character; the `body` of a pull request may be empty and `labels` may be an empty list. An
optional text is left out when it has no value, never written empty (decided by the maintainer
on 2026-11-24). Each label is a non-empty text (decided by the maintainer on 2026-11-25). An
empty text where one is required is refused with the reason `length`.

Names are kept apart from prose (decided by the maintainer on 2026-11-25). The `branch` and each
label are names given by a tool, git or the tracker, spelt as the tool spells it: they are not
prose and have no language, and their type says so. The `title`, the `header` and the bodies are
prose, in the language of the project.

`pull_request` (R10):

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `schema_version` | integer, at least 1 | yes | Version of the schema of the input (R16) |
| `title` | string, at least 1 character | yes | Pull request title, a commit header under R11 |
| `body` | string | yes, may be empty | Pull request body, where the issue is linked |
| `branch` | name, at least 1 character | yes | Head branch, a name given by git |
| `labels` | list of names, each at least 1 character | yes, may be empty | Labels, names given by the tracker, in its spelling |

`commit` (R11):

| Name | Type | Required | Meaning |
| --- | --- | --- | --- |
| `schema_version` | integer, at least 1 | yes | Version of the schema of the input (R16) |
| `header` | string, at least 1 character | yes | First line of the message |
| `body` | string, at least 1 character | no | Lines after the blank line, trailers included; absent when the message has one line |

Issue links in the body (R10). A closing keyword (`Closes`, `Fixes`, `Resolves` and their
forms, without regard to ASCII case) followed by `#<n>` links an issue the pull request completes;
`Refs #<n>` links an issue it does not complete, as the conventions page says. Exactly one issue
is linked, and it is a planned task or a gate issue; a task is linked with a closing keyword, and
`Refs` links only a gate issue (#515, Q3, decided by the maintainer on 2026-12-24).
The issue number of the branch equals the linked issue. The label `no-issue` is the waiver of
this rule under SPEC-0021 R2, for trivial changes; its use is recorded (SPEC-0021 R7).

The reading of a link is the one of `scripts/conventions.py` and the conventions page, so that
the engine and the pull request workflow agree (#160, decided by the maintainer on 2026-11-28):

- The keywords are `close`, `closes`, `closed`, `fix`, `fixes`, `fixed`, `resolve`, `resolves`
  and `resolved`, which complete the issue, and `ref` and `refs`, which do not, without regard
  to ASCII case. A keyword is not preceded by an ASCII letter, digit or underscore; it is
  followed by an optional colon, at least one space or tab, `#` and the number, which is not
  followed by an ASCII letter, digit or underscore. The rule reads no table of Unicode.
- A link counts anywhere in the body, code blocks included: the tracker and the script read the
  body so, and one reading needs no Markdown parser.
- The number is `[1-9][0-9]*` within the range of an issue number, as in a branch; any other
  number links nothing.
- The same issue linked twice is one issue. The body is read once and the reading stops at the
  second distinct issue; the error of two issues names the first two, never the whole list.
- The issue is checked against its kind only when the set holds it: when a gate issue, an epic,
  a story or a task of the set carries it as its `issue`, one of them is a task or a gate issue,
  and when a task carries it, the issue is read as the issue of a task, which asks more of its
  pull request.
  A hand-over names the issue of its work, not an issue of its own, and is not read. An issue
  the set does not hold is not checked further.
- The branch is compared when it raised no error of its schema and names an issue: an exempt
  branch, or one whose form gives no issue, is not compared, and a branch with another fault of
  its grammar still names its issue.
- Errors, with the code `pull_request_link` and no `fix` nor `expected`: no issue, `missing` at
  `/body`; two issues, `conflict` at `/body`; an issue the set gives only as an epic or a story,
  `enum` at `/body`, one reason for each condition (#160, decided by the maintainer on
  2026-11-28); a task of the set linked only with `Refs`, `missing` at `/body`, since the link
  that the rule requires of a task, a closing one, is absent, as it is for no issue (#515, Q3,
  decided by the maintainer on 2026-12-24; the reason, proposed by the implementer under the
  rule of #160 and confirmed by the orchestrator on 2026-12-25); a branch that names another issue, `conflict` at `/branch` with `/branch` and
  `/body` in `pointers`. A body refused by its schema is not read. The error `enum` has no
  `expected`: `expected` lists the values accepted at the pointer, and the accepted kinds, a
  task or a gate issue, are not values of the body, while the accepted issue numbers are a list
  that grows with the input; its message names the artifact that carries the issue.
- The label `no-issue` waives the whole rule, whatever the body, in its exact spelling, as the
  script reads it.
- A waiver is reported in the data of the result for the ledger writer, which records it
  (SPEC-0003): `data.waivers` of `validate`, a list always present, empty when none, of
  `{document, check, by, name}`, the index of the document, the check waived
  (`pull_request_link`), where the waiver comes from, a documented enum whose only value today
  is `label`, and the name of the label, once per waived document, in the order of the
  documents; not a member of the summary of a document and not a warning (#160, decided by the
  maintainer on 2026-11-28). ADR 0026 also foresees a commit trailer as a waiver, which will be
  a new value of `by`, an additive change. A refused set has no data, so it reports no waiver.

## Naming grammar

The grammar of R11, which is the grammar of the conventions page, sections Branches and
Commits. `<type>` and `<scope>` are values of the project policy (R21).

Branches:

| Form | Rule |
| --- | --- |
| `<type>/<issue>-<slug>` | `<issue>` matching `[1-9][0-9]*`, within the range of an issue number, at most 9007199254740991 (#267, decided by the maintainer on 2026-11-25); `<slug>` of 1 to 5 words of `[a-z0-9]+` joined by single hyphens |
| `sprint/S<NN>/<issue>-<slug>` | as above; `<NN>` two digits or more, the number of the sprint file |
| `dependabot/<anything>`, `release/v<anything>`, `revert-<n>-<anything>` | exempt: accepted without further checks |

A branch name that is not exempt has at most 100 characters (#267, decided by the maintainer on
2026-11-25); a longer one is refused with the reason `length`.

Commit header and pull request title:

```text
<type>(<scope>)[!]: <subject>[ [SPEC-<seq>[ R<k>[, R<k>]*]]]
```

- `<type>` is a type of the policy; `<scope>` is required and is a scope of the policy, except
  for `revert`, where it is optional.
- `!` marks a breaking change; the commit then needs a line `BREAKING CHANGE: <text>` in its
  body, with text after the colon, that starts a paragraph or is a footer, a line of the last
  paragraph, where the trailers are (reason `requires`). The footer form was decided by the
  maintainer on 2026-11-25 (#267). A blank line holds only spaces and tabs. For a pull request
  title, the label `breaking-change` is the evidence, checked by SPEC-0021.
- `<subject>` starts with a lower-case ASCII letter, `a` to `z`, or with any character outside
  ASCII; it never starts with an upper-case ASCII letter, `A` to `Z`, nor with another ASCII
  character, such as a digit, a backtick or white space. The rule reads no table of Unicode, so
  its verdict is the same under every version of Unicode, in the core and in
  `scripts/conventions.py` (#267, decided by the maintainer on 2026-11-25). The `fix` lowers an
  upper-case ASCII first letter that starts a word, not an acronym. The subject has no final
  full stop; its trailing white space is trimmed before the rule of the full stop (#267, decided
  by the maintainer on 2026-11-25).
- The header is at most 72 characters, reference included.
- A commit whose header git writes itself is exempt from the grammar, by the form of its header
  and never by its author: a header that starts with `Merge `, `Revert "`, `fixup! ` or
  `squash! ` (#267, decided by the maintainer on 2026-11-25). A pull request title has no such
  exemption.
- A member refused by its schema is not checked again by these rules (#267, decided by the
  maintainer on 2026-11-25): a header, a title or a branch with an error of its own is not read,
  and a breaking commit whose body has an error of its own gets no `requires`.
- A `fix` of a branch or of a header is given only when the corrected value breaks no other rule
  of this grammar (#267, decided by the maintainer on 2026-11-25).

`scripts/conventions.py`, which the commit-msg hook and the pull request workflow of this
repository run, follows this grammar exactly, the core being the specification; a process test
sends shared cases, every commit header of the history of `main` and every remote branch through
both, and they must agree (#267, decided by the maintainer on 2026-11-25).

Producing a branch name: the type is given; the slug is taken from the title, transliterated to
ASCII (accents removed, for example `città` to `citta`), lower-cased, with every run of other
characters turned into one hyphen, and cut after five words. When nothing is left, the slug is
`work`. So that the produced name passes the limit of 100 characters, the slug is then cut to
its whole words that fit, or its first word to the room left when none fits whole; when the type
and the issue leave no room, or the issue is beyond the range of an issue number, no name is
produced (#267, following from the limit of 100 characters decided by the maintainer on
2026-11-25).

Titles (R7, R8):

- A type prefix is a leading `<word>[(<anything>)][!]:`, that is `<word>:`,
  `<word>(<anything>):`, `<word>!:` or `<word>(<anything>)!:`, where `<word>` is a type of the
  policy, without regard to case (the breaking mark `!` decided by the maintainer on
  2026-11-25). The scope ends at the first `):` or `)!:`, so `<anything>` may hold `)`.
- A bracket tag is a group `[...]` at the start or at the end of the title, closed by its
  matching bracket, nested brackets counted; an unbalanced group is not a tag.
- A final full stop is a title that ends with `.`.
- Two titles are equal when they are equal after leaving out the characters of the Unicode
  property `Default_Ignorable_Code_Point`, Unicode NFKC normalisation, full case folding, NFKC
  normalisation again, leaving out those characters again (#416, replacing NFC, which was decided
  by the maintainer on 2026-11-25 in the review of #342), trimming and collapsing runs of white
  space into one space. Epic and task titles are compared with each other, in every status
  except `superseded`. The ranges of the two properties read by these rules,
  `Default_Ignorable_Code_Point` and `Bidi_Control` of Unicode 16.0.0, are written in the core
  as a deliberate copy, since neither crate of ADR 0031 exposes them, and a test keeps them equal
  to the `regex` crate, a development dependency only (#416, decided by the maintainer on
  2026-11-30; ADR 0031, as amended on 2026-11-30).
- A title holds no character of the Unicode property `Bidi_Control`, which can show it in
  another order than it is stored: one error `title_format`, after the rules above, whose `fix`
  is the title without them with every rule applied (#416; the code `title_format` and the
  reason `syntax` decided by the maintainer on 2026-11-30).
- Each rule broken is one error `title_format`, in the order of this list; each carries in
  `fix` the title with every rule applied, so a rule that appears once another is fixed counts
  too, and no `fix` when nothing is left of the title (decided by the maintainer on
  2026-11-25).

## Errors

Every refusal is the error report of ADR 0009 C3, with every error found in one pass. Pointers
follow RFC 6901 from the root of the document model sent to validation, which is the input of
C3 (R12); the field `document` of the error gives the index of that document in the input
(SPEC-0004 R2). Each error also carries `source`, the location in the stored form: `{file,
line}` for a repository file, with `line` only when it is known, `{issue}` for a tracker
issue, `{milestone}` for a tracker milestone.
`source` is absent when the document was sent directly in the normalised form. `source` has no
tag naming its form, on purpose: it is output only, and its field names tell the forms apart.

A value that breaks its schema gets one error, for its most basic broken rule; the name of a
member is a value of its own. The order is `type` (and the safe range of an integer, `range`;
plan D5 and the decision of the maintainer of 2026-11-20), then `enum` or `const`, then length
or range, then format (these three: #364, decided by the maintainer on 2026-11-28): a failing
`type`, safe range, `enum` or `const` stops every other check on that value and inside it, and
a failing length of a string stops the check of its format, so the text `ab` where a digest of
64 characters is expected gets `length` alone, not `length` and `syntax`.

No error copies a list that grows with the input; it points to where the list is (decided by the
maintainer on 2026-11-25, superseding the earlier decision of the same day that each error of
`identifier_duplicate` names every other carrier, and the one that no error of a link carries
`related`). Each error of `identifier_duplicate` names one other artifact that carries the
identifier in `related` (SPEC-0004 R2), its `document`, the pointer `/id` and the members of its
`source`: every later carrier names the first, and the first names the second. The same holds
for `title_duplicate`, which shares the rule. The `expected` of `branch_name` and
`commit_header` lists the types or the scopes of the policy (AC21): these lists are bounded by
the schema of the policy (Project policy), in their number and in the length of each name, so
they never grow with the input and AC21 agrees with this rule (#267, decided by the maintainer
on 2026-11-25). Every artifact of a known `kind` whose `id` raised no error is compared,
whatever its other errors, so that the duplicates are found in the same pass as every other
error (ADR 0009 C3; decided by the maintainer on 2026-11-25). A file name or a folder number
that differs from the identifier (section Where artifacts live; living specification) is the
warning `identifier_location` at `/id`, with `fix` the identifier, given only for an artifact
read from a file of a location (decided by the maintainer on 2026-11-25).

Errors of links (`link_missing`, `link_superseded`, `link_broken_terminal`) and of the
hierarchy (`hierarchy_mismatch`) carry no `related`, except for the replacements of a superseded
target below: the pointer and the message name the target (decided by the maintainer on
2026-11-25).

The fix of R4 (decided by the maintainer on 2026-11-25, replacing two earlier decisions of the
same day, one that made `fix` a list and one that listed every replacement in `expected`): the
replacements of a superseded target are the identifiers of its `superseded_by`; they never
include the target itself nor the artifact that holds the link or the dependency (decided by
the maintainer on 2026-11-25). With exactly one, `fix` is that identifier, applicable as is,
and `expected` is a list of it alone. With more than one, neither `fix` nor `expected` is given:
one entry of `related` names the target's list, its `document`, the pointer `/superseded_by`
and the members of its `source`, and the message names only the target. When the target is the
document of the error itself, as in a self-reference in its `superseded_by` with several
replacements, `pointers` holds `/superseded_by` instead, since `related` names only other
documents (ADR 0009; decided by the maintainer on 2026-11-25). With none, neither is
given. A removed requirement has no replacement, so neither is given. `link_broken_terminal`
carries the same `expected`, `fix` and `related` as the error it replaces, and a dependency on a
superseded task (R18) the same as a link. A `fix` is a value valid at its pointer, not a
guarantee that the set becomes valid once it is applied (decided by the maintainer on
2026-11-25).

`superseded_by` is a link like any other: it names artifacts that are not superseded (R4). Its
holder is superseded, so terminal, and a chain or a self-reference is the warning
`link_broken_terminal`. `expanded_from` and `depends_on` of a task accept a superseded target:
they record the history of the work, a subtask naming the task it supersedes, and a dependency
on a superseded task is refused by R18 (decided by the maintainer on 2026-11-25).

A document with an error of its own, of its schema or of the normalisation of its Markdown, is
not checked for links (R3, R15), so that a broken document causes no wave of link errors; it
remains a target of the links of the others, as long as its `id` raised no error (decided by
the maintainer on 2026-11-25).

The rules of parts and deltas (R18, R20), decided by the maintainer on 2026-11-25 as built:

- They read only a document that passed its schema. Their errors come in the parts stage, after
  the links and before the titles, also those with the code `artifact_schema`: a member refused
  by the `op` of an operation and `none` beside a technique.
- The dependencies of a task in a terminal status, `done` or `superseded`, are not checked and
  are not edges of the graph of dependencies, since such a task is not changed again (R3).
- Every dependency on a cycle is refused, not only the one that closed it, since the order of
  the documents does not say which one did. An error of a cycle carries no `related`: the
  pointer and the message name the dependency.
- A part identifier given twice is refused at each carrier after the first, with the first and
  its own `id` in `pointers`; two operations on one requirement are refused at each operation
  after the first, with the first and its own in `pointers`.

`expected` lists accepted values, never a pattern. For a format error (`syntax`), `expected`
is absent and `fix` carries a corrected value when one can be derived, for example `M2` for
`Milestone 2`. For a text refused with `enum` by a schema, and for an unknown `kind`, `fix` is
the accepted value closest to it, by the rule of the closest member of a misspelt key (an
optimal string alignment distance of at most a third of its length, for a text of at most 64
characters), and is absent when none is close enough (#416; ADR 0009 C3, as amended on
2026-11-30: the closest accepted value is a corrected value). An area outside the policy, and a
type or a scope of a branch or a header, get no such `fix`: their lists come from the input, so
the cost would grow with the policy for each document (#416, decided by the maintainer on
2026-11-30). A new meaning gets a new code, and codes are never renamed or reused (ADR 0009
C8).

Bounds of an input and of a report (#416):

- An input of a command is at most 64 MiB, twice the bytes of a set, so that the documents of a
  set and the statuses of its base both fit (#416, decided by the maintainer on 2026-11-30). A
  JSON text is at most 64 MiB of bytes and, once parsed, like an input passed as a value, takes
  at most 64 MiB of counted bytes (the text of every string and key and 128 bytes for every
  value), counted while it is read, so that reading stops at the bound. The pointers the reader
  of JSON text puts in its report, of a repeated key or of a number beyond the range of a
  double, count toward the same bound, each as an entry of 128 bytes and the bytes of the
  pointer, as a document counts the pointers of its lines: one definition of counted bytes for
  every channel (#416, decided by the maintainer on 2026-11-30). The reader writes a pointer
  only for an error, keeps those of the first 100 repeated keys and counts the others in
  `errors_omitted`, so its work stays linear in the size of the text. Its values are nested less
  than 128 levels, the root being level 1 and each array or object adding one: twice the nesting
  of a document, the depth at which the JSON parser stops. An input beyond either bound is
  refused with `command_input`, reason `length`, at the root, before any check. A bound passed
  while reading, also by the pointer of an error, refuses the input with `length` alone, in
  place of `range` and of the repeated keys found so far. A version of the command the engine
  does not run is reported before it, in the same report (#416).
- An error report lists at most 100 errors, the first ones found, and gives the number of the
  others in the member `errors_omitted`, always present, 0 when every error is listed, as the
  member of the same name of `result_rejected` (SPEC-0003) (#416, decided by the maintainer on
  2026-11-30; ADR 0009 C3, as amended on 2026-11-30). The member `errors_omitted` is additive;
  the bound on `errors` is a breaking change of `envelope/result` v1 and of the output of
  `validate` v1, allowed because no release holds them (#355), by the amendment of ADR 0030 of
  2026-11-20, so the change amends version 1 instead of writing version 2. Warnings are not
  bounded by it (#416, decided by the maintainer on 2026-11-30). The schema checker builds,
  with its pointer, at most the first `REPORT_ERRORS_MAX` errors of each document, and the
  format error of `id`, and counts the others into `errors_omitted`, so that its work stays
  linear in the size of the document whatever the number of its errors. The errors listed,
  their order and their count are those of the rule above: an error at a member withheld by the
  normalisation is neither listed nor counted, and the format error of `id` comes after every
  other error of the schema; a refused `id` or `title` keeps the document out of the identifier
  or title stage, and a refused member read by the naming stage is not read, whether that error
  is listed or only counted (#423).
- A file not loaded for a bound of size is refused with the reason `length`, not `syntax`: its
  unreadable entry carries the bound in `error.bound` (`file`, `document` or `set`), an additive
  member of the input of `validate` v1 (#416, decided by the maintainer on 2026-11-30). Once a
  file is refused for the bound of the set, the runtime refuses every later file of the set for
  it, even one that would fit in the bytes left, so the files not loaded for the set are the
  last ones and each is marked `set`. They give one error together, at the first of them, whose
  message counts the others ("this file and the N-1 files after it, marked `set`, were not
  loaded"), not one error per file.
- The roadmap file of R28 beyond a bound of size, larger than 1 MiB or whose document would
  take more than 8 MiB of counted bytes, is reported with the fault `length`, without a line,
  and its warning has the reason `length` (#416, decided by the maintainer on 2026-11-30,
  replacing the fault `syntax` for these bounds, decided by the maintainer on 2026-11-29), so a
  file over its size limit has the reason `length` everywhere.
- A living specification in Markdown may start with a byte order mark, which is skipped. A
  member of its root that is missing, or empty where a value is needed, is reported with a
  message that names its place in the Markdown form (the section, the paragraph of Scope, the
  header row, the title line or the folder of the file); code, pointer and reason are those of
  the schema.

| Requirement | Code | Reasons |
| --- | --- | --- |
| R1, R6, R12 | `artifact_schema` | `missing`, `unknown_field`, `type`, `enum`, `length`, `range`, `syntax`, `requires`, `duplicate` (a repeated section or a repeated paragraph of Scope of a Markdown specification); `unknown_field` also for a member refused by the `op` of an operation, and `enum` for `none` beside a technique in the `verification` of a task or of an acceptance criterion, at each `none`, with the techniques in `expected` (decided by the maintainer on 2026-11-23 and 2026-11-25) |
| R21 | `area_outside_policy` | `enum`, with the areas of the policy in `expected` (#160, decided by the maintainer on 2026-11-28) |
| R21 | `branch_type_outside_policy` | `enum`, with the types of the policy in `expected`, in the order of the policy, for a task whose `branch_type`, or `feat` when it names none, is not a type of the policy (#529, decided by the maintainer on 2026-12-25 and 2026-12-26) |
| R21 | `commit_scope_outside_policy` | `enum`, with the scopes of the policy in `expected`, in the order of the policy, for a living specification whose `commit_scope` is not a scope of the policy (#540, decided by the maintainer on 2026-12-28) |
| R21 | `command_input` | `conflict`, at `/policy` of the input, when the project has a policy and the input gives one (#540, decided by the maintainer on 2026-12-27) |
| R21 | `policy_entry_duplicate`, `policy_types_empty` (codes of SPEC-0002 R52 and R53) | `duplicate`, `missing`: the same conditions as at `wayloop init`, for the lists `types`, `scopes` and `areas` of the project policy, `paths` of an area included (#540, decided by the maintainer on 2026-12-27), at the place of the list in the layers, as `config_schema` on the same list: `/project/document/policy/...` with `source`, or the text of a variable or a flag (#540, decided by the maintainer on 2026-12-28); and for the same lists of the policy of the input, at the pointers of the input (#540, decided by the maintainer on 2026-12-28) |
| R3, R4, R9 | `link_missing` | `missing` |
| R4 | `link_superseded` | `state` |
| R3 (terminal holder) | `link_broken_terminal` (warning) | `missing`, `state` |
| Q5 | `adr_citation_missing` (warning) | `missing` |
| R7 | `title_format` | `syntax` |
| R8 | `title_duplicate` | `duplicate` |
| R10 | `pull_request_link` | `missing`, `conflict`, `enum` (an issue of an epic or a story, without `expected`; #160, decided by the maintainer on 2026-11-28) |
| R11 | `branch_name` | `syntax`, `length`, `enum` |
| R11 | `commit_header` | `syntax`, `missing`, `enum`, `length`, `requires` |
| R13 | `transition_refused` | `state` |
| R14 | `identifier_format` | `syntax` |
| R14, R23 | `identifier_duplicate` | `duplicate` |
| R14 | `identifier_location` (warning) | `conflict` |
| R15 | `hierarchy_mismatch` | `conflict` |
| R16 | `schema_version_unknown` | `enum` |
| R17 | `approval_conflict` | `conflict` |
| R18 | `part_invalid` | `duplicate`, `missing`, `enum`, `conflict` |
| R19 | `initial_status` | `state` |
| R20 | `delta_conflict` | `conflict` |
| R22 | `handover_input` | `unknown_field`, and the reasons of `artifact_schema` |
| R26 | `artifact_location_missing` (warning) | `missing` |
| R28 | `roadmap_unreadable` (warning) | `syntax`, `state` (#229, decided by the maintainer on 2026-11-29), `length` (#416, decided by the maintainer on 2026-11-30) |
| R28 | `command_input` | `conflict`, at `/roadmap_unreadable/line` beside a fault other than `syntax` (#229, decided by the maintainer on 2026-11-29) |

Every artifact type and input kind of this specification has its schema built. A document of a
type whose schema the engine has not loaded is a failure of the engine, the internal error of
ADR 0009 naming the check `schema_<kind>` or `schema_<input_kind>` it could not run, never a
check listed as not built; one rule holds for artifacts and inputs (decided by the maintainer on
2026-11-25).

## Examples

`examples/` holds the normalised form of every type and input, named `<type>.valid.yaml` and
`<type>.invalid.yaml`, with `<type>.<case>.valid.yaml` and `<type>.<case>.invalid.yaml` for
further cases. The valid documents form one consistent project and are validated together,
against `policy.yaml`, without a ledger, so R17 is not checked. Each invalid document is
validated against the valid set; its first comment states the requirement it breaks and the
expected pointer and reason.

## Interfaces
- Schemas under `schemas/artifacts/<kind>/v<N>.json`, one per type, starting at `v1`; the
  hand-over input under `schemas/artifacts/handover/v<N>.input.json`; the inputs under
  `schemas/inputs/pull_request/v<N>.json` and `schemas/inputs/commit/v<N>.json`. All new.
- Every schema change, additive or not, is a new snapshot `v<N+1>.json`; released snapshots
  are immutable, which the pre-edit hook and CI enforce. The engine validates every known
  version and migrates it to the current one (R16). Clients accept enum values they do not
  know (ADR 0009 C5).
- Errors use the report of ADR 0009 C3 with the field `source` and the codes of the section
  Errors.
- Validation exposed by `wayloop validate` (SPEC-0004, #6); project structure, including the
  folders under `plan/`, created by `wayloop init` (#5).

## Dependencies
- This pull request merges after #218 and #219, which accept ADR 0006, ADR 0007 and ADR 0008.
- ADR 0007, ADR 0008 and ADR 0009 are Accepted: the location of hand-overs, the identifier rules and the error report follow them.
- ADR 0012, ADR 0014, ADR 0016 and ADR 0017 are Proposed; the gate issue, change deltas, the council report and the identifier in the structured block depend on them.
- SPEC-0004 R2 needs the same optional field `source` in its error report; this specification depends on that change.
- SPEC-0005 maps every story and every task to a sub-issue of its epic (R1). The tracker limits the number of sub-issues of one parent issue (a platform limit); SPEC-0005 must handle epics larger than that limit.
- The migration of the existing specifications of this repository to the Markdown form above.

## Plan and tasks
`plan.md` and `tasks.md` are written after the maintainer approves this specification
(`specs/README.md`, Agent workflow).

## Open questions
- [x] **Q1. Where do the council report and the brief live?** Decided by the maintainer on 2026-11-17: a repository file, plus a comment by the engine on the gate issue with the decisions and the questions; approval is given on the issue. See Where artifacts live and Gate issue.
- [x] **Q2. Identifiers of tracker items.** Decided by the maintainer on 2026-11-17 with ADR 0008 (#4): both identifiers, with different roles. See Identifiers.
- [x] **Q3. Is every task a tracker sub-issue?** Decided by the maintainer on 2026-11-17: yes, whatever its complexity; SPEC-0013 R5 and SPEC-0005 R1 are aligned. R9 and R10 hold unchanged.
- [x] **Q4. How is a collision of identifiers resolved?** Decided by the maintainer on 2026-11-17: (a), the branch that is not yet merged takes a new identifier before it merges.
- [x] **Q5. Are ADRs a checked kind?** Decided by the maintainer on 2026-11-17: (b), no new kind; a citation `ADR <NNNN>` with no ADR of that number gives a warning.
- [x] **Q6. How are `tokens` counted?** Decided by the maintainer on 2026-11-17: (b), the deterministic estimate computed by the engine.
- [x] **Q7. Which gate guards each person transition, and what does a gate issue record when its gate is waived?** (#372; ADR 0032 D6.) Decided by the maintainer on 2026-11-28 (#372, with SPEC-0002 Q32): (a), with the member named `waiver` as in `artifact_status_changed`: the gate issue moves to `done` with the engine as actor and the reference of the `gate_waived`, and `waiver` takes the place of `approved_by`, exactly one of the two being present; the status in the file of a brief or a council report approved under a waiver is written through a pull request, as after an approval (R17). The rows of the table of section Statuses and transitions are confirmed.
- [x] **Q8. From which source does `validate` take the policy of a project?** (#540, found in the review of #538.) Decided by the maintainer on 2026-12-27, seven answers: (1) the project policy and an input policy together refuse the command; (2) the scopes are the new key `policy.scopes` of the configuration, read by `validate` and not recorded in the ledger; (3) the whole default policy applies only to a project without a policy, otherwise each absent list is filled and reported on its own; (4) a project without areas accepts no area; (5) `validate` reads the configuration, never the ledger, and the limit is written down; (6) only the rules of the lists `validate` reads apply, with the functions of `wayloop init`; (7) defaults and errors have the form of `wayloop init`, `/policy/<member>` and `engine_default`. Also decided: `meta.input_hash` covers the input only, and the file bounds its areas to 256. At: R21, AC41 to AC45, section Project policy (Source of the policy), section Errors; SPEC-0004, section Configuration; SPEC-0021 R1. Two points of the proposal were verified on 2026-12-27: the keys of the section `policy` can be set by a flag and by a variable (SPEC-0004 R35; the test of the flag `policy.areas` in `crates/wayloop-core/src/config/tests.rs`), and an issue whose area is not an area of the recorded policy is not ready, with `not_in_lane` (SPEC-0002, Ready work and lanes).
- [x] **Q9. When does a project have a policy?** (#540, found while writing Q8.) Decided by the maintainer on 2026-12-27: (a), when its configuration gives, from a layer, at least one key of the section `policy`, whichever key; a key filled only by a default does not count, and a project file without the section keeps the whole default policy. The other readings, the presence of a project file, or one of the three lists given, were not taken: the second would leave a section `policy` without the three lists on the 14 default areas, against answer (4) of Q8. At: section Project policy (Source of the policy), AC42, AC45.
- [x] **Q10. Which code refuses the two sources given together?** (#540, found while writing Q8.) Decided by the maintainer on 2026-12-27: (a), `command_input` with the reason `conflict` at `/policy`, as R28 and AC40 refuse a member of the input that conflicts; no new code. At: R21, AC43, section Project policy (Source of the policy), section Errors.
- [x] **Q11. Does the new key `policy.scopes` have a default in `config show`, and may the contract cases it changes be edited?** (#540, found while writing Q8.) Decided by the maintainer on 2026-12-27: (a), `policy.scopes` has the scopes of the default policy as its default, sorted by code point, listed by `config show` in `data.values` with the source `default`, as `policy.types` is, so that `config show` says what `validate` applies; and the maintainer authorised, on that day and for #540, the change of these nine cases of `tests/contract/config_show/v1/`, and of no other case on `main`: `dry-run.json`, `environment-attempts-4.json`, `environment-attempts-7.json`, `environment-keys.json`, `environment-other-variable.json`, `environment-unknown-variable.json`, `maximal.json`, `minimal.json` and `user-absent.json`. Each asserts the length of `data.values`, which grows by one; in `minimal.json` and `environment-keys.json` the entries after `policy.kept_gates` also move by one. No case of `validate` on `main` changes. At: SPEC-0004, section Configuration; task T29.
- [x] **Q12. Counter-review of the amendment of #540** (critic, 2026-12-27; `T29` waited for it.) Two decisions of the maintainer on 2026-12-28: (B1) `scopes` joins the lists of SPEC-0002 R52, just before `types`, `wayloop init` refuses its repeated entries, and `validate` reports the errors of the project policy in the order of R52, so that no contract case of `init` on `main` changes; (D1) the policy of the input follows the same rules of a set, a repeated entry refused with `policy_entry_duplicate` and no type with `policy_types_empty`, its order kept as given. For D1 every contract case on `main` was read on 2026-12-28: 18 cases of `validate` give a policy in the input, none with a repeated entry or with empty types, so none changes; had the lists of the input also been sorted, `commit-scope-outside-the-policy.json` and `task-branch-type-outside-the-policy.json`, which assert `expected` in the order given, would change, and they are not sorted for that reason. The other items, fixed at their place: B2 and S3 (SPEC-0002 R45, R53 and the table Direction of a configuration change; SPEC-0004, section Configuration), B3 and D2 (section Project policy: the pointer names the key of the configuration; class 10), S1, S2 and N4 (AC43 to AC45), S4 and S5 (SPEC-0004, section Configuration, AC46 and AC47), S6 (the guide of `wayloop init`), N1 (SPEC-0021 R1), N2 (`commit_scope`), N3 (SPEC-0002, Related).
- [x] **Q13. Is the `commit_scope` of a living specification checked against the scopes of the policy, and with which code?** (#540, counter-review of 2026-12-27, item N2.) Decided by the maintainer on 2026-12-28: yes, by a check `commit_scopes`, with the new code `commit_scope_outside_policy` at `/commit_scope`. The code of `tests/contract/validate/v1/commit-scope-outside-the-policy.json` was read first: it is `commit_header` at `/header`, a commit header out of its grammar, which is another meaning, so it is not reused. Also accepted on 2026-12-28 (orchestrator, consistent with D1 of Q12): the policy of the input keeps the order given and is not sorted. Every contract case on `main` was read on 2026-12-28: every `commit_scope` of a case is `core`, a scope of the policy in force in its case, and the four cases that hold a living specification, no policy and no other document that reads the policy (`markdown-repeated-section.json`, `markdown-requirement-without-id.json`, `markdown-translated-heading.json`, `markdown-verification-without-a-word.json`) assert nothing about `meta.defaults_applied`, so no case changes. The living specifications of this repository name scopes of the default policy. At: section Project policy, the member `commit_scope` of Living specification, AC47, section Errors; task T29.
