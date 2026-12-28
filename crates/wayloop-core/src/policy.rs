//! The default policy (SPEC-0021 R1, SPEC-0001 R21): the policy that applies when neither the
//! project nor the input of a command gives one, equal to the policy of this repository; and
//! the policy of a project, read from the section `policy` of its effective configuration
//! ([`of_project`]; SPEC-0001, Project policy, Source of the policy; #540).
//!
//! The types and the scopes are those of `scripts/conventions.py`, and the areas those of the
//! `area:` labels of `roadmap/roadmap.yaml`. The crate embeds no file outside itself, so these
//! lists are a deliberate copy: `tests/process/test_conventions.py` keeps them equal to their
//! sources. A check that reads the policy of an input without one reports the default in
//! `meta.defaults_applied` with [`DEFAULT_POLICY`] at `/policy`, through [`applied`].

use serde_json::json;
use wayloop_schemas::config::PolicySection;
use wayloop_schemas::validate::Policy;
use wayloop_schemas::value::PolicyName;
use wayloop_schemas::{DefaultApplied, DefaultReason, Error, Pointer};

use crate::state::config::{
    SCOPES as SCOPES_MEMBER, TYPES as TYPES_MEMBER, name_lists, policy_default,
};

/// The reason of the default policy in `meta.defaults_applied`.
pub(crate) const DEFAULT_POLICY: DefaultReason = DefaultReason::new("default_policy");

/// The member of the input that holds the policy.
pub(crate) const POLICY: &str = "policy";

/// The branch type of a task that names no `branch_type`, for `validate` and for the claim
/// alike (SPEC-0002, Names of a checkout; Q16, B10; #529, decided by the maintainer on
/// 2026-12-26).
pub const DEFAULT_BRANCH_TYPE: &str = "feat";

/// Types of commits, branches and pull request titles.
pub(crate) const TYPES: [&str; 10] = [
    "feat", "fix", "perf", "refactor", "docs", "test", "build", "ci", "chore", "revert",
];

/// Scopes of commits and pull request titles.
pub(crate) const SCOPES: [&str; 26] = [
    "core",
    "runtime",
    "ledger",
    "state",
    "tracker",
    "survey",
    "schemas",
    "security",
    "cli",
    "python",
    "typescript",
    "mcp",
    "plugins",
    "docs",
    "i18n",
    "brand",
    "specs",
    "adr",
    "agents",
    "project",
    "roadmap",
    "ci",
    "deps",
    "release",
    "scripts",
    "benchmark",
];

/// Areas of epics and tasks, without the `area:` prefix.
pub(crate) const AREAS: [&str; 14] = [
    "core",
    "runtime",
    "cli",
    "docs",
    "agents",
    "infra",
    "tracker",
    "survey",
    "sdk",
    "mcp",
    "plugins",
    "release",
    "security",
    "benchmark",
];

/// `list` as names of the policy, sorted by code point: the order of a list that the
/// configuration gives or a default fills (SPEC-0002 R53; SPEC-0001, Project policy).
fn sorted(list: &[&str]) -> Vec<PolicyName> {
    let mut names: Vec<PolicyName> = list.iter().map(|n| PolicyName::new(*n)).collect();
    names.sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
    names
}

/// The default of `policy.types`, the types of the default policy sorted by code point: one
/// source for `wayloop init`, `config show` and `wayloop validate` (#529, #540).
pub(crate) fn default_types() -> Vec<PolicyName> {
    sorted(&TYPES)
}

/// The default of `policy.scopes`, the scopes of the default policy sorted by code point: one
/// source for `config show` and `wayloop validate`; `wayloop init` records no scope (#540,
/// decided by the maintainer on 2026-12-27).
pub(crate) fn default_scopes() -> Vec<PolicyName> {
    sorted(&SCOPES)
}

/// The default policy.
pub(crate) fn default_policy() -> Policy {
    let names = |list: &[&str]| list.iter().map(|n| PolicyName::new(*n)).collect();
    Policy {
        types: names(&TYPES),
        scopes: names(&SCOPES),
        areas: names(&AREAS),
    }
}

/// The policy of a project as `wayloop validate` reads it, with the defaults it took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectPolicy {
    /// The types, the scopes and the names of the areas, each sorted by code point.
    pub(crate) policy: Policy,
    /// The default of each list the project does not give, `scopes` before `types`, each at
    /// `/policy/<member>` with the reason `engine_default`; the areas have no default.
    pub(crate) defaults: Vec<DefaultApplied>,
}

/// The policy of the project whose effective configuration holds `section`, a section `policy`
/// with at least one key given by a layer (SPEC-0001 R21; Project policy, The lists of the
/// project policy; #540, decided by the maintainer on 2026-12-27 and 2026-12-28): `types` and
/// `scopes` as given, or else their default list, reported; the names of `areas`, none when no
/// area is given; each list made a set by the functions of `wayloop init`.
///
/// # Errors
///
/// The errors of the lists, in the order of SPEC-0002 R52: `policy_entry_duplicate` for each
/// repeated path of an area, area, scope and type, then `policy_types_empty`.
pub(crate) fn of_project(section: &PolicySection) -> Result<ProjectPolicy, Vec<Error>> {
    let mut defaults = Vec::new();
    let mut in_force = |given: Option<&Vec<PolicyName>>, member: &str, default: fn() -> Vec<_>| {
        given.cloned().unwrap_or_else(|| {
            let names = default();
            defaults.extend(policy_default(member, json!(names)));
            names
        })
    };
    let scopes = in_force(section.scopes.as_ref(), SCOPES_MEMBER, default_scopes);
    let types = in_force(section.types.as_ref(), TYPES_MEMBER, default_types);
    let (lists, errors) = name_lists(section.areas.as_ref(), &scopes, &types);
    if !errors.is_empty() {
        return Err(errors);
    }
    let areas = lists.areas.into_items().into_iter().map(|a| a.name);
    Ok(ProjectPolicy {
        policy: Policy {
            types: lists.types.into_items(),
            scopes: lists.scopes.into_items(),
            areas: areas.collect(),
        },
        defaults,
    })
}

/// The entry of `meta.defaults_applied` that reports the default policy, or a failure of the
/// engine when it cannot be written.
pub(crate) fn applied() -> Result<DefaultApplied, Box<Error>> {
    let value = serde_json::to_value(default_policy()).map_err(|e| {
        Box::new(Error::internal(format!(
            "The default policy cannot be written: {e}."
        )))
    })?;
    let pointer = Pointer::root().join(POLICY);
    let default = DefaultApplied::new(pointer, value, DEFAULT_POLICY)
        .ok_or_else(|| Box::new(Error::internal("The default policy is written as null.")))?;
    Ok(default.with_message(
        "Neither the project nor the input gives a policy: the default policy applies, the \
         policy of the Wayloop repository.",
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use wayloop_schemas::POLICY_NAME_MAX_CHARS;
    use wayloop_schemas::validate::Policy;

    use wayloop_schemas::config::PolicySection;

    use super::{AREAS, SCOPES, TYPES, applied, default_policy, of_project};
    use crate::schema::format::is_policy_name;

    #[test]
    fn the_lists_are_within_the_bounds_and_the_form_of_a_policy() {
        assert!(TYPES.len() <= Policy::TYPES_MAX);
        assert!(SCOPES.len() <= Policy::SCOPES_MAX);
        assert!(AREAS.len() <= Policy::AREAS_MAX);
        for name in TYPES.iter().chain(&SCOPES).chain(&AREAS) {
            assert!(is_policy_name(name), "{name}");
            assert!(name.chars().count() <= POLICY_NAME_MAX_CHARS, "{name}");
        }
    }

    #[test]
    fn the_lists_have_no_repeated_name() {
        for list in [&TYPES[..], &SCOPES[..], &AREAS[..]] {
            let mut sorted = list.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), list.len(), "{list:?}");
        }
    }

    #[test]
    fn a_project_policy_takes_the_default_of_each_list_it_does_not_give_and_no_area() {
        // SPEC-0001 R21, AC42 (#540, decided by the maintainer on 2026-12-27): `scopes` and
        // `types` take their default list on their own, sorted by code point and reported at
        // `/policy/<member>`, `scopes` first; the areas have no default.
        let section = |members: serde_json::Value| -> PolicySection {
            serde_json::from_value(members).unwrap()
        };
        let read = of_project(&section(json!({"verify_checks": ["unit"]}))).unwrap();
        let (mut types, mut scopes) = (TYPES.to_vec(), SCOPES.to_vec());
        types.sort_unstable();
        scopes.sort_unstable();
        assert_eq!(json!(read.policy.types), json!(types));
        assert_eq!(json!(read.policy.scopes), json!(scopes));
        assert_eq!(read.policy.areas, []);
        let listed: Vec<serde_json::Value> = read.defaults.iter().map(|d| json!(d)).collect();
        assert_eq!(
            listed,
            [
                json!({"pointer": "/policy/scopes", "value": scopes, "reason": "engine_default"}),
                json!({"pointer": "/policy/types", "value": types, "reason": "engine_default"}),
            ]
        );
        // A list given is read sorted and is not a default; an empty list of scopes is kept.
        let given = json!({"types": ["fix", "feat"], "scopes": []});
        let read = of_project(&section(given)).unwrap();
        assert_eq!(json!(read.policy.types), json!(["feat", "fix"]));
        assert_eq!(read.policy.scopes, []);
        assert_eq!(read.defaults, []);
        // No type is refused as `wayloop init` refuses it.
        let errors = of_project(&section(json!({"types": []}))).unwrap_err();
        let [error] = &errors[..] else {
            panic!("{errors:?}");
        };
        assert_eq!(error.code().id(), "policy_types_empty");
        assert_eq!(error.pointer().as_str(), "/policy/types");
    }

    #[test]
    fn the_default_is_reported_at_policy_with_its_value() {
        let default = applied().unwrap();
        assert_eq!(default.pointer().as_str(), "/policy");
        assert_eq!(default.reason().id(), "default_policy");
        assert_eq!(default.document(), None);
        assert_eq!(default.value()["types"], json!(TYPES));
        assert_eq!(default.value()["scopes"], json!(SCOPES));
        assert_eq!(default.value()["areas"], json!(AREAS));
        assert_eq!(default_policy().types.len(), TYPES.len());
    }
}
