//! The tests of the addition of minutes to an instant (task T6a, decision 8 of the review).

use wayloop_schemas::time::Timestamp;

use super::plus_minutes;

fn t(text: &str) -> Timestamp {
    Timestamp::parse(text).unwrap()
}

fn plus(text: &str, minutes: u64) -> Option<String> {
    plus_minutes(&t(text), minutes).map(|t| t.as_str().to_owned())
}

#[test]
fn minutes_carry_over_hours_days_months_and_years() {
    assert_eq!(
        plus("2027-01-15T10:00:00Z", 120).as_deref(),
        Some("2027-01-15T12:00:00Z")
    );
    assert_eq!(
        plus("2027-01-15T23:30:15Z", 45).as_deref(),
        Some("2027-01-16T00:15:15Z")
    );
    assert_eq!(
        plus("2027-01-31T23:59:00Z", 1).as_deref(),
        Some("2027-02-01T00:00:00Z")
    );
    assert_eq!(
        plus("2027-12-31T23:00:00Z", 60).as_deref(),
        Some("2028-01-01T00:00:00Z")
    );
    assert_eq!(
        plus("2027-01-15T10:00:00Z", 0).as_deref(),
        Some("2027-01-15T10:00:00Z")
    );
}

#[test]
fn leap_years_follow_the_gregorian_calendar() {
    assert_eq!(
        plus("2028-02-28T12:00:00Z", 1440).as_deref(),
        Some("2028-02-29T12:00:00Z")
    );
    assert_eq!(
        plus("2100-02-28T12:00:00Z", 1440).as_deref(),
        Some("2100-03-01T12:00:00Z")
    );
    assert_eq!(
        plus("2000-02-28T12:00:00Z", 1440).as_deref(),
        Some("2000-02-29T12:00:00Z")
    );
    // One year of 366 days.
    assert_eq!(
        plus("2028-01-01T00:00:00Z", 366 * 1440).as_deref(),
        Some("2029-01-01T00:00:00Z")
    );
}

#[test]
fn a_sum_past_the_last_instant_of_the_form_is_none_never_a_wrap() {
    assert_eq!(plus("9999-12-31T23:59:00Z", 1), None);
    assert_eq!(plus("2027-01-15T10:00:00Z", u64::MAX), None);
    assert_eq!(
        plus("9999-12-31T23:58:59Z", 1).as_deref(),
        Some("9999-12-31T23:59:59Z")
    );
}

#[test]
fn the_first_months_of_the_year_0000_are_instants_of_the_form() {
    assert_eq!(
        plus("0000-01-01T00:00:00Z", 1).as_deref(),
        Some("0000-01-01T00:01:00Z")
    );
    assert_eq!(
        plus("0000-02-28T12:00:00Z", 1440).as_deref(),
        Some("0000-02-29T12:00:00Z")
    );
}

/// An oracle apart from the civil calendar of `time.rs`: the instant counted in days from
/// `0000-01-01` by walking the years and the months one by one.
mod oracle {
    pub(super) fn leap(year: u64) -> bool {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    }

    pub(super) fn month_days(year: u64, month: u64) -> u64 {
        match month {
            2 if leap(year) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    /// The seconds since `0000-01-01T00:00:00Z`.
    pub(super) fn seconds(y: u64, mo: u64, d: u64, h: u64, mi: u64, s: u64) -> u64 {
        let mut days = 0;
        for year in 0..y {
            days += if leap(year) { 366 } else { 365 };
        }
        for month in 1..mo {
            days += month_days(y, month);
        }
        days += d - 1;
        days * 86_400 + h * 3_600 + mi * 60 + s
    }

    /// The text of the instant `seconds` after `0000-01-01T00:00:00Z`.
    pub(super) fn text(seconds: u64) -> String {
        let (mut days, rest) = (seconds / 86_400, seconds % 86_400);
        let mut year = 0;
        while days >= if leap(year) { 366 } else { 365 } {
            days -= if leap(year) { 366 } else { 365 };
            year += 1;
        }
        let mut month = 1;
        while days >= month_days(year, month) {
            days -= month_days(year, month);
            month += 1;
        }
        format!(
            "{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}Z",
            days + 1,
            rest / 3_600,
            rest % 3_600 / 60,
            rest % 60
        )
    }
}

#[test]
fn plus_minutes_agrees_with_an_oracle_that_walks_the_calendar() {
    let mut random = crate::test_support::SplitMix64(0x7a3e);
    for _ in 0..2_000 {
        let year = random.next() % 10_000;
        let month = random.next() % 12 + 1;
        let day = random.next() % oracle::month_days(year, month) + 1;
        let (h, mi, s) = (random.next() % 24, random.next() % 60, random.next() % 60);
        let minutes = random.next() % 5_000_000;
        let text = format!("{year:04}-{month:02}-{day:02}T{h:02}:{mi:02}:{s:02}Z");
        let sum = oracle::seconds(year, month, day, h, mi, s) + minutes * 60;
        let expected = oracle::text(sum);
        let expected = (expected.len() == 20).then_some(expected);
        assert_eq!(plus(&text, minutes), expected, "{text} + {minutes}");
    }
}

#[test]
fn a_time_of_the_clock_of_the_platform_is_written_in_the_form_of_a_timestamp() {
    // #5: the runtime reads its clock in seconds since 1970 and the core writes the instant.
    // Known instants: the epoch, the start of 2000 (946,684,800 seconds), the last leap day
    // before the end of 2027 (2024-02-29T12:00:00Z is 1,709,208,000 seconds).
    for (seconds, text) in [
        (0, "1970-01-01T00:00:00Z"),
        (946_684_800, "2000-01-01T00:00:00Z"),
        (1_709_208_000, "2024-02-29T12:00:00Z"),
    ] {
        let at = super::from_unix_seconds(seconds).unwrap();
        assert_eq!(at.as_str(), text);
    }
    // The oracle agrees on random instants, and the form ends at the year 9999.
    let mut random = crate::test_support::SplitMix64(0x5eed);
    let epoch = oracle::seconds(1970, 1, 1, 0, 0, 0);
    for _ in 0..2_000 {
        let seconds = random.next() % 200_000_000_000;
        let expected = oracle::text(epoch + seconds);
        let expected = (expected.len() == 20).then_some(expected);
        let written = super::from_unix_seconds(seconds).map(|t| t.as_str().to_owned());
        assert_eq!(written, expected, "{seconds}");
    }
    assert_eq!(super::from_unix_seconds(u64::MAX), None);
}
