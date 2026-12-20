//! The time an event is recorded at (SPEC-0003 R27; SPEC-0002 R59).
//!
//! The runtime reads the clock and gives the time to the writer as an input; the core decides
//! the `recorded_at` of the events of the write: the given time, or the `recorded_at` of the last
//! event when the given time is earlier, so that the times of the ledger never go back; and it
//! refuses the write with [`CLOCK_BEHIND`] when the given time is earlier by more than the lease
//! of a session, after which a lease would end on a clock that is wrong.

use wayloop_schemas::time::Timestamp;

use super::CLOCK_BEHIND;
use crate::state::config::LimitKey;
use crate::state::model::State;
use crate::time::plus_minutes;
use crate::{Error, Pointer, Reason};

/// The length of the lease of a session, in minutes, before the first `limits_set` records
/// `limits.lease_minutes` (SPEC-0003 R27, decided by the maintainer on 2026-11-25, counter-review
/// items 9 and 81): the default of the one table of the limits, which `wayloop init` writes.
pub const LEASE_MINUTES_DEFAULT: u64 = LimitKey::LeaseMinutes.bounds().0;

/// The length of the lease of a session in `state`, in minutes: `limits.lease_minutes` of the
/// latest `limits_set`, or [`LEASE_MINUTES_DEFAULT`] before the first.
#[must_use]
pub fn lease_minutes(state: &State) -> u64 {
    state
        .settings
        .as_ref()
        .map_or(LEASE_MINUTES_DEFAULT, |settings| {
            settings.limits.lease_minutes.get().get()
        })
}

/// The `recorded_at` of the events written at `now`, after the event recorded at `last`, with
/// a lease of `lease_minutes` (R27): `now`, or `last` when `now` is earlier by at most
/// `lease_minutes` minutes; the time of the genesis event is `now`.
///
/// # Errors
///
/// [`CLOCK_BEHIND`] with the reason `range` when `now` is earlier than `last` by more than
/// `lease_minutes` minutes: nothing is appended.
pub fn recorded_at(
    last: Option<&Timestamp>,
    now: &Timestamp,
    lease_minutes: u64,
) -> Result<Timestamp, Box<Error>> {
    let Some(last) = last.filter(|last| now < *last) else {
        return Ok(now.clone());
    };
    // A sum past the last instant of the form is later than every recorded time.
    let behind = plus_minutes(now, lease_minutes).is_some_and(|reach| reach < *last);
    if behind {
        let message = format!(
            "The clock of the writer gives {}, more than {lease_minutes} minutes, the lease of \
             a session, before the last event of the ledger, recorded at {}; the clock is wrong.",
            now.as_str(),
            last.as_str()
        );
        return Err(Box::new(Error::new(
            CLOCK_BEHIND,
            message,
            Pointer::root(),
            Reason::Range,
        )));
    }
    Ok(last.clone())
}

#[cfg(test)]
mod tests {
    use wayloop_schemas::time::Timestamp;

    use super::{LEASE_MINUTES_DEFAULT, lease_minutes, recorded_at};
    use crate::Reason;
    use crate::ledger::CLOCK_BEHIND;
    use crate::state::model::State;

    fn t(text: &str) -> Timestamp {
        Timestamp::parse(text).unwrap()
    }

    const LAST: &str = "2027-01-15T12:00:00Z";

    /// The time recorded at `now` after [`LAST`], or the code and the reason of the refusal.
    fn at(now: &str, lease: u64) -> Result<String, (String, Reason)> {
        recorded_at(Some(&t(LAST)), &t(now), lease)
            .map(|time| time.as_str().to_owned())
            .map_err(|error| (error.code().id().to_owned(), error.reason()))
    }

    fn behind() -> Result<String, (String, Reason)> {
        Err((CLOCK_BEHIND.id().to_owned(), Reason::Range))
    }

    #[test]
    fn a_later_time_is_recorded_as_given() {
        assert_eq!(
            at("2027-01-15T12:00:01Z", 120).unwrap(),
            "2027-01-15T12:00:01Z"
        );
        assert_eq!(at(LAST, 120).unwrap(), LAST);
        let genesis = recorded_at(None, &t("2027-01-15T09:00:00Z"), 120).unwrap();
        assert_eq!(genesis.as_str(), "2027-01-15T09:00:00Z");
    }

    #[test]
    fn ac24_a_clock_thirty_minutes_back_records_the_last_time() {
        assert_eq!(at("2027-01-15T11:30:00Z", 120).unwrap(), LAST);
    }

    #[test]
    fn ac24_a_clock_three_hours_back_is_refused() {
        assert_eq!(at("2027-01-15T09:00:00Z", 120), behind());
    }

    #[test]
    fn ac71_the_default_lease_bounds_the_clock_before_the_first_limits_set() {
        let lease = lease_minutes(&State::default());
        assert_eq!(lease, LEASE_MINUTES_DEFAULT);
        assert_eq!(lease, 120);
        assert_eq!(at("2027-01-15T09:59:00Z", lease), behind());
        assert_eq!(at("2027-01-15T10:01:00Z", lease).unwrap(), LAST);
        // Earlier by exactly the lease is not earlier by more than it.
        assert_eq!(at("2027-01-15T10:00:00Z", lease).unwrap(), LAST);
    }
}
