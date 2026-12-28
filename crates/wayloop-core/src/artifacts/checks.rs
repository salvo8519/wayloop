//! Identifiers of the checks of `validate`, written in `diagnostics.checks` when they ran and
//! in `diagnostics.not_done` when they did not (ADR 0009 C1, amended on 2026-11-20). Each is a
//! stable `snake_case` value, documented in `docs/en/reference/validate.md`.

use crate::Check;

/// Each document has a known `kind`, or is an input with `input_kind`.
pub const DOCUMENT_KIND: Check = Check::new("document_kind");
/// The `schema_version` of each document is known to its type (SPEC-0001 R16).
pub const SCHEMA_VERSION: Check = Check::new("schema_version");
/// The `id` of each document is in the canonical form of its type (R14).
pub const IDENTIFIER_FORMAT: Check = Check::new("identifier_format");

/// No two artifacts of the set carry one identifier (R14).
pub const IDENTIFIER_DUPLICATE: Check = Check::new("identifier_duplicate");
/// The file name or the folder number of each artifact read from a file names its identifier;
/// a warning otherwise (R14).
pub const IDENTIFIER_LOCATION: Check = Check::new("identifier_location");

/// No epic or task title has a type prefix, a bracket tag or a final full stop (R7).
pub const TITLE_FORMAT: Check = Check::new("title_format");
/// No two epic or task titles, in any status except `superseded`, are equal after
/// normalisation (R8).
pub const TITLE_DUPLICATE: Check = Check::new("title_duplicate");

/// Some folder of a location of the artifact model exists in the project the documents were
/// discovered in (R26); run when `locations` is given, `input_absent` otherwise.
pub const ARTIFACT_LOCATIONS: Check = Check::new("artifact_locations");

/// A living specification sent as Markdown is normalised into its document model (R12).
pub const MARKDOWN: Check = Check::new("markdown");

// The schema of each type is its own check, `schema_<kind>` (`kinds::schema_check`): in `checks`
// when the schema is built, in `not_done` otherwise. The checks run on every set are `markdown`,
// `document_kind`, `schema_version`, `schema_<kind>` of each built type, `identifier_format`,
// `identifier_duplicate`, `identifier_location`, `links`, `parts`, `title_format`,
// `title_duplicate`, `areas`, `branch_types`, `commit_scopes`, `branch_name`, `commit_header`
// and `pull_request_link`, in the order of the stages of the plan, with `statuses` after `parts`
// when `base` is given; then `adr_citations` when `adrs` is given and `artifact_locations`
// when `locations` is given.
/// Links between artifacts and the hierarchy of plan items (R3, R4, R9, R15).
pub const LINKS: Check = Check::new("links");
/// The citations `ADR <NNNN>` in `related` of a living specification against `adrs` (Q5 of
/// SPEC-0001; Q3 of its plan); run when `adrs` is given, `input_absent` otherwise.
pub const ADR_CITATIONS: Check = Check::new("adr_citations");
/// Parts of artifacts and operations of change deltas (R18, R20).
pub const PARTS: Check = Check::new("parts");
/// Transitions and initial statuses against the default branch, given in `base` (R13, R19);
/// run when `base` is given, `input_absent` otherwise.
pub const STATUSES: Check = Check::new("statuses");
/// The `branch` of each pull request follows the grammar of branches, with a type of the policy
/// (R11).
pub const BRANCH_NAME: Check = Check::new("branch_name");
/// The `header` of each commit and the `title` of each pull request follow the grammar of
/// commit headers, with a type and a scope of the policy, and a commit whose header marks a
/// breaking change has its paragraph (R11).
pub const COMMIT_HEADER: Check = Check::new("commit_header");
/// The body of each pull request links exactly one issue, a planned task or a gate issue when
/// the set holds it, and the issue its branch names; the label `no-issue` waives it (R10).
pub const PULL_REQUEST_LINK: Check = Check::new("pull_request_link");
/// The `area` of each epic and task is an area of the project policy, or of the default
/// policy when none is given (R21).
pub const AREAS: Check = Check::new("areas");
/// The `branch_type` of each task that gives one is a type of the project policy, or of the
/// default policy when none is given (R21; SPEC-0002, Names of a checkout).
pub const BRANCH_TYPES: Check = Check::new("branch_types");
/// The `commit_scope` of each living specification is a scope of the project policy, or of
/// the default policy when none is given (R21; #540, decided by the maintainer on 2026-12-28).
pub const COMMIT_SCOPES: Check = Check::new("commit_scopes");
