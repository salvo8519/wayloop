//! Two binary properties of Unicode that the naming rules read (#416): characters that are
//! ignorable by default, which are left out when two titles are compared, and the controls of
//! bidirectional text, which a title may not hold.
//!
//! Neither crate of ADR 0031 exposes these properties, so their ranges are written here, from
//! `DerivedCoreProperties.txt` (`Default_Ignorable_Code_Point`) and `PropList.txt`
//! (`Bidi_Control`) of Unicode 16.0.0, the version of the folding table of `caseless`. They are
//! a deliberate copy: a test compares them, character by character, with the tables of the
//! `regex` crate, an independent source used in tests only (ADR 0031, amended on 2026-11-30;
//! #416, decided by the maintainer on 2026-11-30). The lists are short and searched by a scan of
//! a fixed length, so each check costs a bounded number of steps.

/// The ranges, inclusive, of the characters whose property `Default_Ignorable_Code_Point` is
/// true: soft hyphen, combining grapheme joiner, zero-width characters, marks and controls of
/// direction, variation selectors, fillers, tags and the reserved ranges of the property.
const DEFAULT_IGNORABLE: [(char, char); 17] = [
    ('\u{ad}', '\u{ad}'),
    ('\u{34f}', '\u{34f}'),
    ('\u{61c}', '\u{61c}'),
    ('\u{115f}', '\u{1160}'),
    ('\u{17b4}', '\u{17b5}'),
    ('\u{180b}', '\u{180f}'),
    ('\u{200b}', '\u{200f}'),
    ('\u{202a}', '\u{202e}'),
    ('\u{2060}', '\u{206f}'),
    ('\u{3164}', '\u{3164}'),
    ('\u{fe00}', '\u{fe0f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{ffa0}', '\u{ffa0}'),
    ('\u{fff0}', '\u{fff8}'),
    ('\u{1bca0}', '\u{1bca3}'),
    ('\u{1d173}', '\u{1d17a}'),
    ('\u{e0000}', '\u{e0fff}'),
];

/// The ranges, inclusive, of the characters whose property `Bidi_Control` is true: the Arabic
/// letter mark, the marks of direction, the embeddings and overrides, and the isolates.
const BIDI_CONTROL: [(char, char); 4] = [
    ('\u{61c}', '\u{61c}'),
    ('\u{200e}', '\u{200f}'),
    ('\u{202a}', '\u{202e}'),
    ('\u{2066}', '\u{2069}'),
];

/// Whether `c` is in one of `ranges`.
fn within(ranges: &[(char, char)], c: char) -> bool {
    ranges
        .iter()
        .any(|(first, last)| (*first..=*last).contains(&c))
}

/// Whether `c` is ignorable by default: shown as nothing when a font has no glyph for it, such
/// as a zero-width space or a mark of direction.
#[must_use]
pub fn is_default_ignorable(c: char) -> bool {
    within(&DEFAULT_IGNORABLE, c)
}

/// Whether `c` is a control of bidirectional text, which can show the text around it in
/// another order than it is stored.
#[must_use]
pub fn is_bidi_control(c: char) -> bool {
    within(&BIDI_CONTROL, c)
}

#[cfg(test)]
mod tests {
    use super::{is_bidi_control, is_default_ignorable};
    use regex::Regex;

    #[test]
    fn the_tables_agree_with_an_independent_source_on_every_character() {
        let ignorable = Regex::new(r"^\p{Default_Ignorable_Code_Point}$").unwrap();
        let bidi = Regex::new(r"^\p{Bidi_Control}$").unwrap();
        let mut buffer = [0_u8; 4];
        for c in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
            let text = c.encode_utf8(&mut buffer);
            assert_eq!(is_default_ignorable(c), ignorable.is_match(text), "{c:?}");
            assert_eq!(is_bidi_control(c), bidi.is_match(text), "{c:?}");
        }
    }

    #[test]
    fn every_control_of_direction_is_ignorable() {
        for c in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
            assert!(!is_bidi_control(c) || is_default_ignorable(c), "{c:?}");
        }
    }
}
