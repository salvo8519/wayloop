//! The configuration of a project (SPEC-0004, section Configuration; R7, R34, R35): one type,
//! [`Configuration`], from which the contracts `config/project` and `config/user` are generated,
//! the second keeping the personal sections only ([`PERSONAL_SECTIONS`]); and the layers of the
//! configuration, the input of `config show` ([`Layers`]), whose entries of a file
//! ([`ConfigFile`]) are built from the parts of an entry of `validate` (`lines`, `error`).
//!
//! The sections `limits`, `budgets` and `ledger_budgets` reuse the types of the members that a
//! configuration gate proposes ([`LimitsChange`], [`BudgetsChange`], [`LedgerBudgetsChange`]),
//! so that a key of the files and the member of `limits_set` it becomes are one type (plan of
//! SPEC-0004, D7). Their schema states no lower bound ([`NoMinimum`]): the core checks every
//! minimum of a limit or a budget with `limit_range`, the code of SPEC-0002, so that a value
//! below it, a negative one included, has one code wherever it is found (section
//! Configuration).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::contract::rules;
use crate::contract::{ContractError, Direction, schema_for};
use crate::event::machine::override_rules;
use crate::event::machine::{
    BudgetsChange, GateOverride, LedgerBudgetsChange, LimitsChange, PathTier, PolicyArea, TierSkip,
};
use crate::state::{AutonomyProfile, GateKind, QuestionCategory, RiskTier};
use crate::tokens::SizeTokens;
use crate::validate::{FreeDocument, Lines, ParseError, Policy};
use crate::value::{PathPrefix, PolicyName, ToolName, TrackerHandle};
use crate::{Format, Pointer};

/// The sections that the user file may hold, in byte order: the settings of a person, not of
/// the project (section Configuration; ADR 0010). Every other section, and every key at the
/// root, is a project key, refused in the user file with `config_not_personal`.
pub const PERSONAL_SECTIONS: [&str; 4] = ["channel", "executors", "notifications", "routing"];

/// The prefix of every environment variable of the configuration (R35), the form of the format
/// `wayloop-variable`.
pub const VARIABLE_PREFIX: &str = "WAYLOOP_";

crate::formatted_text! {
    /// The name of an environment variable of the configuration: `WAYLOOP_` and any further
    /// characters (R35).
    pub struct VariableName = Format::WayloopVariable;
}

/// The variables of the environment layer, from the name to its text: the schema checks every
/// name by the format `wayloop-variable` (review of #56, S4).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Environment(pub BTreeMap<VariableName, String>);

impl JsonSchema for Environment {
    fn schema_name() -> Cow<'static, str> {
        "Environment".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        rules::map::<VariableName, String>(
            generator,
            "The variables whose name starts with `WAYLOOP_`, from the name to its text (R35).",
        )
    }
}

/// The name of the type of the contract `config/user`, the title of its schema.
pub const USER_CONFIGURATION: &str = "UserConfiguration";

/// The configuration of a project: the sections of section Configuration of SPEC-0004 and the
/// root key `approvers`. Every member is optional: a key not given takes the value of a lower
/// layer, or its default, or is unset (R36).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Configuration {
    /// The tracker handles of the approvers (SPEC-0002 R44), at the root of the configuration,
    /// outside every section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approvers: Option<Vec<TrackerHandle>>,
    /// The token budgets of the steps, in provider tokens (SPEC-0002, Limits and budgets).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budgets: Option<NoMinimum<BudgetsChange>>,
    /// The settings of the channel: a personal section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<ChannelSection>,
    /// The executors (SPEC-0008): a personal section with no member in version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executors: Option<EmptySection>,
    /// The budgets of the documents of the ledger, in size tokens (SPEC-0003 R37).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ledger_budgets: Option<NoMinimum<LedgerBudgetsChange>>,
    /// The limits of an issue (SPEC-0002, Limits and budgets).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limits: Option<NoMinimum<LimitsChange>>,
    /// The notifications (SPEC-0007): a personal section with no member in version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notifications: Option<EmptySection>,
    /// The policy of the project (SPEC-0002, Autonomy profiles; SPEC-0021 adds its members once
    /// approved).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<PolicySection>,
    /// The project itself (SPEC-0002, Names of a checkout).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectSection>,
    /// The roles (SPEC-0008): a section with no member in version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<EmptySection>,
    /// The routing of the executors (SPEC-0008): a personal section with no member in version
    /// 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routing: Option<EmptySection>,
    /// The tracker (SPEC-0005): a section with no member in version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracker: Option<EmptySection>,
}

/// A section whose owner specification is not approved: it has no member in version 1 and
/// gains its members additively with that specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = rules::no_members)]
pub struct EmptySection {}

/// The section `project` (SPEC-0002, Names of a checkout).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct ProjectSection {
    /// The name of the project, which names its worktrees; checked as a slug by `wayloop init`
    /// (SPEC-0002 R53, `project_name_invalid`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// The section `channel`, the settings of the channel that the context of a call overrides
/// (R36).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct ChannelSection {
    /// The output budget, in size tokens; the engine checks its minimum, not the schema (R27).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_budget_tokens: Option<SizeTokens>,
    /// Whether read-only mode is in force (R25).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
}

/// The section `policy`: the members of the policy that SPEC-0002 defines, each as a person
/// writes it, checked by `wayloop init` (SPEC-0002 R52, R53). These lists are sets: `areas` with
/// the `paths` of each area, `skips` with the `steps` of each skip, `waived_gates` and
/// `kept_gates` with the `tiers` and `categories` of each entry, `security_sensitive_paths`,
/// `required_checks`, `verify_checks`, `scopes` and `types`; each is given in any order, and an
/// entry given twice is refused with `policy_entry_duplicate` (#537, decided by the maintainer
/// on 2026-12-27). Each but `scopes` is recorded sorted; `path_tiers` is recorded as given.
/// `scopes` is the one member that `policy_set` does not record: `wayloop validate` reads it
/// from the configuration, with `types` and the names of `areas` (SPEC-0001 R21; #540, decided
/// by the maintainer on 2026-12-27).
// A deliberate copy of the members of `PolicyRulesChange`, with two stated exceptions. It has no
// `project_name`: that member is only recorded by the first `policy_set`, never a key of a file
// (SPEC-0004 Q28). It has `scopes`, which no decision of the loop reads and `policy_set` does
// not record (SPEC-0002 R53; #540). The recorded lists are sorted sets, while a person writes
// plain lists that `genesis` sorts and checks for repeated entries (#537). The test
// `the_policy_section_has_the_members_of_the_recorded_policy` keeps the members equal.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct PolicySection {
    /// The areas of the project, with their paths and tiers, at most 256 (SPEC-0001, Project
    /// policy), so that an error that lists the areas never grows with the file. Their names are
    /// the areas of epics and tasks that `wayloop validate` accepts; a project whose policy gives
    /// none accepts no area (SPEC-0001 R21; #540).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = Policy::AREAS_MAX))]
    pub areas: Option<Vec<PolicyArea>>,
    /// The autonomy profile (SPEC-0002 R60; ADR 0032).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autonomy_profile: Option<AutonomyProfile>,
    /// The overrides that add gate classes to the person gates of the profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept_gates: Option<Vec<GivenOverride>>,
    /// The tiers of the paths that match each pattern.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_tiers: Option<Vec<PathTier>>,
    /// The names of the required checks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_checks: Option<Vec<ToolName>>,
    /// The scopes of commits and pull request titles, each once, at most 256 (SPEC-0001, Project
    /// policy; SPEC-0021 R1), in any order. `wayloop validate` reads them, sorted by code point,
    /// or the scopes of the default policy when they are not given; `wayloop init` refuses a
    /// scope given twice with `policy_entry_duplicate` (SPEC-0002 R52) and does not record them
    /// in `policy_set`, since no decision of the loop reads a scope (SPEC-0002 R53; #540,
    /// decided by the maintainer on 2026-12-27).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = Policy::SCOPES_MAX))]
    pub scopes: Option<Vec<PolicyName>>,
    /// The prefixes of the security-sensitive paths.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub security_sensitive_paths: Option<Vec<PathPrefix>>,
    /// The steps skipped for each tier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skips: Option<Vec<TierSkip>>,
    /// The types of commits, branches and pull request titles, each once, at most 32 (SPEC-0001,
    /// Project policy), in any order; `wayloop init` records them sorted by code point in the
    /// first `policy_set`, or the types of the default policy when they are not given, and refuses
    /// an empty list with `policy_types_empty` (SPEC-0002 R53; #529) and a type given twice with
    /// `policy_entry_duplicate` (SPEC-0002 R52; #537).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = Policy::TYPES_MAX))]
    pub types: Option<Vec<PolicyName>>,
    /// The names of the checks that `verify` runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify_checks: Option<Vec<ToolName>>,
    /// The overrides that remove gate classes from the person gates of the profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waived_gates: Option<Vec<GivenOverride>>,
}

/// An override of the autonomy profile for the gate classes of one kind, as a person writes it:
/// an entry of `waived_gates`, which removes them from the person gates, or of `kept_gates`,
/// which adds them (SPEC-0002 R17, R52, R60; ADR 0032 D1). Its `tiers` and `categories` come in
/// any order; `wayloop init` records them sorted and refuses a repeated entry with
/// `policy_entry_duplicate` (SPEC-0002 R52; #537, decided by the maintainer on 2026-12-27).
// A deliberate copy of the members of `GateOverride` with plain lists: the recorded override
// holds sorted sets, which refuse a list out of order on read. Its schema keeps the name and the
// rules of `GateOverride`, its descriptions say that the lists come in any order; the tests
// `a_given_override_has_the_schema_of_the_recorded_override_but_its_descriptions` and
// `a_given_override_keeps_every_member_of_the_recorded_override` keep the two equal, and the
// conversion below names every member, so that a new member does not compile until it is here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "GateOverride", transform = override_rules)]
pub struct GivenOverride {
    /// The gate kind of the gate classes the entry names; refined by `tiers` for `merge` and by
    /// `categories` for `question`.
    pub kind: GateKind,
    /// The risk tiers of the merge gates the entry names, in any order, each once; required
    /// when `kind` is `merge`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiers: Option<Vec<RiskTier>>,
    /// The categories of the questions the entry names, in any order, each once; required when
    /// `kind` is `question`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub categories: Option<Vec<QuestionCategory>>,
}

/// The given form of a recorded override, its lists in their recorded order: the defaults of
/// the policy, which are recorded overrides, checked as a person would give them.
impl From<&GateOverride> for GivenOverride {
    fn from(recorded: &GateOverride) -> Self {
        let GateOverride {
            kind,
            tiers,
            categories,
        } = recorded;
        Self {
            kind: *kind,
            tiers: tiers.as_ref().map(|t| t.items().to_vec()),
            categories: categories.as_ref().map(|c| c.items().to_vec()),
        }
    }
}

/// A section of limits or budgets whose schema states no lower bound: the schema of `T`, inline,
/// without its `minimum` keywords (section Configuration). The core checks every minimum with
/// `limit_range`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NoMinimum<T>(pub T);

impl<T: JsonSchema> JsonSchema for NoMinimum<T> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        format!("NoMinimum<{}>", T::schema_name()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = Value::from(T::json_schema(generator));
        drop_minimums(&mut schema);
        Schema::try_from(schema).unwrap_or_default()
    }
}

/// `schema` without any `minimum` keyword, at any depth of the members of a section: a fixed
/// schema of the crate, not an input, so the recursion is bounded by its types.
fn drop_minimums(schema: &mut Value) {
    match schema {
        Value::Object(members) => {
            members.remove("minimum");
            members.values_mut().for_each(drop_minimums);
        }
        Value::Array(items) => items.iter_mut().for_each(drop_minimums),
        _ => {}
    }
}

/// The schema of the contract `config/user`: the schema of [`Configuration`] with the personal
/// sections only, and the definitions they still use, titled [`USER_CONFIGURATION`].
///
/// # Errors
///
/// The [`ContractError`] of the schema of [`Configuration`].
pub fn user_schema(direction: Direction) -> Result<Value, ContractError> {
    let mut schema = schema_for::<Configuration>(direction)?;
    if let Some(root) = schema.as_object_mut() {
        root.insert("title".to_owned(), USER_CONFIGURATION.into());
        if let Some(Value::Object(properties)) = root.get_mut("properties") {
            properties.retain(|key, _| PERSONAL_SECTIONS.contains(&key.as_str()));
        }
    }
    keep_used_definitions(&mut schema);
    Ok(schema)
}

/// Removes from `$defs` of `schema` every definition that no `$ref` outside it reaches,
/// directly or through another definition.
fn keep_used_definitions(schema: &mut Value) {
    let Some(root) = schema.as_object_mut() else {
        return;
    };
    let Some(Value::Object(definitions)) = root.remove("$defs") else {
        return;
    };
    let mut used = BTreeSet::new();
    let mut pending: Vec<String> = Vec::new();
    references(&Value::Object(root.clone()), &mut pending);
    while let Some(name) = pending.pop() {
        if !used.insert(name.clone()) {
            continue;
        }
        if let Some(definition) = definitions.get(&name) {
            references(definition, &mut pending);
        }
    }
    let kept: serde_json::Map<String, Value> = definitions
        .into_iter()
        .filter(|(name, _)| used.contains(name))
        .collect();
    if !kept.is_empty() {
        root.insert("$defs".to_owned(), Value::Object(kept));
    }
}

/// The names of the definitions `value` refers to with `$ref: "#/$defs/<name>"`, appended to
/// `out`.
fn references(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(members) => {
            for (key, member) in members {
                match (key.as_str(), member.as_str()) {
                    ("$ref", Some(target)) => {
                        if let Some(name) = target.strip_prefix("#/$defs/") {
                            out.push(name.to_owned());
                        }
                    }
                    _ => references(member, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| references(item, out)),
        _ => {}
    }
}

crate::contract_enum! {
    /// What the entry of a configuration file holds; it chooses which other members are given.
    pub enum ConfigFileFormat {
        /// The file parsed: its JSON value in `document`, with `lines` for the project file and
        /// `foreign_values` for the values without a JSON form.
        Document = "document",
        /// The file did not parse, or is beyond a bound of size: what the parser reported, in
        /// `error`.
        Unreadable = "unreadable",
        /// The user file only: the channel found no place for it, the reason in `reason`
        /// (R36).
        Absent = "absent",
        /// The channel found the file and did not open it: a symbolic link in place of the
        /// project file, which is not followed, something other than a regular file, or a file
        /// the platform did not let it open; no other member (R34). The engine refuses it with
        /// `input_unreadable` and the reason `state` (#56, T3).
        Unopened = "unopened",
    }
}

impl ConfigFileFormat {
    /// The member that an entry of this format requires, beside `format`; none for
    /// `unopened`.
    #[must_use]
    pub const fn content(self) -> Option<&'static str> {
        match self {
            ConfigFileFormat::Document => Some("document"),
            ConfigFileFormat::Unreadable => Some("error"),
            ConfigFileFormat::Absent => Some("reason"),
            ConfigFileFormat::Unopened => None,
        }
    }

    /// Every member an entry of this format may give, in byte order. The core refuses any
    /// other, and `lines` in the user file.
    #[must_use]
    pub const fn members(self) -> &'static [&'static str] {
        match self {
            ConfigFileFormat::Document => &["document", "foreign_values", "format", "lines"],
            ConfigFileFormat::Unreadable => &["error", "format"],
            ConfigFileFormat::Absent => &["format", "reason"],
            ConfigFileFormat::Unopened => &["format"],
        }
    }
}

crate::contract_enum! {
    /// Why the channel passed no user file.
    pub enum AbsentReason {
        /// `$XDG_CONFIG_HOME` holds no absolute path and no home folder is set (section
        /// Configuration).
        NoHome = "no_home",
    }
}

crate::contract_enum! {
    /// The TOML type of a value that has no JSON form (R34).
    pub enum TomlType {
        /// A date-time with an offset.
        OffsetDateTime = "offset_date_time",
        /// A date-time without an offset.
        LocalDateTime = "local_date_time",
        /// A date.
        LocalDate = "local_date",
        /// A time of day.
        LocalTime = "local_time",
        /// A float without a JSON form: `nan` or `inf`, with or without a sign.
        Float = "float",
    }
}

/// A value of a file without a JSON form, which the runtime passes without deciding on it and
/// the core refuses with `config_schema` and the reason `type` at its pointer (R34).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ForeignValue {
    /// The RFC 6901 pointer of the value in the document.
    pub pointer: Pointer,
    /// Its TOML type.
    pub toml_type: TomlType,
}

/// The entry of a configuration file (R34): `format` chooses which other members are given:
/// `document` (with `lines` for the project file, and `foreign_values`), `unreadable` (with
/// `error`), `unopened` (with no other member) or, for the user file only, `absent` (with
/// `reason`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = config_file_rules)]
pub struct ConfigFile {
    /// What the entry holds.
    pub format: ConfigFileFormat,
    /// With the format `document`: the document, checked by the contract of its file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document: Option<FreeDocument>,
    /// With the format `document`, for the project file only: where each value is in the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<Lines>,
    /// With the format `document`: the values without a JSON form; absent or `[]`: none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foreign_values: Option<Vec<ForeignValue>>,
    /// With the format `unreadable`: what the parser reported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ParseError>,
    /// With the format `absent`: why the channel passed no file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<AbsentReason>,
}

/// The member each format requires.
fn config_file_rules(schema: &mut Schema) {
    for format in ConfigFileFormat::ALL {
        if let Some(content) = format.content() {
            rules::require_if_equals(schema, "format", format.id(), &[content]);
        }
    }
}

crate::positive_integer! {
    /// The number of errors a refused user file would have given, from 1, those beyond the
    /// errors a report lists included: the `found` of the warning `user_config_ignored` (R36).
    pub struct IgnoredErrors;
}

/// One `--set <key>=<value>` of the command line, both as text (R39).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Flag {
    /// The key, `<section>.<key>` or a key at the root.
    pub key: String,
    /// The value, read as the text itself for a key of type string and as JSON text for every
    /// other type (R35).
    pub value: String,
}

/// The layers of the configuration (R36), in the form of the input of `config show`, version 1:
/// what the channel read, each layer absent when there is none.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Layers {
    /// The project file `wayloop.toml`; absent: there is no project file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<ConfigFile>,
    /// The user file, without `lines`; absent: there is no user file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<ConfigFile>,
    /// The variables whose name starts with `WAYLOOP_`, from the name to its text (R35);
    /// absent or `{}`: none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment: Option<Environment>,
    /// The values of `--set`, in the order given; absent or `[]`: none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<Vec<Flag>>,
    /// The variables of the environment layer whose name starts with `WAYLOOP_` and whose name
    /// or value is not Unicode text, by name only, a part of a name that is not text replaced:
    /// the channel passes the condition, never the value, and the engine refuses each with
    /// `input_unreadable` and the reason `state` at `/environment` (R35; #56, decided by the
    /// maintainer on 2026-12-21); absent or `[]`: none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unreadable_variables: Option<Vec<VariableName>>,
}

#[cfg(test)]
mod tests {
    // A test stops at the line that failed.
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::{Configuration, PERSONAL_SECTIONS, USER_CONFIGURATION, user_schema};
    use crate::contract::{Direction, schema_for};

    #[test]
    fn the_user_contract_keeps_the_personal_sections_only() {
        let project = schema_for::<Configuration>(Direction::Input).unwrap();
        let user = user_schema(Direction::Input).unwrap();
        let keys = |s: &serde_json::Value| -> Vec<String> {
            s["properties"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect()
        };
        assert_eq!(keys(&user), PERSONAL_SECTIONS);
        for personal in PERSONAL_SECTIONS {
            assert!(keys(&project).contains(&personal.to_owned()), "{personal}");
        }
        assert!(keys(&project).contains(&"approvers".to_owned()));
        assert_eq!(user["title"], USER_CONFIGURATION);
        assert!(user["$defs"].get("PolicyArea").is_none(), "{user}");
    }

    #[test]
    fn the_policy_section_has_the_members_of_the_recorded_policy() {
        // Review of #56, S6: the members of the recorded policy, with two stated exceptions:
        // without `project_name`, and with `scopes`, which `wayloop validate` reads from the
        // configuration and `policy_set` does not record (#540, decided by the maintainer on
        // 2026-12-27).
        use crate::event::machine::PolicyRulesChange;
        use crate::validate::Policy;
        let members = |schema: &serde_json::Value| -> Vec<String> {
            schema["properties"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect()
        };
        let recorded = schema_for::<PolicyRulesChange>(Direction::Input).unwrap();
        let section = schema_for::<super::PolicySection>(Direction::Input).unwrap();
        let mut expected = members(&recorded);
        assert!(!expected.contains(&"scopes".to_owned()), "{expected:?}");
        expected.retain(|m| m != "project_name");
        expected.push("scopes".to_owned());
        expected.sort_unstable();
        assert_eq!(members(&section), expected);
        // The bounds of the lists that `validate` lists in `expected` are those of its policy.
        let bound = |member: &str| section["properties"][member]["maxItems"].clone();
        assert_eq!(bound("areas"), Policy::AREAS_MAX);
        assert_eq!(bound("scopes"), Policy::SCOPES_MAX);
        assert_eq!(bound("types"), Policy::TYPES_MAX);
    }

    /// `value` without its members `description`, at any depth.
    fn without_descriptions(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(members) => {
                members.remove("description");
                members.values_mut().for_each(without_descriptions);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(without_descriptions),
            _ => {}
        }
    }

    #[test]
    fn a_given_override_has_the_schema_of_the_recorded_override_but_its_descriptions() {
        // #537, review of #543 (B1, S2): the override of the section policy has its own schema,
        // under the name of the recorded override, equal to it but for the descriptions, which
        // say that its lists are given in any order.
        use crate::event::machine::GateOverride;
        let mut given = schema_for::<super::GivenOverride>(Direction::Input).unwrap();
        let mut recorded = schema_for::<GateOverride>(Direction::Input).unwrap();
        let tiers = given["properties"]["tiers"]["description"].clone();
        assert!(tiers.as_str().unwrap().contains("in any order"), "{tiers}");
        let categories = given["properties"]["categories"]["description"].clone();
        assert!(
            categories.as_str().unwrap().contains("in any order"),
            "{categories}"
        );
        without_descriptions(&mut given);
        without_descriptions(&mut recorded);
        assert_eq!(given, recorded);
        let section = schema_for::<super::PolicySection>(Direction::Input).unwrap();
        let text = section["$defs"]["GateOverride"].to_string();
        assert!(text.contains("in any order"), "{text}");
    }

    #[test]
    fn a_given_override_keeps_every_member_of_the_recorded_override() {
        // Review of #543, B1: every member of a recorded override, all of them set, survives the
        // given form and back, so that no member is dropped by one of the two types.
        use crate::event::machine::GateOverride;
        let full = serde_json::json!({
            "kind": "question",
            "tiers": ["small"],
            "categories": ["decision"]
        });
        let given: super::GivenOverride = serde_json::from_value(full.clone()).unwrap();
        assert_eq!(serde_json::to_value(&given).unwrap(), full);
        let recorded: GateOverride = serde_json::from_value(full.clone()).unwrap();
        let round = super::GivenOverride::from(&recorded);
        assert_eq!(serde_json::to_value(&round).unwrap(), full);
        assert_eq!(round, given);
    }

    #[test]
    fn the_lists_of_the_policy_section_state_their_bound_from_the_constant() {
        // #529, #540: the bound written in the description of `types`, `scopes` and `areas` is
        // the constant of the policy, the one source of the bound and of the schema (contract
        // audit of #551, S2).
        use crate::validate::Policy;
        let section = schema_for::<super::PolicySection>(Direction::Input).unwrap();
        for (member, max) in [
            ("types", Policy::TYPES_MAX),
            ("scopes", Policy::SCOPES_MAX),
            ("areas", Policy::AREAS_MAX),
        ] {
            let list = &section["properties"][member];
            assert_eq!(list["maxItems"], serde_json::json!(max), "{member}");
            let text = list["description"].as_str().unwrap();
            assert!(text.contains(&format!("at most {max}")), "{member}: {text}");
        }
        let text = section["properties"]["types"]["description"]
            .as_str()
            .unwrap();
        assert!(text.contains("sorted"), "{text}");
    }

    #[test]
    fn a_limit_or_a_budget_states_no_minimum() {
        // Section Configuration: the core checks every minimum with `limit_range`.
        let project = schema_for::<Configuration>(Direction::Input).unwrap();
        for section in ["budgets", "ledger_budgets", "limits"] {
            let text = project["properties"][section].to_string();
            assert!(!text.contains("minimum"), "{section}: {text}");
            assert!(text.contains("integer"), "{section}: {text}");
        }
        let channel = project["properties"]["channel"].to_string();
        let defs = project["$defs"].to_string();
        assert!(channel.contains("minimum") || defs.contains("minimum"));
    }
}
