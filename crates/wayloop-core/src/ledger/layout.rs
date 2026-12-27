//! The layout of the files of the ledger under `<git common dir>/wayloop/` (SPEC-0003 R24,
//! section Storage): the one spelling of each folder and file name, which the writer of the
//! runtime reads and writes, and of their paths relative to the git common directory, which
//! events and errors carry.
//!
//! Every path here is relative to the folder [`ROOT`], with `/` between its segments; the
//! runtime joins it to the folder on its own platform.

use wayloop_schemas::event::Seq;
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::value::CommonDirPath;

/// The folder of the ledger and of its derived files, in the git common directory, shared by
/// every worktree of a clone (R24).
pub const ROOT: &str = "wayloop";

/// The folder of the segments of the ledger.
pub const LEDGER: &str = "ledger";

/// The file whose exclusive whole-file lock the writer holds for each write (R18).
pub const LOCK: &str = "ledger.lock";

/// The folder of the quarantine: torn tails (R20), broken lines and regressed files (R34).
pub const QUARANTINE: &str = "quarantine";

/// The projection of the state, rewritten by the writer after every append (R25).
pub const PROJECTION: &str = "state.yaml";

/// The digits of the `seq` that names a segment, a snapshot or a torn tail, with leading zeros.
pub const SEQ_DIGITS: usize = 12;

/// The extension of a segment.
const SEGMENT_EXTENSION: &str = ".jsonl";

/// The prefix of the file of a torn tail in the quarantine.
const TORN_PREFIX: &str = "torn-";

/// The extension of the file of a torn tail.
const TORN_EXTENSION: &str = ".bin";

/// The suffix of the temporary file from which a file is renamed into place (R63, section
/// Storage): in the same folder as its target, and never the name of a file of the layout.
const TEMPORARY_SUFFIX: &str = ".tmp";

/// `seq` in [`SEQ_DIGITS`] digits.
fn digits(seq: Seq) -> String {
    format!("{:0width$}", seq.get(), width = SEQ_DIGITS)
}

/// The `seq` written in `text`, exactly [`SEQ_DIGITS`] decimal digits.
fn seq_of(text: &str) -> Option<Seq> {
    if text.len() != SEQ_DIGITS || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().map(Seq::new)
}

/// The name, in the folder [`LEDGER`], of the segment whose first event has `seq`.
#[must_use]
pub fn segment_name(seq: Seq) -> String {
    format!("{}{SEGMENT_EXTENSION}", digits(seq))
}

/// The path of the segment whose first event has `seq`, such as `ledger/000000000000.jsonl`.
#[must_use]
pub fn segment(seq: Seq) -> String {
    format!("{LEDGER}/{}", segment_name(seq))
}

/// The `seq` of the first event of the segment named `name` in the folder [`LEDGER`]; `None`
/// for a name that is not a segment, a temporary file included.
#[must_use]
pub fn segment_seq(name: &str) -> Option<Seq> {
    seq_of(name.strip_suffix(SEGMENT_EXTENSION)?)
}

/// The path, in the quarantine, of the torn tail whose line would have had `seq` and whose
/// bytes have the SHA-256 `sha256`: `quarantine/torn-<seq>-<sha256>.bin` (R20).
#[must_use]
pub fn torn(seq: Seq, sha256: &Sha256) -> String {
    format!(
        "{QUARANTINE}/{TORN_PREFIX}{}-{}{TORN_EXTENSION}",
        digits(seq),
        sha256.as_str()
    )
}

/// The `seq` and the SHA-256 of the torn tail named `name` in the quarantine; `None` for any
/// other name.
#[must_use]
pub fn torn_of(name: &str) -> Option<(Seq, Sha256)> {
    let rest = name
        .strip_prefix(TORN_PREFIX)?
        .strip_suffix(TORN_EXTENSION)?;
    let (seq, sha256) = rest.split_once('-')?;
    Some((seq_of(seq)?, Sha256::parse(sha256)?))
}

/// The temporary file in the folder of `path` from which `path` is renamed into place.
#[must_use]
pub fn temporary(path: &str) -> String {
    format!("{path}{TEMPORARY_SUFFIX}")
}

/// `path`, relative to [`ROOT`], as a path relative to the git common directory, the form that
/// events and errors carry (section Storage).
#[must_use]
pub fn common_dir_path(path: &str) -> CommonDirPath {
    CommonDirPath::new(format!("{ROOT}/{path}"))
}

#[cfg(test)]
mod tests {
    use wayloop_schemas::event::Seq;
    use wayloop_schemas::hash::Sha256;

    use super::{common_dir_path, segment, segment_name, segment_seq, temporary, torn, torn_of};

    #[test]
    fn a_segment_is_named_by_the_seq_of_its_first_event_in_twelve_digits() {
        assert_eq!(segment(Seq::new(0)), "ledger/000000000000.jsonl");
        assert_eq!(segment_name(Seq::new(99)), "000000000099.jsonl");
        assert_eq!(segment_seq("000000000099.jsonl"), Some(Seq::new(99)));
        for other in [
            "000000000099.jsonl.tmp",
            "99.jsonl",
            "0000000000990.jsonl",
            "00000000009a.jsonl",
            "000000000099.json",
        ] {
            assert_eq!(segment_seq(other), None, "{other}");
        }
    }

    #[test]
    fn a_torn_tail_is_named_by_its_seq_and_its_hash() {
        let sha = Sha256::from_digest(&[0xab; 32]);
        let path = torn(Seq::new(23), &sha);
        assert_eq!(
            path,
            format!("quarantine/torn-000000000023-{}.bin", sha.as_str())
        );
        let name = path.strip_prefix("quarantine/").unwrap();
        assert_eq!(torn_of(name), Some((Seq::new(23), sha)));
        assert_eq!(torn_of("torn-23-ab.bin"), None);
        assert_eq!(torn_of("recovered-000000000023.jsonl"), None);
    }

    #[test]
    fn paths_of_events_are_relative_to_the_git_common_directory() {
        assert_eq!(
            common_dir_path(&segment(Seq::new(0))).as_str(),
            "wayloop/ledger/000000000000.jsonl"
        );
        assert_eq!(
            temporary("ledger/000000000000.jsonl"),
            "ledger/000000000000.jsonl.tmp"
        );
    }
}
