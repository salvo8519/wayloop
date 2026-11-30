//! What the runtime reports for a file it does not load: the line of the fault, a message for a
//! person and the bound of size it passed, if any, which the core reports as a `syntax` error of
//! the file, or a `length` error for a bound of size (SPEC-0001 R12; #416).

use core::num::NonZeroU64;

use wayloop_schemas::validate::{ParseError, ReadBound};
use wayloop_schemas::value::Line;

/// User text as a message quotes it, cut at the one bound of the core.
pub(crate) use wayloop_core::artifacts::locations::quoted;

/// The line `n`, counted from 1; line 1 for 0, which a parser gives for no position.
pub(crate) fn line(n: usize) -> Line {
    let n = u64::try_from(n).unwrap_or(u64::MAX);
    Line::new(NonZeroU64::new(n).unwrap_or(NonZeroU64::MIN))
}

/// A refusal at line `at`, with `message` for a person.
pub(crate) fn fault(at: usize, message: impl Into<String>) -> ParseError {
    ParseError {
        line: line(at),
        message: message.into(),
        bound: None,
    }
}

/// A refusal at line `at` for the bound of size `bound`, with `message` for a person.
pub(crate) fn beyond_bound(at: usize, message: impl Into<String>, bound: ReadBound) -> ParseError {
    ParseError {
        bound: Some(bound),
        ..fault(at, message)
    }
}

#[cfg(test)]
mod tests {
    use super::{fault, line};

    #[test]
    fn a_line_is_counted_from_one() {
        assert_eq!(line(0).get().get(), 1);
        assert_eq!(line(7).get().get(), 7);
        let refusal = fault(3, "why");
        assert_eq!(
            (refusal.line.get().get(), refusal.message.as_str()),
            (3, "why")
        );
    }
}
