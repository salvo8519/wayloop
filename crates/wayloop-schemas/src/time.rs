//! Times of the contracts: the one type [`Timestamp`] of the ledger, and the checks of the date
//! and time forms that the named formats `date`, `utc-date-time` and `timestamp` use.
//!
//! The checks live here, in the pure crate of the contract types, so that the format checker of
//! the core and the reading of [`Timestamp`] apply one rule (ADR 0030 G1), as the core checks
//! the format `json-pointer` with [`Pointer::parse`](crate::Pointer::parse). They read the
//! text once, on ASCII bytes, without a regular expression.

use crate::Format;

/// Whether a time may carry a fraction of a second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fraction {
    /// Seconds with a fraction of 1 to 9 digits, or without: the format `utc-date-time`.
    Allowed,
    /// Whole seconds only: the format `timestamp`.
    Refused,
}

/// The value of the ASCII digits of `bytes`; `None` when one is not a digit or the value
/// does not fit.
fn digits(bytes: &[u8]) -> Option<u32> {
    bytes.iter().try_fold(0_u32, |value, &b| {
        if b.is_ascii_digit() {
            value.checked_mul(10)?.checked_add(u32::from(b - b'0'))
        } else {
            None
        }
    })
}

/// Whether `bytes` is `YYYY-MM-DD`, a day of the Gregorian calendar (RFC 3339 `full-date`).
#[must_use]
pub fn is_date(bytes: &[u8]) -> bool {
    let [y0, y1, y2, y3, b'-', m0, m1, b'-', d0, d1] = bytes else {
        return false;
    };
    let (Some(year), Some(month), Some(day)) = (
        digits(&[*y0, *y1, *y2, *y3]),
        digits(&[*m0, *m1]),
        digits(&[*d0, *d1]),
    ) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=last).contains(&day)
}

/// Whether `bytes` is `YYYY-MM-DDThh:mm:ssZ`, a day of the Gregorian calendar with hours 00 to
/// 23, minutes and seconds 00 to 59, upper-case `T` and `Z`; with `fraction`
/// [`Fraction::Allowed`], also `YYYY-MM-DDThh:mm:ss.fZ` with 1 to 9 digits of fraction.
#[must_use]
pub fn is_utc_date_time(bytes: &[u8], fraction: Fraction) -> bool {
    let Some((date, rest)) = bytes.split_at_checked(10) else {
        return false;
    };
    let [b'T', h0, h1, b':', n0, n1, b':', s0, s1, tail @ ..] = rest else {
        return false;
    };
    let (Some(hour), Some(minute), Some(second)) = (
        digits(&[*h0, *h1]),
        digits(&[*n0, *n1]),
        digits(&[*s0, *s1]),
    ) else {
        return false;
    };
    let tail_ok = match tail {
        [b'Z'] => true,
        [b'.', digits @ .., b'Z'] => {
            fraction == Fraction::Allowed
                && (1..=9).contains(&digits.len())
                && digits.iter().all(u8::is_ascii_digit)
        }
        _ => false,
    };
    is_date(date) && hour < 24 && minute < 60 && second < 60 && tail_ok
}

/// The doc comment of [`Timestamp`], the description of its schema.
macro_rules! timestamp_doc {
    () => {
        "A time in UTC in whole seconds, `YYYY-MM-DDTHH:MM:SSZ`, for example \
         `2027-01-15T17:42:00Z`: the one form of every time of the ledger (SPEC-0002, Time; \
         SPEC-0003, Contracts of the ledger). A fraction of a second and an offset other than \
         `Z` are refused."
    };
}

#[doc = timestamp_doc!()]
///
/// Unlike the other value forms, reading checks the form, so that no time with a fraction of
/// a second or another offset enters the core, whatever the path it comes by (SPEC-0002 R59).
/// The text has one spelling per instant, so two times compare in time order as their texts.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(String);

impl Timestamp {
    /// Whether `text` is in the form of a timestamp: the check of the format `timestamp`.
    #[must_use]
    pub fn accepts(text: &str) -> bool {
        is_utc_date_time(text.as_bytes(), Fraction::Refused)
    }
}

crate::__checked_text!(
    Timestamp,
    "expected a time in UTC in whole seconds, YYYY-MM-DDTHH:MM:SSZ"
);

crate::__inline_schema!(
    Timestamp,
    crate::contract::rules::formatted(Format::Timestamp, timestamp_doc!())
);

#[cfg(test)]
mod tests {
    use super::{Fraction, Timestamp, is_date, is_utc_date_time};
    use schemars::JsonSchema;
    use serde_json::json;

    #[test]
    fn a_timestamp_is_read_only_in_whole_seconds_of_utc() {
        let read: Timestamp = serde_json::from_value(json!("2027-01-15T17:42:00Z")).unwrap();
        assert_eq!(read.as_str(), "2027-01-15T17:42:00Z");
        assert_eq!(read.to_string(), "2027-01-15T17:42:00Z");
        assert_eq!(
            serde_json::to_value(&read).unwrap(),
            json!("2027-01-15T17:42:00Z")
        );
        assert_eq!(Timestamp::parse("2027-01-15T17:42:00Z"), Some(read));
        for refused in [
            // A fraction of a second, of any length.
            json!("2027-01-15T17:42:00.5Z"),
            json!("2027-01-15T17:42:00.000Z"),
            // No `Z`, or another offset.
            json!("2027-01-15T17:42:00"),
            json!("2027-01-15T17:42:00+00:00"),
            json!("2027-01-15T17:42:00z"),
            // Out of the calendar or the clock, or not a time.
            json!("2027-02-29T00:00:00Z"),
            json!("2027-01-15T24:00:00Z"),
            json!("2027-01-15"),
            json!(""),
            json!(1_700_000_000),
            json!(null),
        ] {
            assert!(
                serde_json::from_value::<Timestamp>(refused.clone()).is_err(),
                "{refused}"
            );
        }
        assert_eq!(Timestamp::parse("2027-01-15T17:42:00.5Z"), None);
    }

    #[test]
    fn two_timestamps_compare_in_time_order() {
        let earlier = Timestamp::parse("2026-12-31T23:59:59Z").unwrap();
        let later = Timestamp::parse("2027-01-01T00:00:00Z").unwrap();
        assert!(earlier < later);
    }

    #[test]
    fn the_schema_of_a_timestamp_names_its_format_and_is_inlined() {
        assert!(Timestamp::inline_schema());
        let mut generator = schemars::SchemaGenerator::default();
        let schema = Timestamp::json_schema(&mut generator).to_value();
        assert_eq!(
            (schema["type"].clone(), schema["format"].clone()),
            (json!("string"), json!("timestamp"))
        );
        assert!(
            schema["description"]
                .as_str()
                .unwrap()
                .contains("whole seconds")
        );
    }

    #[test]
    fn a_fraction_is_accepted_only_where_it_is_allowed() {
        let with = b"2026-11-20T23:59:59.123456789Z";
        assert!(is_utc_date_time(with, Fraction::Allowed));
        assert!(!is_utc_date_time(with, Fraction::Refused));
        assert!(!is_utc_date_time(
            b"2026-11-20T23:59:59.1234567890Z",
            Fraction::Allowed
        ));
        assert!(!is_utc_date_time(
            b"2026-11-20T23:59:59.Z",
            Fraction::Allowed
        ));
        for whole in [Fraction::Allowed, Fraction::Refused] {
            assert!(is_utc_date_time(b"2026-11-20T23:59:59Z", whole));
        }
        assert!(is_date(b"2024-02-29") && !is_date(b"1900-02-29") && is_date(b"2000-02-29"));
    }
}
