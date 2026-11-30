//! The SHA-256 digests of the contracts: one general type, [`Sha256`], and the types that wrap
//! it where the meaning of a digest differs, so that one cannot be passed for another
//! (SPEC-0003, Contracts of the ledger; plan of SPEC-0002, rule 5).
//!
//! - [`Sha256`]: any digest of the contracts, among them `meta.input_hash` of the envelope, the
//!   `hash` and `prev_hash` of an event and the `sha256` of a stored file.
//! - [`Revision`]: the hash of the last event a sender read.
//! - [`DispatchRef`]: the hash of a `step_started` event, which a result answers.
//! - [`GateRef`]: the hash of a `gate_opened` event, which names a gate.
//! - [`WaiverRef`]: the hash of a `gate_waived` event, which names a waiver.
//!
//! The four wrappers do not convert into each other, nor from a [`Sha256`] without
//! [`new`](Revision::new):
//!
//! ```compile_fail,E0308
//! use wayloop_schemas::hash::{DispatchRef, Revision, Sha256};
//! let revision = Revision::new(Sha256::from_digest(&[0; 32]));
//! let dispatch: DispatchRef = revision;
//! ```
//!
//! ```compile_fail,E0308
//! use wayloop_schemas::hash::{GateRef, DispatchRef, Sha256};
//! let dispatch = DispatchRef::new(Sha256::from_digest(&[0; 32]));
//! let gate: GateRef = dispatch;
//! ```
//!
//! ```compile_fail,E0308
//! use wayloop_schemas::hash::{GateRef, Revision, Sha256};
//! let gate = GateRef::new(Sha256::from_digest(&[0; 32]));
//! let revision: Revision = gate;
//! ```
//!
//! ```compile_fail,E0308
//! use wayloop_schemas::hash::{GateRef, Sha256, WaiverRef};
//! let waiver = WaiverRef::new(Sha256::from_digest(&[0; 32]));
//! let gate: GateRef = waiver;
//! ```
//!
//! ```compile_fail,E0308
//! use wayloop_schemas::hash::{Revision, Sha256};
//! let revision: Revision = Sha256::from_digest(&[0; 32]);
//! ```
//!
//! Each is written as its 64 lower-case hexadecimal digits, in the named format `sha256`.
//! Reading checks the form: a digest is compared as text, byte for byte, so a value in another
//! case would never match the event it names.
//!
//! [`CommitSha`] is the full name of a git commit, a digest of git rather than of the contracts:
//! 40 lower-case hexadecimal digits, or 64 in a repository whose objects are named by SHA-256,
//! in the named format `commit-sha`. Reading checks its form too, since heads are compared as
//! text (SPEC-0002, Named conditions).

use serde_json::Value;

use crate::Format;
use crate::contract::rules::formatted;

/// Why a value is not read as a digest: the message of every digest type of this module.
const EXPECTED_SHA256: &str = "expected a SHA-256 digest, 64 lower-case hexadecimal digits";

/// Whether `byte` is a lower-case hexadecimal digit, `0` to `9` or `a` to `f`: the digits of
/// every hash of the contracts.
#[must_use]
pub const fn is_lower_hex(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'a'..=b'f')
}

/// The doc comment of [`Sha256`], the description of its schema.
macro_rules! sha256_doc {
    () => {
        "A SHA-256 digest, written as 64 lower-case hexadecimal digits."
    };
}

#[doc = sha256_doc!()]
///
/// The general type of every digest of the contracts; the wrappers of this module give a
/// digest its meaning where one could be passed for another.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Sha256(String);

impl Sha256 {
    /// Length of the SHA-256 digest a hash is written from, in bytes. The SHA-256 of the core
    /// returns a digest of this length.
    pub const DIGEST_LEN: usize = 32;

    /// Length of the text of a hash: two hexadecimal digits for each byte of the digest.
    pub const TEXT_LEN: usize = 2 * Self::DIGEST_LEN;

    /// The hash written from the bytes of its digest.
    #[must_use]
    pub fn from_digest(digest: &[u8; Self::DIGEST_LEN]) -> Self {
        let mut text = String::with_capacity(Self::TEXT_LEN);
        for byte in digest {
            for nibble in [byte >> 4, byte & 0x0f] {
                // A nibble is below 16, so it always has a digit, in lower case.
                text.extend(char::from_digit(u32::from(nibble), 16));
            }
        }
        Self(text)
    }

    /// Whether `text` is two lower-case hexadecimal digits for each of the
    /// [`DIGEST_LEN`](Self::DIGEST_LEN) bytes of a digest: the check of the format `sha256`.
    #[must_use]
    pub fn accepts(text: &str) -> bool {
        text.len() == Self::TEXT_LEN && text.bytes().all(is_lower_hex)
    }
}

crate::__checked_text!(Sha256, EXPECTED_SHA256);

/// A digest wrapped by a meaning is written as its digits.
impl crate::value::Plain for Sha256 {
    fn plain(&self) -> Value {
        Value::String(self.0.clone())
    }
}

crate::__inline_schema!(Sha256, formatted(Format::Sha256, sha256_doc!()));

/// A digest with one meaning, from its doc comment: a newtype of [`Sha256`] that converts into
/// no other, read and written as its digits, with an inlined schema in the format `sha256`
/// whose description is the doc comment.
macro_rules! named_sha256 {
    (
        $(#[doc = $doc:literal])*
        pub struct $name:ident;
    ) => {
        $(#[doc = $doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(Sha256);

        impl $name {
            /// The digest `hash`, given this meaning.
            #[must_use]
            pub const fn new(hash: Sha256) -> Self {
                Self(hash)
            }

            /// The digest.
            #[must_use]
            pub const fn sha256(&self) -> &Sha256 {
                &self.0
            }

            /// The lower-case hexadecimal digits of the digest.
            #[must_use]
            pub fn as_str(&self) -> &str {
                self.0.as_str()
            }
        }

        crate::__value_traits!($name, Sha256::read, EXPECTED_SHA256);

        crate::__inline_schema!(
            $name,
            formatted(Format::Sha256, concat!($($doc, "\n"),*))
        );
    };
}

/// The doc comment of [`CommitSha`], the description of its schema.
macro_rules! commit_sha_doc {
    () => {
        "The full name of a git commit: 40 lower-case hexadecimal digits, or 64 in a repository \
         whose objects are named by SHA-256."
    };
}

#[doc = commit_sha_doc!()]
///
/// Never abbreviated: two heads are the same commit when their texts are equal.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CommitSha(String);

impl CommitSha {
    /// Length of the name of a commit in a repository of the SHA-1 object format.
    pub const SHA1_LEN: usize = 40;
    /// Length of the name of a commit in a repository of the SHA-256 object format.
    pub const SHA256_LEN: usize = Sha256::TEXT_LEN;

    /// Whether `text` is the full name of a commit: [`SHA1_LEN`](Self::SHA1_LEN) or
    /// [`SHA256_LEN`](Self::SHA256_LEN) lower-case hexadecimal digits; the check of the format
    /// `commit-sha`.
    #[must_use]
    pub fn accepts(text: &str) -> bool {
        matches!(text.len(), Self::SHA1_LEN | Self::SHA256_LEN) && text.bytes().all(is_lower_hex)
    }
}

crate::__checked_text!(
    CommitSha,
    "expected the full name of a git commit, 40 or 64 lower-case hexadecimal digits"
);

crate::__inline_schema!(CommitSha, formatted(Format::CommitSha, commit_sha_doc!()));

named_sha256! {
    /// A revision: the hash of the last event a sender read, 64 lower-case hexadecimal digits
    /// (SPEC-0002, Revisions).
    pub struct Revision;
}

named_sha256! {
    /// A dispatch: the hash of its `step_started` event, 64 lower-case hexadecimal digits; a
    /// result names the dispatch it answers (SPEC-0002 R21).
    pub struct DispatchRef;
}

named_sha256! {
    /// A gate: the hash of its `gate_opened` event, 64 lower-case hexadecimal digits
    /// (SPEC-0002, Gates and approval states).
    pub struct GateRef;
}

named_sha256! {
    /// A waiver: the hash of its `gate_waived` event, 64 lower-case hexadecimal digits; a
    /// transition of a person that the engine takes under a waiver names it (SPEC-0002 R17;
    /// ADR 0032 D6).
    pub struct WaiverRef;
}

#[cfg(test)]
mod tests {
    use super::{CommitSha, DispatchRef, GateRef, Revision, Sha256, WaiverRef, is_lower_hex};
    use schemars::JsonSchema;
    use serde_json::json;

    const DIGITS: &str = "abababababababababababababababababababababababababababababababab";

    #[test]
    fn a_digest_is_written_and_read_as_its_lower_case_digits() {
        let hash = Sha256::from_digest(&[0xab; 32]);
        assert_eq!(hash.as_str(), DIGITS);
        assert_eq!(hash.to_string(), DIGITS);
        assert_eq!(serde_json::to_value(&hash).unwrap(), json!(DIGITS));
        let read: Sha256 = serde_json::from_value(json!(DIGITS)).unwrap();
        assert_eq!(read, hash);
        assert_eq!(Sha256::parse(DIGITS), Some(hash));
        let upper = DIGITS.to_uppercase();
        let short = "ab".repeat(31);
        let long = format!("{DIGITS}a");
        let other = format!("{}ag", "ab".repeat(31));
        for wrong in [
            upper.as_str(),
            short.as_str(),
            long.as_str(),
            other.as_str(),
            "",
        ] {
            assert!(
                serde_json::from_value::<Sha256>(json!(wrong)).is_err(),
                "{wrong}"
            );
            assert_eq!(Sha256::parse(wrong), None, "{wrong}");
        }
        assert!(serde_json::from_value::<Sha256>(json!(1)).is_err());
    }

    #[test]
    fn a_lower_hex_digit_is_0_to_9_or_a_to_f() {
        let accepted: Vec<u8> = (0..=u8::MAX).filter(|b| is_lower_hex(*b)).collect();
        assert_eq!(accepted, b"0123456789abcdef");
    }

    #[test]
    fn each_meaning_wraps_the_digest_and_reads_only_a_digest() {
        let hash = Sha256::from_digest(&[0xab; 32]);
        let revision = Revision::new(hash.clone());
        let dispatch = DispatchRef::new(hash.clone());
        let gate = GateRef::new(hash.clone());
        let waiver = WaiverRef::new(hash.clone());
        assert_eq!(
            (
                revision.sha256(),
                dispatch.sha256(),
                gate.sha256(),
                waiver.sha256()
            ),
            (&hash, &hash, &hash, &hash)
        );
        assert_eq!(
            (
                revision.as_str(),
                dispatch.as_str(),
                gate.as_str(),
                waiver.as_str()
            ),
            (DIGITS, DIGITS, DIGITS, DIGITS)
        );
        assert_eq!(gate.to_string(), DIGITS);
        for written in [
            serde_json::to_value(&revision).unwrap(),
            serde_json::to_value(&dispatch).unwrap(),
            serde_json::to_value(&gate).unwrap(),
            serde_json::to_value(&waiver).unwrap(),
        ] {
            assert_eq!(written, json!(DIGITS));
        }
        assert_eq!(
            serde_json::from_value::<DispatchRef>(json!(DIGITS)).unwrap(),
            dispatch
        );
        assert!(serde_json::from_value::<Revision>(json!("ab")).is_err());
        assert!(serde_json::from_value::<GateRef>(json!(DIGITS.to_uppercase())).is_err());
        assert!(serde_json::from_value::<WaiverRef>(json!(DIGITS.to_uppercase())).is_err());
    }

    #[test]
    fn each_digest_has_the_format_sha256_and_its_own_meaning() {
        let mut generator = schemars::SchemaGenerator::default();
        let schemas = [
            Sha256::json_schema(&mut generator).to_value(),
            Revision::json_schema(&mut generator).to_value(),
            DispatchRef::json_schema(&mut generator).to_value(),
            GateRef::json_schema(&mut generator).to_value(),
            WaiverRef::json_schema(&mut generator).to_value(),
        ];
        assert!(
            Sha256::inline_schema()
                && Revision::inline_schema()
                && DispatchRef::inline_schema()
                && GateRef::inline_schema()
                && WaiverRef::inline_schema()
        );
        for schema in &schemas {
            assert_eq!(
                (schema["type"].clone(), schema["format"].clone()),
                (json!("string"), json!("sha256"))
            );
        }
        for (schema, meaning) in schemas[1..].iter().zip([
            "last event a sender read",
            "step_started",
            "gate_opened",
            "gate_waived",
        ]) {
            let description = schema["description"].as_str().unwrap();
            assert!(description.contains(meaning), "{description}");
        }
    }

    #[test]
    fn a_commit_is_named_by_40_or_64_lower_case_digits() {
        let sha1 = "3f1c2a9b7d4e5f60718293a4b5c6d7e8f9012345";
        for accepted in [sha1, DIGITS] {
            let read: CommitSha = serde_json::from_value(json!(accepted)).unwrap();
            assert_eq!(read.as_str(), accepted);
            assert_eq!(serde_json::to_value(&read).unwrap(), json!(accepted));
            assert_eq!(CommitSha::parse(accepted), Some(read));
        }
        let upper = sha1.to_uppercase();
        let short = "3f1c2a9";
        let between = format!("{sha1}0");
        for refused in [
            upper.as_str(),
            short,
            between.as_str(),
            "",
            "g".repeat(40).as_str(),
        ] {
            assert!(
                serde_json::from_value::<CommitSha>(json!(refused)).is_err(),
                "{refused}"
            );
        }
        let mut generator = schemars::SchemaGenerator::default();
        let schema = CommitSha::json_schema(&mut generator).to_value();
        assert_eq!(
            (
                schema["format"].clone(),
                schema["minLength"].clone(),
                schema["maxLength"].clone()
            ),
            (json!("commit-sha"), json!(40), json!(64))
        );
        assert!(CommitSha::inline_schema());
    }
}
