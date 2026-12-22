//! Times of the engine (SPEC-0003, Clock times): the one addition of minutes to an instant, read
//! by the end of a lease (SPEC-0002 R22, the `found` of `checkout_held`) and by every rule that
//! adds a limit in minutes to a recorded time. The core reads no clock: it adds to the instants
//! the ledger records.

use wayloop_schemas::time::Timestamp;

/// The instant `minutes` after `at`, in the form of a timestamp; none when the sum passes the
/// last instant of the form, `9999-12-31T23:59:59Z`, or when an intermediate value overflows.
#[must_use]
pub fn plus_minutes(at: &Timestamp, minutes: u64) -> Option<Timestamp> {
    let seconds = seconds_of(at.as_str())?.checked_add(minutes.checked_mul(60)?)?;
    let text = text_of(seconds)?;
    Timestamp::parse(&text)
}

/// The instant `seconds` after `1970-01-01T00:00:00Z`, the epoch of the clock of the platform,
/// in the form of a timestamp: the one conversion of a time read by the runtime from its clock
/// (SPEC-0003, Clock times); none past the last instant of the form.
#[must_use]
pub fn from_unix_seconds(seconds: u64) -> Option<Timestamp> {
    let epoch = seconds_of(UNIX_EPOCH)?;
    Timestamp::parse(&text_of(epoch.checked_add(seconds)?)?)
}

/// The epoch of the clock of the platform.
const UNIX_EPOCH: &str = "1970-01-01T00:00:00Z";

/// The number of `digits` of `text` at `from`, in decimal.
fn number(text: &str, from: usize, digits: usize) -> Option<u64> {
    text.get(from..from.checked_add(digits)?)?.parse().ok()
}

/// The seconds since `-0400-03-01T00:00:00Z` of a timestamp, the epoch of the civil calendar
/// below, so that every count is a natural number.
fn seconds_of(text: &str) -> Option<u64> {
    let (year, month, day) = (
        number(text, 0, 4)?,
        number(text, 5, 2)?,
        number(text, 8, 2)?,
    );
    let (hour, minute, second) = (
        number(text, 11, 2)?,
        number(text, 14, 2)?,
        number(text, 17, 2)?,
    );
    let days = days_of(year, month, day)?;
    days.checked_mul(86_400)?
        .checked_add(hour * 3_600 + minute * 60 + second)
}

/// The years the calendar is shifted by, one era of 400 years, so that the months of January and
/// February of the year 0000 have a year before them; the shift keeps every leap year.
const SHIFT_YEARS: u64 = 400;

/// The days of the date since `-0400-03-01` in the proleptic Gregorian calendar (the years begin
/// in March, so that the leap day is the last day of a year).
fn days_of(year: u64, month: u64, day: u64) -> Option<u64> {
    let year = year + SHIFT_YEARS;
    let year = if month <= 2 {
        year.checked_sub(1)?
    } else {
        year
    };
    let era = year / 400;
    let year_of_era = year % 400;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day.checked_sub(1)?;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era)
}

/// The timestamp of `seconds` since `-0400-03-01T00:00:00Z`; none past the year 9999.
fn text_of(seconds: u64) -> Option<String> {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = (era * 400 + year_of_era + u64::from(month <= 2)).checked_sub(SHIFT_YEARS)?;
    (year <= 9_999).then(|| {
        format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
            rest / 3_600,
            rest % 3_600 / 60,
            rest % 60
        )
    })
}

#[cfg(test)]
mod tests;
