//! Closed enums and static identifiers of the contracts, each written once.
//!
//! A closed enum has one spelling per value, written once in
//! [`closed_enum!`](crate::closed_enum!): `id()`, `from_id()` and `Display` read it, and two
//! values with the same spelling do not compile. A closed enum of a contract (a reason, a
//! format) is written with [`contract_enum!`](crate::contract_enum!): its serialised form and
//! the values of its JSON Schema read the same spelling, and the doc comments of the enum and
//! of each value are the descriptions of its schema. A static identifier (a code, a check, the
//! reason of a default) is written once in [`static_id!`](crate::static_id!): constants of the
//! engine borrow their text, values read from a document own it.
//!
//! The macros write `Serialize`, `Deserialize` and `JsonSchema` by hand, through paths of this
//! crate, so a crate that uses them needs neither `serde` nor `schemars` among its own
//! dependencies.

use schemars::Schema;
use serde_json::{Map, Value};

/// Whether no spelling of `ids` appears twice; [`closed_enum!`] checks it at compile time.
#[doc(hidden)]
#[must_use]
pub const fn distinct(ids: &[&str]) -> bool {
    match ids {
        [] => true,
        [first, rest @ ..] => !contains(rest, first) && distinct(rest),
    }
}

/// Whether `ids` holds `id`, in a constant context.
const fn contains(ids: &[&str], id: &str) -> bool {
    match ids {
        [] => false,
        [first, rest @ ..] => same(first.as_bytes(), id.as_bytes()) || contains(rest, id),
    }
}

/// Whether `a` and `b` are the same bytes, in a constant context.
const fn same(a: &[u8], b: &[u8]) -> bool {
    match (a, b) {
        ([], []) => true,
        ([x, a @ ..], [y, b @ ..]) => *x == *y && same(a, b),
        _ => false,
    }
}

#[doc(hidden)]
pub mod __private {
    pub use schemars;
    pub use serde;
}

/// The schema of a closed enum: a `oneOf` of documented string constants, which the generator
/// of [`contract`](crate::contract) turns into an `enum` with the meaning of each value in the
/// description, as it does for a derived enum. Called by [`contract_enum!`] only.
#[doc(hidden)]
#[must_use]
pub fn enum_schema(description: &str, values: &[(&str, &str)]) -> Schema {
    let choices = values
        .iter()
        .map(|(id, meaning)| {
            let mut choice = Map::new();
            choice.insert("const".to_owned(), (*id).into());
            choice.insert("description".to_owned(), (*meaning).into());
            choice.insert("type".to_owned(), "string".into());
            Value::Object(choice)
        })
        .collect::<Vec<_>>();
    let mut schema = Map::new();
    schema.insert("description".to_owned(), description.into());
    schema.insert("oneOf".to_owned(), choices.into());
    Schema::from(schema)
}

/// The schema of a string with its `description`, the base of every string schema written by
/// hand.
#[doc(hidden)]
#[must_use]
pub fn string_schema(description: &str) -> Schema {
    let mut schema = Map::new();
    schema.insert("description".to_owned(), description.into());
    schema.insert("type".to_owned(), "string".into());
    Schema::from(schema)
}

/// A closed enum, from its doc comments and one spelling per value.
///
/// ```
/// wayloop_schemas::closed_enum! {
///     /// Colour of a light.
///     pub enum Light {
///         /// Stop.
///         Red = "red",
///         /// Go.
///         Green = "green",
///     }
/// }
/// assert_eq!(Light::ALL, [Light::Red, Light::Green]);
/// assert_eq!(Light::Green.id(), "green");
/// assert_eq!(Light::from_id("red"), Some(Light::Red));
/// assert_eq!(Light::Red.to_string(), "red");
/// ```
///
/// Two values with the same spelling do not compile:
///
/// ```compile_fail,E0080
/// wayloop_schemas::closed_enum! {
///     /// Colour of a light.
///     pub enum Light {
///         /// Stop.
///         Red = "red",
///         /// Also stop.
///         Crimson = "red",
///     }
/// }
/// ```
///
/// The enum derives `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, `Hash`, `PartialOrd` and `Ord`,
/// with the values in the order written. It gets `ALL`, every value in that order; `id()`, its
/// spelling; `from_id()`, the value of a spelling; `meaning()`, the doc comment of the value;
/// and `Display`, which writes `id()`. Only doc comments are accepted on the enum and on its
/// values.
#[macro_export]
macro_rules! closed_enum {
    ($($input:tt)*) => {
        $crate::__ident_enum! { plain; $($input)* }
    };
}

/// The one parser of [`closed_enum!`](crate::closed_enum!) and
/// [`contract_enum!`](crate::contract_enum!): the enum, its spelling and, for a `contract`
/// enum, its serialised form and schema.
#[doc(hidden)]
#[macro_export]
macro_rules! __ident_enum {
    (
        $kind:ident;
        $(#[doc = $doc:literal])*
        $vis:vis enum $name:ident {
            $(
                $(#[doc = $value_doc:literal])*
                $variant:ident = $id:literal
            ),+ $(,)?
        }
    ) => {
        $(#[doc = $doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis enum $name {
            $(
                $(#[doc = $value_doc])*
                $variant,
            )+
        }

        $crate::__ident_common!($name, &[$($id),+]);

        impl $name {
            /// Every value, in the order of declaration.
            pub const ALL: [Self; { let ids: &[&str] = &[$($id),+]; ids.len() }] =
                [$(Self::$variant),+];

            /// The spelling of the value.
            #[must_use]
            pub const fn id(self) -> &'static str {
                match self {
                    $(Self::$variant => $id,)+
                }
            }

            /// The meaning of the value: its doc comment, one line per line of the comment,
            /// the description of the value in the schema of a contract enum.
            #[must_use]
            pub const fn meaning(self) -> &'static str {
                match self {
                    $(Self::$variant => concat!($($value_doc, "\n"),*),)+
                }
            }
        }

        $crate::__ident_contract! {
            $kind; $name; concat!($($doc, "\n"),*);
            $(($id, concat!($($value_doc, "\n"),*))),+
        }
    };
}

/// What every closed enum has, from its `ALL` and `id()`: the check, when compiled, that the
/// spellings `ids` are distinct; `from_id()`; and `Display`, which writes `id()`. Used by
/// [`closed_enum!`](crate::closed_enum!), [`contract_enum!`](crate::contract_enum!) and the enums
/// built from other enums (`state`).
#[doc(hidden)]
#[macro_export]
macro_rules! __ident_common {
    ($name:ident, $ids:expr) => {
        // Two values with one spelling would make the enum ambiguous: it does not compile.
        const _: () = ::core::assert!(
            $crate::ident::distinct($ids),
            ::core::concat!(
                "two values of ",
                ::core::stringify!($name),
                " have the same spelling"
            )
        );

        impl $name {
            /// The value spelt `id`; `None` when no value has that spelling.
            #[must_use]
            pub fn from_id(id: &str) -> ::core::option::Option<Self> {
                Self::ALL.into_iter().find(|value| value.id() == id)
            }
        }

        impl ::core::fmt::Display for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.write_str(self.id())
            }
        }
    };
}

/// Nothing for a `plain` closed enum; for a `contract` enum, `Serialize` as its spelling,
/// `Deserialize` that refuses any other text, and the schema of its documented values.
#[doc(hidden)]
#[macro_export]
macro_rules! __ident_contract {
    (plain; $($rest:tt)*) => {};
    (contract; $name:ident; $doc:expr; $(($id:literal, $value_doc:expr)),+) => {
        $crate::__serialize_id!($name);
        $crate::__deserialize_id!($name, &[$($id),+]);
        $crate::__json_schema!($name, $crate::ident::enum_schema($doc, &[$(($id, $value_doc)),+]));
    };
}

/// `Deserialize` of a closed identifier type: a string that `from_id` reads, any other text
/// refused with the accepted spellings `ids`.
#[doc(hidden)]
#[macro_export]
macro_rules! __deserialize_id {
    ($name:ident, $ids:expr) => {
        impl<'de> $crate::ident::__private::serde::Deserialize<'de> for $name {
            fn deserialize<D: $crate::ident::__private::serde::Deserializer<'de>>(
                deserializer: D,
            ) -> ::core::result::Result<Self, D::Error> {
                const IDS: &[&str] = $ids;
                let id: ::std::string::String =
                    $crate::ident::__private::serde::Deserialize::deserialize(deserializer)?;
                Self::from_id(&id).ok_or_else(|| {
                    <D::Error as $crate::ident::__private::serde::de::Error>::unknown_variant(
                        &id, IDS,
                    )
                })
            }
        }
    };
}

/// `Serialize` of an identifier type: the string of its `id()`.
#[doc(hidden)]
#[macro_export]
macro_rules! __serialize_id {
    ($name:ident) => {
        impl $crate::ident::__private::serde::Serialize for $name {
            fn serialize<S: $crate::ident::__private::serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                serializer.serialize_str(self.id())
            }
        }
    };
}

/// `JsonSchema` of an identifier type: named as the type, with the `schema` given.
#[doc(hidden)]
#[macro_export]
macro_rules! __json_schema {
    ($name:ident, $schema:expr) => {
        impl $crate::ident::__private::schemars::JsonSchema for $name {
            fn schema_name() -> ::std::borrow::Cow<'static, str> {
                ::std::borrow::Cow::Borrowed(stringify!($name))
            }

            fn json_schema(
                _: &mut $crate::ident::__private::schemars::SchemaGenerator,
            ) -> $crate::ident::__private::schemars::Schema {
                $schema
            }
        }
    };
}

/// A closed enum of a contract: a [`closed_enum!`](crate::closed_enum!) whose spelling is also
/// its serialised form and the values of its JSON Schema.
///
/// ```
/// wayloop_schemas::contract_enum! {
///     /// Colour of a light.
///     pub enum Light {
///         /// Stop.
///         Red = "red",
///         /// Go.
///         Green = "green",
///     }
/// }
/// assert_eq!(serde_json::to_string(&Light::Green).unwrap(), r#""green""#);
/// assert_eq!(serde_json::from_str::<Light>(r#""red""#).unwrap(), Light::Red);
/// assert!(serde_json::from_str::<Light>(r#""blue""#).is_err());
/// ```
///
/// On top of [`closed_enum!`](crate::closed_enum!) the enum gets `Serialize`, which writes
/// `id()` as a string; `Deserialize`, which reads a spelling and refuses any other text; and
/// `JsonSchema`, whose descriptions are the doc comments. The type reads documents of its own
/// version of the contract: a client that reads a newer version treats the member as a string
/// and accepts values it does not know (ADR 0009 C5).
#[macro_export]
macro_rules! contract_enum {
    ($($input:tt)*) => {
        $crate::__ident_enum! { contract; $($input)* }
    };
}

/// A static identifier of a contract: a newtype of a text that the constants of the engine
/// borrow and a value read from a document owns.
///
/// ```
/// wayloop_schemas::static_id! {
///     /// A check of the engine.
///     pub struct Probe;
/// }
/// const SCHEMA: Probe = Probe::new("schema");
/// assert_eq!(SCHEMA.id(), "schema");
/// assert_eq!(SCHEMA.to_string(), "schema");
/// let read: Probe = serde_json::from_str(r#""links""#).unwrap();
/// assert_eq!(read.id(), "links");
/// ```
///
/// The type derives `Debug`, `Clone`, `PartialEq`, `Eq`, `PartialOrd`, `Ord` and `Hash`, and
/// gets `new()`, a constant constructor; `id()`; `Display`; `Serialize` and `Deserialize` as
/// its string; and `JsonSchema`, a string whose description is the doc comment. The macro
/// checks no spelling: the type documents the convention its values follow.
#[macro_export]
macro_rules! static_id {
    (
        $(#[doc = $doc:literal])*
        $vis:vis struct $name:ident;
    ) => {
        $(#[doc = $doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        $vis struct $name(::std::borrow::Cow<'static, str>);

        impl $name {
            /// The identifier `id`, borrowed: usable in a constant.
            #[must_use]
            pub const fn new(id: &'static str) -> Self {
                Self(::std::borrow::Cow::Borrowed(id))
            }

            /// The identifier as written in the contract.
            #[must_use]
            pub fn id(&self) -> &str {
                &self.0
            }

            /// The identifier `id`, owned: for one built from other identifiers.
            #[must_use]
            pub fn owned(id: ::std::string::String) -> Self {
                Self(::std::borrow::Cow::Owned(id))
            }
        }

        impl ::core::fmt::Display for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.write_str(&self.0)
            }
        }

        $crate::__serialize_id!($name);

        impl<'de> $crate::ident::__private::serde::Deserialize<'de> for $name {
            fn deserialize<D: $crate::ident::__private::serde::Deserializer<'de>>(
                deserializer: D,
            ) -> ::core::result::Result<Self, D::Error> {
                <::std::string::String as $crate::ident::__private::serde::Deserialize>
                    ::deserialize(deserializer)
                    .map(|id| Self(::std::borrow::Cow::Owned(id)))
            }
        }

        $crate::__json_schema!($name, $crate::ident::string_schema(concat!($($doc, "\n"),*)));
    };
}
