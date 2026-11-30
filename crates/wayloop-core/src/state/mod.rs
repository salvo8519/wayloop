//! The state machine of SPEC-0002 as data: the transition table of the slice and what its rows
//! name (task T14, plan rules 1, 2, 4 and 10, Table).
//!
//! - [`transitions`]: the one constant table [`transitions::TRANSITIONS`], one row per
//!   transition of the tables Issue transitions, Session transitions and Gate transitions, with
//!   its identifier, source states, input, selectors, guards, target with its effects, and the
//!   events it records with its chained rows (R54). The project transitions P1 to P17 are
//!   outside the slice until R45 to R48 are built, and the retired row I40 is absent; both are
//!   named in [`transitions::ABSENT`].
//! - [`guards`]: every guard of a row, each with exactly one code of the table Errors, and the
//!   named rules that produce the other codes of that table (R55).
//! - [`selectors`]: the conditions that choose between rows of one source state and input,
//!   without a code (R55).
//! - [`conditions`]: the named conditions of section Named conditions, each defined once, with
//!   the places that cite it outside the rows.
//! - [`codes`]: the codes of the guards and rules that no other module of the contracts
//!   declares, as constants of [`Code`](crate::Code).
//! - [`checklist`]: the map of the cycle phases and the table Evidence kinds of section
//!   Checklists.
//! - [`profiles`]: the table Profiles of section Autonomy profiles, from which the effective set
//!   of person gates of R60 is read.
//!
//! The predicates of the guards, selectors and conditions, on the views of an issue and of an
//! input, come with task T15; `decide` reads the table and never encodes a transition in a match
//! of its own (plan rule 1). The test `tests/state_table.rs` keeps the table equal to the copy
//! of the specification in `tests/state_table.txt`, and `tests/process/test_state_table.py`
//! keeps that copy equal to `spec.md` (AC54, AC55): a test of the core reads no file outside its
//! crate.

// Plan rule 2: a new state, input or event kind fails to compile until every match names it.
#![deny(clippy::wildcard_enum_match_arm)]

pub mod checklist;
pub mod codes;
pub mod conditions;
pub mod guards;
pub mod profiles;
pub mod selectors;
pub mod transitions;

/// A closed set of names of the state machine, each with its spelling in the specification:
/// the enum, `ALL` in the order of declaration, `id()`, and `Display` as the spelling. The one
/// pattern of the identifiers of this module (ADR 0030).
macro_rules! named {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $( $(#[$doc:meta])* $variant:ident = $id:literal, )+
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            $( $(#[$doc])* $variant, )+
        }

        impl $name {
            /// Every value, in the order of declaration.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The spelling of the value in the specification.
            #[must_use]
            pub const fn id(self) -> &'static str {
                match self {
                    $( Self::$variant => $id, )+
                }
            }
        }

        impl ::core::fmt::Display for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.write_str(self.id())
            }
        }
    };
}

pub(crate) use named;
