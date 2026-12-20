//! The part of the envelope the core computes (ADR 0009 C1, SPEC-0001 plan D6): the hash of the
//! input and the meta of a result.
//!
//! The envelope types are contract types of `wayloop-schemas`, re-exported at the root of the
//! crate; `Envelope<D>` is generic over the data of one command (ADR 0030 G1). The entry point
//! of ADR 0028 fills them with these functions; no channel computes the hash or the versions
//! itself.

use core::num::NonZeroU32;

use serde_json::Value;
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::{DefaultApplied, Envelope, Meta};

use crate::VERSION;
use crate::canonical::canonical_json_without_null_members;
use crate::sha256::sha256;

/// `meta.input_hash` of `input`: the SHA-256 of the canonical JSON (RFC 8785) of the input
/// without its members set to null, in lower-case hexadecimal (ADR 0009 C1, SPEC-0004 R11). A
/// member set to null is not given (C2), so it does not change the hash; an element of an
/// array is a value, kept even when null. The same input gives the same hash whatever the
/// order of its keys.
#[must_use]
pub fn input_hash(input: &Value) -> Sha256 {
    Sha256::from_digest(&sha256(
        canonical_json_without_null_members(input).as_bytes(),
    ))
}

/// `value` without the members of objects set to null, at any depth; elements of arrays are
/// kept. The recursion follows the value: call it only on a value whose depth is bounded, such
/// as an input that passed the bounds of the entry point (at most
/// [`MAX_INPUT_NESTING`](crate::command::bounds::MAX_INPUT_NESTING) levels, #416).
pub(crate) fn without_nulls(value: &Value) -> Value {
    match value {
        Value::Object(members) => Value::Object(
            members
                .iter()
                .filter(|(_, member)| !member.is_null())
                .map(|(key, member)| (key.clone(), without_nulls(member)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_nulls).collect()),
        other => other.clone(),
    }
}

/// The meta of a result of this engine for version `command_version` of a command on `input`,
/// with the defaults applied in order. It holds no clock time, host name or absolute path
/// (SPEC-0004 R15).
#[must_use]
pub fn meta(
    command_version: NonZeroU32,
    input: &Value,
    dry_run: bool,
    defaults_applied: Vec<DefaultApplied>,
) -> Meta {
    Meta::new(
        VERSION,
        command_version,
        input_hash(input),
        dry_run,
        defaults_applied,
    )
}

/// The meta of a result for an input that has no canonical JSON, because its bytes are not
/// JSON or no input was received: `input_hash` is the SHA-256 of the bytes received.
#[must_use]
pub fn meta_of_bytes(
    command_version: NonZeroU32,
    bytes: &[u8],
    dry_run: bool,
    defaults_applied: Vec<DefaultApplied>,
) -> Meta {
    Meta::new(
        VERSION,
        command_version,
        Sha256::from_digest(&sha256(bytes)),
        dry_run,
        defaults_applied,
    )
}

/// The JSON text of `envelope`, on one line, with the members in the order of ADR 0009 C1 and
/// C3: the text every channel that writes text prints, byte for byte (ADR 0028).
///
/// # Errors
///
/// The error of `serde_json` if the envelope cannot be written, which its types do not allow.
pub fn envelope_json<D: serde::Serialize>(
    envelope: &Envelope<D>,
) -> Result<String, serde_json::Error> {
    serde_json::to_string(envelope)
}

#[cfg(test)]
mod tests {
    use super::{input_hash, meta, meta_of_bytes};
    use crate::VERSION;
    use crate::canonical::canonical_json;
    use crate::test_support::SplitMix64;
    use core::fmt::Write;
    use core::num::NonZeroU32;
    use serde_json::{Map, Value, json};
    use sha2::{Digest, Sha256};

    #[test]
    fn the_hash_of_the_empty_object_is_the_sha256_of_its_two_bytes() {
        // SHA-256 of "{}", computed with the hashing crate used in tests only.
        let expected = Sha256::digest(b"{}");
        assert_eq!(
            input_hash(&json!({})).as_str(),
            expected.iter().fold(String::new(), |mut text, byte| {
                write!(text, "{byte:02x}").unwrap();
                text
            })
        );
        assert_eq!(
            input_hash(&json!({})).as_str(),
            "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
        );
    }

    #[test]
    fn white_space_and_key_order_of_the_text_do_not_change_the_hash() {
        let one: Value = serde_json::from_str(
            r#"{ "issue": 253, "labels": ["core", "contract"], "a": {"y": 1.0, "x": null} }"#,
        )
        .unwrap();
        let two: Value = serde_json::from_str(
            r#"{"a":{"x":null,"y":1},"labels":["core","contract"],"issue":253}"#,
        )
        .unwrap();
        assert_eq!(input_hash(&one), input_hash(&two));
        let other: Value = serde_json::from_str(
            r#"{"a":{"x":null,"y":1},"labels":["contract","core"],"issue":253}"#,
        )
        .unwrap();
        assert_ne!(input_hash(&one), input_hash(&other), "array order counts");
    }

    const KEYS: [&str; 8] = [
        "a",
        "B",
        "\u{e9}",
        "\u{20ac}",
        "\u{1f600}",
        "\u{fb33}",
        "1",
        "id",
    ];

    fn value(random: &mut SplitMix64, depth: u32) -> Value {
        match random.below(if depth == 0 { 4 } else { 6 }) {
            0 => Value::Null,
            1 => json!(random.next().is_multiple_of(2)),
            2 => json!(f64::from(u32::try_from(random.next() % 100_000).unwrap()) / 8.0),
            3 => json!(KEYS[random.below(8)]),
            4 => (0..random.below(4))
                .map(|_| value(random, depth - 1))
                .collect(),
            _ => {
                let mut map = Map::new();
                for _ in 0..random.below(5) {
                    map.insert(KEYS[random.below(8)].into(), value(random, depth - 1));
                }
                Value::Object(map)
            }
        }
    }

    /// The JSON text of `value` with the members of every object in a random order and random
    /// spaces, as another channel might send it.
    fn shuffled_text(value: &Value, random: &mut SplitMix64) -> String {
        match value {
            Value::Object(map) => {
                let mut members: Vec<(&String, &Value)> = map.iter().collect();
                for i in (1..members.len()).rev() {
                    members.swap(i, random.below(u64::try_from(i + 1).unwrap()));
                }
                let members: Vec<String> = members
                    .into_iter()
                    .map(|(key, item)| {
                        format!(
                            "{} : {}",
                            serde_json::to_string(key).unwrap(),
                            shuffled_text(item, random)
                        )
                    })
                    .collect();
                format!("{{ {} }}", members.join(" , "))
            }
            Value::Array(items) => {
                let items: Vec<String> = items
                    .iter()
                    .map(|item| shuffled_text(item, random))
                    .collect();
                format!("[{}]", items.join(", "))
            }
            other => other.to_string(),
        }
    }

    #[test]
    fn the_same_input_with_keys_in_any_order_gives_one_hash() {
        // SPEC-0004 AC7, on this platform: the hash depends on the value, not on its text.
        let mut random = SplitMix64(0x0253_0253_0253_0253);
        for _ in 0..500 {
            let original = value(&mut random, 4);
            let text = shuffled_text(&original, &mut random);
            let parsed: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(parsed, original, "{text}");
            assert_eq!(input_hash(&parsed), input_hash(&original), "{text}");
            // The canonical form is a fixed point: read back, it gives itself. (It may read
            // back as another Value: 4364.0 is written 4364, as RFC 8785 writes every double.)
            let canonical = canonical_json(&original);
            let read_back: Value = serde_json::from_str(&canonical).unwrap();
            assert_eq!(canonical_json(&read_back), canonical);
        }
    }

    #[test]
    fn the_text_hashed_leaves_out_the_members_set_to_null_as_without_nulls_does() {
        // #416: the hash is written without building the value without nulls and without
        // recursion; it equals the canonical JSON of that value.
        use crate::canonical::canonical_json_without_null_members;
        let mut random = SplitMix64(0x0416_0416_0416_0416);
        for _ in 0..500 {
            let original = value(&mut random, 4);
            assert_eq!(
                canonical_json_without_null_members(&original),
                canonical_json(&super::without_nulls(&original)),
                "{original}"
            );
        }
    }

    #[test]
    fn members_set_to_null_do_not_change_the_hash_but_null_elements_do() {
        // ADR 0009 C2, SPEC-0004 R11: a member set to null is not given.
        let plain = json!({"documents": [{"a": 1, "b": [null, {"c": 2}]}]});
        let with_nulls = json!({"documents": [{"a": 1, "z": null, "b": [null, {"c": 2, "d": null}]}], "e": null});
        assert_eq!(input_hash(&plain), input_hash(&with_nulls));
        let fewer_elements = json!({"documents": [{"a": 1, "b": [{"c": 2}]}]});
        assert_ne!(input_hash(&plain), input_hash(&fewer_elements));
        assert_eq!(
            input_hash(&json!({"a": null})).as_str(),
            input_hash(&json!({})).as_str()
        );
    }

    #[test]
    fn the_text_of_an_envelope_is_its_json_on_one_line() {
        use wayloop_schemas::{Diagnostics, Envelope, Outcome};
        let envelope = Envelope::new(
            "validate",
            Outcome::success(json!({"documents": []})).unwrap(),
            Diagnostics::default(),
            meta(NonZeroU32::MIN, &json!({}), false, vec![]),
        );
        let text = super::envelope_json(&envelope).unwrap();
        assert_eq!(text, serde_json::to_string(&envelope).unwrap());
        assert!(text.starts_with(r#"{"command":"validate","data":{"documents":[]},"#));
        assert!(!text.contains('\n'));
    }

    #[test]
    fn the_meta_of_bytes_hashes_the_bytes_received() {
        let meta = meta_of_bytes(NonZeroU32::MIN, b"{", false, vec![]);
        let digest: [u8; 32] = Sha256::digest(b"{").into();
        assert_eq!(
            meta.input_hash(),
            &wayloop_schemas::hash::Sha256::from_digest(&digest)
        );
        assert_eq!(meta.engine_version(), VERSION);
        assert!(!meta.dry_run());
        assert_eq!(meta.defaults_applied(), []);
    }

    #[test]
    fn meta_carries_the_engine_version_and_the_input_hash() {
        let input = json!({"documents": []});
        let meta = meta(NonZeroU32::MIN, &input, true, vec![]);
        assert_eq!(meta.engine_version(), VERSION);
        assert_eq!(meta.command_version(), NonZeroU32::MIN);
        assert_eq!(meta.input_hash(), &input_hash(&input));
        assert!(meta.dry_run());
        assert_eq!(meta.defaults_applied(), []);
    }
}
