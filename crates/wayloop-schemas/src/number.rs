//! Numbers of the contracts, read by value (plan of SPEC-0001, Numbers; decision of the
//! maintainer, 2026-11-20).
//!
//! An integer is a finite JSON number without a fraction, whatever its text: `4364.0` is the
//! integer `4364`, as JSON Schema and the canonical JSON of RFC 8785 read it. Every integer of a
//! contract lies within plus or minus [`SAFE_INTEGER`], the range in which an IEEE 754 double
//! holds every integer exactly (RFC 7493, I-JSON). The interpreter of the core checks documents
//! with these functions, and the number types of this crate read with them, so that a document
//! the interpreter accepts always reads into its type (ADR 0030 G1).

use serde_json::Value;

/// The largest magnitude of an integer, 2^53 - 1.
pub const SAFE_INTEGER: i64 = 9_007_199_254_740_991;

/// Whether `n` is within plus or minus [`SAFE_INTEGER`].
#[must_use]
pub fn is_safe(n: i128) -> bool {
    n.unsigned_abs() <= SAFE_INTEGER.unsigned_abs().into()
}

/// The integer value of `value`: a JSON number without a fraction. A number beyond the range
/// of `i128` saturates, which keeps every comparison with an `i64` bound exact.
#[must_use]
pub fn integer(value: &Value) -> Option<i128> {
    let number = value.as_number()?;
    if let Some(i) = number.as_i64() {
        return Some(i.into());
    }
    if let Some(u) = number.as_u64() {
        return Some(u.into());
    }
    let float = number.as_f64()?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value has no fraction, and a cast from a float saturates"
    )]
    let whole = float.trunc() as i128;
    (float.is_finite() && float.trunc().to_bits() == float.to_bits()).then_some(whole)
}

/// Whether `text` is one or more ASCII digits.
#[must_use]
pub fn all_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `text` is a number from 1 written without a leading zero, `[1-9][0-9]*`: the number
/// of a requirement, a criterion, a hand-over or an item of a checklist.
#[must_use]
pub fn is_counter(text: &str) -> bool {
    all_digits(text) && !text.starts_with('0')
}

/// Whether `text` is the sequence of an identifier, `[0-9]{4}|[1-9][0-9]{4,}`: four digits, or
/// five or more without a leading zero (SPEC-0001, Identifiers).
#[must_use]
pub fn is_sequence(text: &str) -> bool {
    all_digits(text) && text.len() >= 4 && (text.len() == 4 || !text.starts_with('0'))
}

#[cfg(test)]
mod tests {
    use super::{SAFE_INTEGER, integer, is_counter, is_safe, is_sequence};
    use serde_json::json;

    #[test]
    fn counters_and_sequences_are_written_in_one_form() {
        for (text, counter, sequence) in [
            ("1", true, false),
            ("10", true, false),
            ("0", false, false),
            ("01", false, false),
            ("", false, false),
            ("1a", false, false),
            ("0001", false, true),
            ("1234", true, true),
            ("12345", true, true),
            ("01234", false, false),
        ] {
            assert_eq!(is_counter(text), counter, "{text}");
            assert_eq!(is_sequence(text), sequence, "{text}");
        }
    }

    #[test]
    fn an_integer_is_read_by_value() {
        assert_eq!(integer(&json!(4364)), Some(4364));
        assert_eq!(integer(&json!(4364.0)), Some(4364));
        assert_eq!(integer(&json!(-7)), Some(-7));
        assert_eq!(integer(&json!(u64::MAX)), Some(u64::MAX.into()));
        assert_eq!(integer(&json!(1.5)), None);
        assert_eq!(integer(&json!("1")), None);
        assert_eq!(integer(&json!(1e300)).map(|n| n > 0), Some(true));
    }

    #[test]
    fn the_safe_range_is_plus_or_minus_two_to_the_53_minus_one() {
        assert!(is_safe(SAFE_INTEGER.into()));
        assert!(is_safe((-SAFE_INTEGER).into()));
        assert!(!is_safe(i128::from(SAFE_INTEGER) + 1));
        assert!(!is_safe(-i128::from(SAFE_INTEGER) - 1));
    }
}
