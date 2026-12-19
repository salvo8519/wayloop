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
