//! The keys of the configuration and their environment variables (SPEC-0004 R35; plan, D7):
//! [`Keys`] is built once from the schema of `config/project`, and its construction is the check
//! of the generator, run by `wayloop-schemagen` on every generation and by a test on a test
//! schema (AC33): every variable name unique, and no root key that starts with the name of a
//! section followed by `_`.

use core::fmt;
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::Pointer;

/// The prefix of every variable of the configuration (R35).
pub const VARIABLE_PREFIX: &str = "WAYLOOP_";

/// The suffix of a key that names a secret: it holds the name of the variable that holds the
/// secret, never the secret (R34; ADR 0010).
pub const SECRET_SUFFIX: &str = "_env";

/// One key of the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// Its name: `<section>.<key>`, or the name of a key at the root.
    pub name: String,
    /// Its section; none for a key at the root.
    pub section: Option<String>,
    /// Its member in its section, or its name at the root.
    pub member: String,
    /// Its variable, `WAYLOOP_<SECTION>_<KEY>` or `WAYLOOP_<KEY>`, in upper case.
    pub variable: String,
    /// Whether its value is a string, read as the text itself; any other type is read as JSON
    /// text (R35).
    pub text: bool,
}

impl Key {
    /// The pointer of the key in a document of the configuration.
    #[must_use]
    pub fn pointer(&self) -> Pointer {
        match &self.section {
            Some(section) => Pointer::root().join(section).join(&self.member),
            None => Pointer::root().join(&self.member),
        }
    }

    /// Whether the key names a secret, `<name>_env`.
    #[must_use]
    pub fn is_secret(&self) -> bool {
        self.member.ends_with(SECRET_SUFFIX)
    }
}

/// Why the keys of a schema have no unique variables (R35): the generator fails naming them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Collision {
    /// Two keys map to one variable.
    Variable {
        /// The variable.
        variable: String,
        /// The first key.
        first: String,
        /// The second key.
        second: String,
    },
    /// A root key starts with the name of a section followed by `_`, so that its variable could
    /// be read as a key of that section.
    RootKey {
        /// The root key.
        key: String,
        /// The section.
        section: String,
    },
    /// The schema has no object of members at its root.
    NotAnObject,
}

impl fmt::Display for Collision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Collision::Variable {
                variable,
                first,
                second,
            } => write!(f, "the keys {first} and {second} both map to {variable}"),
            Collision::RootKey { key, section } => write!(
                f,
                "the root key {key} starts with the section {section} followed by `_`"
            ),
            Collision::NotAnObject => write!(f, "the schema has no members at its root"),
        }
    }
}

impl std::error::Error for Collision {}

/// Every key of the configuration, sorted by name in byte order, with the lookups by name and
/// by variable built once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keys {
    sorted: Vec<Key>,
    by_name: BTreeMap<String, usize>,
    by_variable: BTreeMap<String, usize>,
}

impl Keys {
    /// The keys of `schema`, the schema of `config/project`: each member of a section, an
    /// object of members, and each other member of the root.
    ///
    /// # Errors
    ///
    /// The first [`Collision`] found, or [`Collision::NotAnObject`].
    pub fn from_schema(schema: &Value) -> Result<Self, Collision> {
        let definitions = schema.get("$defs").and_then(Value::as_object);
        let resolve = |member: &Value| -> Value { resolved(member, definitions) };
        let Some(root) = schema.get("properties").and_then(Value::as_object) else {
            return Err(Collision::NotAnObject);
        };
        let mut keys = Vec::new();
        let mut sections = Vec::new();
        for (name, member) in root {
            let member = resolve(member);
            match member.get("properties").and_then(Value::as_object) {
                Some(members) => {
                    sections.push(name.clone());
                    for (key, schema) in members {
                        keys.push(key_of(Some(name), key, &resolve(schema)));
                    }
                }
                None => keys.push(key_of(None, name, &member)),
            }
        }
        for key in keys.iter().filter(|k| k.section.is_none()) {
            if let Some(section) = sections
                .iter()
                .find(|s| key.member.starts_with(&format!("{s}_")))
            {
                return Err(Collision::RootKey {
                    key: key.member.clone(),
                    section: section.clone(),
                });
            }
        }
        keys.sort_by(|a, b| a.name.cmp(&b.name));
        let mut by_variable: BTreeMap<String, usize> = BTreeMap::new();
        for (index, key) in keys.iter().enumerate() {
            if let Some(first) = by_variable.insert(key.variable.clone(), index) {
                let first = keys.get(first).map(|k| k.name.clone()).unwrap_or_default();
                return Err(Collision::Variable {
                    variable: key.variable.clone(),
                    first,
                    second: key.name.clone(),
                });
            }
        }
        let by_name = keys
            .iter()
            .enumerate()
            .map(|(i, k)| (k.name.clone(), i))
            .collect();
        Ok(Self {
            sorted: keys,
            by_name,
            by_variable,
        })
    }

    /// Every key, sorted by name.
    #[must_use]
    pub fn all(&self) -> &[Key] {
        &self.sorted
    }

    /// The index of the key named `name`.
    #[must_use]
    pub fn by_name(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    /// The index of the key whose variable is `variable`.
    #[must_use]
    pub fn by_variable(&self, variable: &str) -> Option<usize> {
        self.by_variable.get(variable).copied()
    }

    /// The key at `index`.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&Key> {
        self.sorted.get(index)
    }

    /// The index of the key that holds the value at `pointer` of a document of the
    /// configuration: its first token names a root key, or a section whose second token names
    /// the key. Two lookups, whatever the length of the pointer.
    #[must_use]
    pub fn at(&self, pointer: &Pointer) -> Option<usize> {
        let mut tokens = pointer.as_str().split('/').skip(1).map(unescape);
        let first = tokens.next()?;
        self.by_name(&first).or_else(|| {
            let second = tokens.next()?;
            self.by_name(&format!("{first}.{second}"))
        })
    }

    /// Every variable name, in byte order: the candidates of the closest name.
    pub fn variables(&self) -> impl Iterator<Item = &str> {
        self.by_variable.keys().map(String::as_str)
    }

    /// Every key name, in byte order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.by_name.keys().map(String::as_str)
    }
}

/// One reference token of RFC 6901 as written in a pointer, unescaped.
fn unescape(token: &str) -> String {
    token.replace("~1", "/").replace("~0", "~")
}

/// The key `member` of `section`, or of the root, whose schema is `schema`.
fn key_of(section: Option<&String>, member: &str, schema: &Value) -> Key {
    let (name, variable) = match section {
        Some(section) => (
            format!("{section}.{member}"),
            format!("{VARIABLE_PREFIX}{section}_{member}"),
        ),
        None => (member.to_owned(), format!("{VARIABLE_PREFIX}{member}")),
    };
    Key {
        name,
        section: section.cloned(),
        member: member.to_owned(),
        variable: variable.to_uppercase(),
        text: schema.get("type").and_then(Value::as_str) == Some("string"),
    }
}

/// `member` with its `$ref` to a definition of `definitions` replaced by the definition, once:
/// the definitions of a section are not references to further definitions at its root.
fn resolved(member: &Value, definitions: Option<&Map<String, Value>>) -> Value {
    let target = member
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix("#/$defs/"))
        .and_then(|name| definitions?.get(name));
    target.unwrap_or(member).clone()
}
