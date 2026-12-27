//! The writer of the ledger over the storage interface (SPEC-0002 T9): one test per acceptance
//! criterion of T9 but AC13, which runs two processes (`tests/two_writers.rs`). The storage in
//! memory of the test support records every call and injects a failure at any operation and an
//! interruption at any byte of an append (SPEC-0003 R62). The last tests are the replay clauses
//! of T10a that need no projection: SPEC-0002 AC46 and AC47 (replay clause).
// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;
use std::sync::LazyLock;
use std::time::Duration;

use serde_json::{Map, Value, json};
use wayloop_core::ledger::layout;
use wayloop_core::ledger::load::Loaded;
use wayloop_core::ledger::projection::text;
use wayloop_core::state::decide::Decision;
use wayloop_core::state::model::State;
use wayloop_core::{ErrorReport, Reason};
use wayloop_runtime::ledger::loader::load;
use wayloop_runtime::ledger::writer::{
    Command, Created, Engine, Options, Outcome, Writer, Written, create, replace,
};
use wayloop_runtime::ledger::{Failure, Files, Operation, Storage};
use wayloop_runtime::test_support::TempProject;
use wayloop_runtime::test_support::ledger::{Fault, Memory, example, object, schemas};
use wayloop_schemas::event::Seq;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::hash::{Revision, Sha256};
use wayloop_schemas::state::Integrity;
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::SessionId;

static VALID: LazyLock<Vec<u8>> = LazyLock::new(|| example("ledger.valid.jsonl"));
static TORN: LazyLock<Vec<u8>> = LazyLock::new(|| example("ledger.torn-tail.invalid.jsonl"));
static EDITED: LazyLock<Vec<u8>> = LazyLock::new(|| example("ledger.edited-line.invalid.jsonl"));

/// The first segment, relative to the folder `wayloop`.
const SEGMENT: &str = "ledger/000000000000.jsonl";

/// A time after the last event of the fixtures, recorded at `2027-01-16T09:45:00Z`.
const NOW: &str = "2027-01-16T10:00:00Z";

const SESSION: &str = "session-5b0c7a1e-2027-01-15-01";

fn ts(text: &str) -> Timestamp {
    Timestamp::parse(text).unwrap()
}

fn hash(n: u8) -> Sha256 {
    Sha256::from_digest(&[n; 32])
}

fn writer(memory: &Memory) -> Writer<'static, Memory> {
    Writer::new(memory.clone(), schemas(), Options::default())
}

/// The ledger of the valid fixture, in memory.
fn valid() -> Memory {
    let memory = Memory::new();
    memory.put(SEGMENT, &VALID);
    memory
}

/// An engine of the tests: a command, the events due and the events of the input, each recorded
/// at the time the writer gives.
#[derive(Default)]
struct Fake {
    command: Option<Command>,
    due: Vec<Map<String, Value>>,
    events: Vec<Map<String, Value>>,
    /// The refusal of the input, with the events it records anyway (R21).
    refusal: Option<Box<ErrorReport>>,
}

fn stamped(drafts: &[Map<String, Value>], at: &Timestamp) -> Vec<Map<String, Value>> {
    drafts
        .iter()
        .map(|draft| {
            let mut draft = draft.clone();
            draft.insert("recorded_at".to_owned(), at.as_str().into());
            draft
        })
        .collect()
}

impl Engine for Fake {
    fn command(&self) -> Option<&Command> {
        self.command.as_ref()
    }

    fn due(&self, _: &State, at: &Timestamp) -> Result<Vec<Map<String, Value>>, Box<ErrorReport>> {
        Ok(stamped(&self.due, at))
    }

    fn decide(&self, _: &State, at: &Timestamp) -> Decision<Map<String, Value>> {
        Decision {
            events: stamped(&self.events, at),
            refusal: self.refusal.clone(),
            defaults_applied: Vec::new(),
        }
    }
}

/// The draft of a `session_ended` caused by the command of `input_hash`.
fn ended(input_hash: &Sha256) -> Map<String, Value> {
    object(json!({
        "kind": "session_ended", "schema_version": 1,
        "actor": {"kind": "agent", "id": "agent-lane-1"}, "session": SESSION,
        "input_hash": input_hash.as_str(), "payload": {"outcome": "completed"}
    }))
}

/// The draft of a `lease_renewed` caused by the renewal of `input_hash`.
fn renewed(input_hash: &Sha256) -> Map<String, Value> {
    object(json!({
        "kind": "lease_renewed", "schema_version": 1,
        "actor": {"kind": "agent", "id": "agent-lane-1"}, "session": SESSION, "issue": 12,
        "input_hash": input_hash.as_str(), "payload": {}
    }))
}

/// A command of `name` with `input_hash` that read `expected`.
fn command(name: InputName, input_hash: &Sha256, expected: Option<&Sha256>) -> Command {
    Command {
        name,
        input_hash: input_hash.clone(),
        issue: None,
        session: Some(SessionId::new(SESSION)),
        expected_revision: expected.map(|e| Revision::new(e.clone())),
    }
}

/// The command `session_end_requested` of `n` that read `expected`, and its event.
fn end(n: u8, expected: Option<&Sha256>) -> Fake {
    Fake {
        command: Some(command(InputName::SessionEndRequested, &hash(n), expected)),
        events: vec![ended(&hash(n))],
        ..Fake::default()
    }
}

/// The renewal of `n`.
fn renewal(n: u8) -> Fake {
    Fake {
        command: Some(command(InputName::LeaseRenewalRequested, &hash(n), None)),
        events: vec![renewed(&hash(n))],
        ..Fake::default()
    }
}

/// The files of the ledger but the lock, which taking the lock creates.
fn ledger_files(memory: &Memory) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut files = memory.files();
    files.remove(layout::LOCK);
    files
}

/// The events of the first segment.
fn events(memory: &Memory) -> Vec<Value> {
    let bytes = memory.file(SEGMENT).unwrap();
    bytes
        .split(|b| *b == b'\n')
        .filter(|line| !line.is_empty())
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}

/// The events whose `input_hash` is that of `n`.
fn caused_by(memory: &Memory, n: u8) -> usize {
    events(memory)
        .iter()
        .filter(|e| e["input_hash"] == hash(n).as_str())
        .count()
}

/// The revision of the ledger in `memory`, read by a reader.
fn revision(memory: &Memory) -> Sha256 {
    let loader = load(memory, schemas()).unwrap();
    loader.loaded().chain().last().unwrap().hash.clone()
}

/// Whether the ledger in `memory` is one valid chain without a torn tail.
fn valid_chain(memory: &Memory) -> bool {
    let mut loader = wayloop_runtime::ledger::loader::Loader::new(schemas());
    matches!(loader.catch_up(memory), Ok(None))
}

fn refused(written: &Written) -> &ErrorReport {
    match &written.outcome {
        Outcome::Refused(report) => report,
        other => panic!("not refused: {other:?}"),
    }
}

fn codes(report: &ErrorReport) -> Vec<(&str, Reason)> {
    report
        .errors()
        .map(|e| (e.code().id(), e.reason()))
        .collect()
}

fn refusal_of(failure: &Failure) -> &ErrorReport {
    match failure {
        Failure::Refused(report) => report,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn an_input_is_appended_flushed_and_folded() {
    let memory = valid();
    let mut w = writer(&memory);
    let written = w.write(&ts(NOW), &end(1, None)).unwrap();
    assert_eq!(
        written.outcome,
        Outcome::Appended(wayloop_runtime::ledger::writer::Appended {
            first: Seq::new(24),
            last: Seq::new(24)
        })
    );
    let appended = memory.calls();
    let append = appended
        .iter()
        .position(|c| *c == (Operation::Append, SEGMENT.to_owned()))
        .unwrap();
    assert_eq!(appended[append + 1], (Operation::Flush, SEGMENT.to_owned()));
    assert_eq!(caused_by(&memory, 1), 1);
    assert!(valid_chain(&memory));
    assert_eq!(
        w.loader()
            .loaded()
            .state()
            .commands
            .get(&(hash(1), Some(SessionId::new(SESSION))))
            .map(|c| c.first),
        Some(Seq::new(24))
    );
}

#[test]
fn ac14_a_retry_is_answered_before_its_revision_and_a_stale_revision_appends_nothing() {
    let memory = valid();
    let mut w = writer(&memory);
    let read = revision(&memory);
    assert!(matches!(
        w.write(&ts(NOW), &end(1, Some(&read))).unwrap().outcome,
        Outcome::Appended(_)
    ));
    // An event after the revision the command read makes it stale.
    assert!(matches!(
        w.write(&ts(NOW), &end(2, None)).unwrap().outcome,
        Outcome::Appended(_)
    ));
    let before = ledger_files(&memory);
    // The retry of the first command is answered from its events, with no `revision_stale`.
    let retried = w.write(&ts(NOW), &end(1, Some(&read))).unwrap();
    assert!(
        matches!(retried.outcome, Outcome::Retried(c) if c.first == Seq::new(24)),
        "{retried:?}"
    );
    assert_eq!(ledger_files(&memory), before);
    // A new command on the stale revision is refused and nothing is appended.
    let stale = w.write(&ts(NOW), &end(3, Some(&read))).unwrap();
    assert_eq!(codes(refused(&stale)), [("revision_stale", Reason::Stale)]);
    assert_eq!(ledger_files(&memory), before);
    // Two renewals with one `input_hash` record two `lease_renewed`.
    for _ in 0..2 {
        let written = w.write(&ts(NOW), &renewal(9)).unwrap();
        assert!(
            matches!(written.outcome, Outcome::Appended(_)),
            "{written:?}"
        );
    }
    assert_eq!(caused_by(&memory, 9), 2);
}

/// The command `claim_requested` of `n` on `issue` that read `expected`, recording a
/// `lease_renewed` of the issue as its event: the writer checks the subject of the command, the
/// issue, whatever the event is.
fn claim(n: u8, issue: u64, expected: &Sha256) -> Fake {
    let mut event = renewed(&hash(n));
    event.insert("issue".to_owned(), issue.into());
    Fake {
        command: Some(Command {
            issue: Some(serde_json::from_value(json!(issue)).unwrap()),
            ..command(InputName::ClaimRequested, &hash(n), Some(expected))
        }),
        events: vec![event],
        ..Fake::default()
    }
}

#[test]
fn ac14_the_revision_is_stale_only_for_events_of_the_subject_of_the_command() {
    // The check is `wayloop_core::state::revision::stale`: the subject of a claim is its issue.
    let memory = valid();
    let mut w = writer(&memory);
    let read = revision(&memory);
    // An event of issue 13 after the revision leaves a claim of issue 14 current.
    w.write(&ts(NOW), &claim(20, 13, &read)).unwrap();
    let other = w.write(&ts(NOW), &claim(21, 14, &read)).unwrap();
    assert!(matches!(other.outcome, Outcome::Appended(_)), "{other:?}");
    // A claim of issue 13 on the revision read before the event of issue 13 is stale.
    let before = ledger_files(&memory);
    let stale = w.write(&ts(NOW), &claim(22, 13, &read)).unwrap();
    assert_eq!(codes(refused(&stale)), [("revision_stale", Reason::Stale)]);
    assert_eq!(ledger_files(&memory), before);
}

#[test]
fn the_same_command_from_another_session_is_not_a_retry() {
    let memory = valid();
    let mut w = writer(&memory);
    w.write(&ts(NOW), &end(1, None)).unwrap();
    // The same `input_hash`, sent by another session, records its own event.
    let other_session = "session-5b0c7a1e-2027-01-16-07";
    let mut draft = ended(&hash(1));
    draft.insert("session".to_owned(), other_session.into());
    let other = Fake {
        command: Some(Command {
            session: Some(SessionId::new(other_session)),
            ..command(InputName::SessionEndRequested, &hash(1), None)
        }),
        events: vec![draft],
        ..Fake::default()
    };
    let written = w.write(&ts(NOW), &other).unwrap();
    assert!(
        matches!(written.outcome, Outcome::Appended(_)),
        "{written:?}"
    );
    assert_eq!(caused_by(&memory, 1), 2);
    // Each session's retry is answered from its own event.
    let again = w.write(&ts(NOW), &other).unwrap();
    assert!(
        matches!(again.outcome, Outcome::Retried(c) if c.first == Seq::new(25)),
        "{again:?}"
    );
}

#[test]
fn ac15_a_reader_ignores_a_torn_tail_and_the_writer_quarantines_it() {
    let memory = Memory::new();
    memory.put(SEGMENT, &TORN);
    let before = ledger_files(&memory);
    let loader = load(&memory, schemas()).unwrap();
    assert_eq!(loader.loaded().chain().last().unwrap().seq, Seq::new(22));
    assert_eq!(ledger_files(&memory), before, "a reader moves nothing");
    let cut = TORN.iter().rposition(|b| *b == b'\n').unwrap() + 1;
    let torn = &TORN[cut..];
    let written = writer(&memory).write(&ts(NOW), &Fake::default()).unwrap();
    assert_eq!(written.outcome, Outcome::Unchanged);
    let warnings: Vec<_> = written
        .warnings
        .iter()
        .map(|w| (w.code().id(), w.reason()))
        .collect();
    assert_eq!(warnings, [("ledger_torn_tail", Reason::Syntax)]);
    let lines = events(&memory);
    assert_eq!(lines.len(), 24);
    let repair = &lines[23];
    assert_eq!(repair["kind"], "torn_tail_discarded");
    assert_eq!(repair["seq"], 23);
    let file = repair["payload"]["file"].as_str().unwrap();
    let quarantined = file.strip_prefix("wayloop/").unwrap();
    assert!(quarantined.starts_with("quarantine/torn-000000000023-"));
    assert_eq!(memory.file(quarantined).unwrap(), torn);
    assert_eq!(repair["payload"]["bytes"], torn.len());
    assert!(valid_chain(&memory));
}

#[test]
fn ac15_a_malformed_line_that_is_not_the_last_is_reported_and_nothing_moves() {
    let mut text = VALID.to_vec();
    let fifth = text
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .nth(3)
        .unwrap()
        .0
        + 1;
    text.splice(fifth..fifth, b"not json\n".iter().copied());
    let memory = Memory::new();
    memory.put(SEGMENT, &text);
    let before = ledger_files(&memory);
    let failure = writer(&memory).write(&ts(NOW), &end(1, None)).unwrap_err();
    let Failure::Stopped(stopped) = failure else {
        panic!("not stopped: {failure:?}");
    };
    assert_eq!(stopped.integrity(), Some(Integrity::Broken));
    assert_eq!(
        codes(stopped.report()),
        [("ledger_line_malformed", Reason::Syntax)]
    );
    assert_eq!(ledger_files(&memory), before);
}

#[test]
fn a_broken_ledger_refuses_every_append() {
    let memory = Memory::new();
    memory.put(SEGMENT, &EDITED);
    let before = ledger_files(&memory);
    let failure = writer(&memory).write(&ts(NOW), &end(1, None)).unwrap_err();
    assert!(
        matches!(&failure, Failure::Stopped(s) if s.integrity() == Some(Integrity::Broken)),
        "{failure:?}"
    );
    assert_eq!(ledger_files(&memory), before);
}

#[test]
fn a_broken_ledger_gives_the_same_report_at_every_write_of_one_writer() {
    let memory = Memory::new();
    memory.put(SEGMENT, &EDITED);
    let mut w = writer(&memory);
    let stops: Vec<_> = (0..2)
        .map(|_| match w.write(&ts(NOW), &end(1, None)).unwrap_err() {
            Failure::Stopped(stopped) => (stopped.integrity(), stopped.report().clone()),
            other => panic!("not stopped: {other:?}"),
        })
        .collect();
    assert_eq!(stops[0].0, Some(Integrity::Broken));
    assert_eq!(
        codes(&stops[0].1),
        [("ledger_hash_mismatch", Reason::Conflict)]
    );
    assert_eq!(stops[0], stops[1]);
}

#[test]
fn ac22_a_derived_file_is_the_previous_or_the_new_one_whatever_operation_fails() {
    const PATH: &str = layout::PROJECTION;
    for at in 0.. {
        let memory = Memory::new();
        memory.put(PATH, b"old\n");
        memory.inject(Fault::Fail(at));
        let outcome = replace(&memory, PATH, b"new\n");
        let file = memory.file(PATH).unwrap();
        assert!(file == b"old\n" || file == b"new\n", "{at}: {file:?}");
        if !memory.died() {
            outcome.unwrap();
            assert_eq!(file, b"new\n");
            break;
        }
        assert!(outcome.is_err());
    }
}

#[test]
fn ac24_the_time_of_an_event_never_goes_back_and_a_clock_hours_behind_is_refused() {
    let memory = valid();
    let mut w = writer(&memory);
    // The last event of the fixture was recorded at 09:45: 30 minutes back is 09:15.
    w.write(&ts("2027-01-16T09:15:00Z"), &end(1, None)).unwrap();
    let last = events(&memory).pop().unwrap();
    assert_eq!(last["recorded_at"], "2027-01-16T09:45:00Z");
    let before = ledger_files(&memory);
    let behind = w.write(&ts("2027-01-16T06:45:00Z"), &end(2, None)).unwrap();
    assert_eq!(codes(refused(&behind)), [("clock_behind", Reason::Range)]);
    assert_eq!(ledger_files(&memory), before);
    for event in events(&memory) {
        let at = event["recorded_at"].as_str().unwrap();
        assert!(Timestamp::accepts(at), "{at}");
    }
}

/// The index of the first append to the segment in a write of `engine` on the valid ledger, and
/// the length of what it appends: a run without a fault, whose operations a run with a fault
/// repeats in the same order.
fn first_append(engine: &Fake) -> (usize, usize) {
    let memory = valid();
    memory.inject(Fault::Fail(usize::MAX));
    writer(&memory).write(&ts(NOW), engine).unwrap();
    let calls = memory.calls();
    let at = calls
        .iter()
        .position(|c| *c == (Operation::Append, SEGMENT.to_owned()))
        .unwrap();
    (at, memory.file(SEGMENT).unwrap().len() - VALID.len())
}

#[test]
fn ac48_an_append_interrupted_at_every_byte_leaves_every_event_once_after_its_retry() {
    let (at, length) = first_append(&end(1, None));
    for bytes in 0..=length {
        let memory = valid();
        memory.inject(Fault::Cut { at, bytes });
        let failure = writer(&memory).write(&ts(NOW), &end(1, None)).unwrap_err();
        assert!(
            matches!(
                failure,
                Failure::Storage {
                    operation: Operation::Append,
                    ..
                }
            ),
            "{bytes}: {failure:?}"
        );
        // A failure of the storage is reported with `storage_failed`, exit code 3.
        assert_eq!(
            codes(&failure.report()),
            [("storage_failed", Reason::State)]
        );
        memory.revive();
        let retried = writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
        assert_eq!(caused_by(&memory, 1), 1, "{bytes}");
        assert!(valid_chain(&memory), "{bytes}");
        let quarantined = memory
            .files()
            .keys()
            .filter(|p| p.starts_with("quarantine/"))
            .count();
        if bytes == length {
            // The line and its line feed were written, not flushed: the retry finds it.
            assert!(
                matches!(retried.outcome, Outcome::Retried(_)),
                "{retried:?}"
            );
            assert_eq!(quarantined, 0);
        } else if bytes == 0 {
            assert!(matches!(retried.outcome, Outcome::Appended(_)));
            assert_eq!(quarantined, 0);
        } else {
            // The partial line is quarantined and the event appended once after its repair.
            assert!(matches!(retried.outcome, Outcome::Appended(a) if a.first == Seq::new(25)));
            assert_eq!(retried.warnings.len(), 1);
            assert_eq!(quarantined, 1);
        }
    }
}

#[test]
fn ac48_a_failure_at_every_operation_leaves_every_event_once_after_its_retry() {
    for at in 0.. {
        let memory = valid();
        memory.inject(Fault::Fail(at));
        let first = writer(&memory).write(&ts(NOW), &end(1, None));
        if !memory.died() {
            assert!(matches!(first.unwrap().outcome, Outcome::Appended(_)));
            assert!(at > 3, "the write has several operations");
            break;
        }
        assert!(failed_or_unprojected(&first), "{at}");
        memory.revive();
        writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
        assert_eq!(caused_by(&memory, 1), 1, "{at}");
        assert!(valid_chain(&memory), "{at}");
    }
}

/// Whether a write interrupted by a failure of the storage failed, or recorded its events and
/// warns that the projection is not current: a failure after the events were flushed is not a
/// failure of the write (SPEC-0003 R25; #528, decided by the maintainer on 2026-12-27).
fn failed_or_unprojected(written: &Result<Written, Failure>) -> bool {
    match written {
        Err(_) => true,
        Ok(written) => {
            matches!(written.outcome, Outcome::Appended(_))
                && written
                    .warnings
                    .iter()
                    .any(|w| w.code().id() == "projection_not_current")
        }
    }
}

/// The paths of the layout that the writer may touch, relative to the folder `wayloop`.
fn of_the_layout(path: &str) -> bool {
    // The empty path is the folder `wayloop` itself, flushed after a derived file is renamed.
    path.is_empty()
        || path == layout::LOCK
        || path == layout::LEDGER
        || path == layout::QUARANTINE
        || path.starts_with(layout::PROJECTION)
        || path.starts_with(&format!("{}/", layout::LEDGER))
        || path.starts_with(&format!("{}/", layout::QUARANTINE))
}

#[test]
fn ac63_every_file_operation_of_the_writer_goes_through_the_storage() {
    let memory = Memory::new();
    let genesis = events(&valid()).remove(0);
    let mut draft = object(genesis);
    for name in ["seq", "prev_hash", "hash"] {
        draft.remove(name);
    }
    assert_eq!(
        create(&memory, schemas(), vec![draft], Duration::ZERO)
            .unwrap()
            .created,
        Created::Created
    );
    let torn = Memory::new();
    torn.put(SEGMENT, &TORN);
    writer(&torn).write(&ts(NOW), &end(1, None)).unwrap();
    replace(&torn, layout::PROJECTION, b"{}\n").unwrap();
    let calls: Vec<_> = memory.calls().into_iter().chain(torn.calls()).collect();
    let seen: BTreeSet<String> = calls.iter().map(|(op, _)| format!("{op:?}")).collect();
    for operation in [
        Operation::Lock,
        Operation::List,
        Operation::Read,
        Operation::Create,
        Operation::Append,
        Operation::Flush,
        Operation::Truncate,
        Operation::Rename,
    ] {
        assert!(seen.contains(&format!("{operation:?}")), "{operation:?}");
    }
    for (operation, path) in &calls {
        assert!(of_the_layout(path), "{operation:?} {path}");
    }
    // The writer and the loader name no file operation of their own: each goes through the
    // storage (a structural check of the sources).
    for (name, source) in [
        ("writer.rs", include_str!("../src/ledger/writer.rs")),
        ("loader.rs", include_str!("../src/ledger/loader.rs")),
    ] {
        for forbidden in ["std::fs", "fs::", "File", "OpenOptions"] {
            assert!(!source.contains(forbidden), "{name} names {forbidden}");
        }
    }
}

#[test]
fn ac64_no_ledger_is_refused_with_ledger_missing_and_nothing_is_created() {
    let memory = Memory::new();
    let failure = writer(&memory).write(&ts(NOW), &end(1, None)).unwrap_err();
    assert_eq!(
        codes(refusal_of(&failure)),
        [("ledger_missing", Reason::Missing)]
    );
    let failure = load(&memory, schemas()).unwrap_err();
    assert_eq!(
        codes(refusal_of(&failure)),
        [("ledger_missing", Reason::Missing)]
    );
    assert_eq!(memory.files().len(), 0, "{:?}", memory.files().keys());
    // The same on the file system: no folder `wayloop` is created.
    let project = TempProject::new("ledger-missing", &[]);
    let root = project.root().join(layout::ROOT);
    let mut files = Writer::new(Files::new(&root), schemas(), Options::default());
    let failure = files.write(&ts(NOW), &end(1, None)).unwrap_err();
    assert_eq!(
        codes(refusal_of(&failure)),
        [("ledger_missing", Reason::Missing)]
    );
    assert!(!root.exists());
}

#[test]
fn ac64_an_empty_last_segment_is_valid() {
    let memory = valid();
    memory.put(&layout::segment(Seq::new(24)), b"");
    let loader = load(&memory, schemas()).unwrap();
    assert_eq!(loader.loaded().chain().last().unwrap().seq, Seq::new(23));
    assert_eq!(loader.segment().unwrap(), layout::segment(Seq::new(24)));
}

#[test]
fn ac64_an_interrupted_genesis_leaves_no_segment_and_a_second_one_succeeds() {
    let genesis = || {
        let mut draft = object(events(&valid()).remove(0));
        for name in ["seq", "prev_hash", "hash"] {
            draft.remove(name);
        }
        draft
    };
    for at in 0.. {
        let memory = Memory::new();
        memory.inject(Fault::Fail(at));
        let first = create(&memory, schemas(), vec![genesis()], Duration::ZERO);
        if !memory.died() {
            assert_eq!(first.unwrap().created, Created::Created);
            break;
        }
        memory.revive();
        let segments = memory
            .files()
            .keys()
            .filter_map(|p| p.strip_prefix("ledger/"))
            .filter(|name| layout::segment_seq(name).is_some())
            .count();
        // A failure before the rename leaves no segment; at the flush of the folder after it,
        // the segment is whole.
        if segments == 0 {
            assert!(load(&memory, schemas()).is_err(), "{at}");
        }
        let second = create(&memory, schemas(), vec![genesis()], Duration::ZERO)
            .unwrap()
            .created;
        assert_eq!(
            second,
            if segments == 0 {
                Created::Created
            } else {
                Created::Exists
            }
        );
        let loader = load(&memory, schemas()).unwrap();
        assert_eq!(loader.loaded().chain().last().unwrap().seq, Seq::new(0));
    }
}

#[test]
fn the_genesis_and_the_first_configuration_are_written_in_one_segment() {
    // SPEC-0003 R63 with SPEC-0002 R53 (#5): `wayloop init` writes `ledger_created`, the first
    // `limits_set` and the first `policy_set` by one rename, so that no ledger holds the genesis
    // event without the configuration recorded with it. The drafts are the first three events
    // of the fixture, which the writer finishes to the same lines.
    let drafts: Vec<Map<String, Value>> = events(&valid())
        .into_iter()
        .take(3)
        .map(|event| {
            let mut draft = object(event);
            for name in ["seq", "prev_hash", "hash"] {
                draft.remove(name);
            }
            draft
        })
        .collect();
    let memory = Memory::new();
    let created = create(&memory, schemas(), drafts.clone(), Duration::ZERO)
        .unwrap()
        .created;
    assert_eq!(created, Created::Created);
    let written = memory.file(SEGMENT).unwrap();
    let three: Vec<&[u8]> = VALID.split_inclusive(|b| *b == b'\n').take(3).collect();
    assert_eq!(written, three.concat());
    let loader = load(&memory, schemas()).unwrap();
    assert_eq!(loader.loaded().chain().last().unwrap().seq, Seq::new(2));
    let again = create(&memory, schemas(), drafts, Duration::ZERO)
        .unwrap()
        .created;
    assert_eq!(again, Created::Exists);
}

/// The torn bytes of the torn fixture.
fn torn_bytes() -> &'static [u8] {
    let cut = TORN.iter().rposition(|b| *b == b'\n').unwrap() + 1;
    &TORN[cut..]
}

#[test]
fn ac65_a_repair_interrupted_after_any_operation_keeps_the_torn_bytes_and_ends_recorded() {
    for at in 0.. {
        let memory = Memory::new();
        memory.put(SEGMENT, &TORN);
        memory.inject(Fault::Fail(at));
        let first = writer(&memory).write(&ts(NOW), &Fake::default());
        if !memory.died() {
            first.unwrap();
            break;
        }
        // The bytes of the torn line are in the segment or in the quarantine.
        let files = memory.files();
        let in_segment = files[SEGMENT].ends_with(torn_bytes());
        let in_quarantine = files
            .iter()
            .any(|(p, b)| p.starts_with("quarantine/torn-") && b == torn_bytes());
        assert!(in_segment || in_quarantine, "{at}");
        memory.revive();
        writer(&memory).write(&ts(NOW), &Fake::default()).unwrap();
        let lines = events(&memory);
        assert_eq!(lines.last().unwrap()["kind"], "torn_tail_discarded", "{at}");
        let repairs = lines
            .iter()
            .filter(|e| e["kind"] == "torn_tail_discarded")
            .count();
        assert_eq!(repairs, 1, "{at}");
        assert!(valid_chain(&memory), "{at}");
    }
}

#[test]
fn ac65_a_line_without_a_line_feed_before_the_last_segment_is_malformed() {
    let cut = VALID
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .nth(9)
        .unwrap()
        .0;
    let memory = Memory::new();
    memory.put(SEGMENT, &VALID[..cut]);
    memory.put(&layout::segment(Seq::new(10)), &VALID[cut + 1..]);
    let Failure::Stopped(stopped) = load(&memory, schemas()).unwrap_err() else {
        panic!("not stopped");
    };
    assert_eq!(
        codes(stopped.report()),
        [("ledger_line_malformed", Reason::Syntax)]
    );
}

#[test]
fn ac68_a_writer_reads_the_events_of_another_before_it_decides() {
    let memory = valid();
    let mut first = writer(&memory);
    first.write(&ts(NOW), &end(1, None)).unwrap();
    let read = revision(&memory);
    let mut other = writer(&memory);
    for n in 2..5 {
        other.write(&ts(NOW), &end(n, None)).unwrap();
    }
    let stale = first.write(&ts(NOW), &end(5, Some(&read))).unwrap();
    assert_eq!(codes(refused(&stale)), [("revision_stale", Reason::Stale)]);
    let current = revision(&memory);
    let written = first.write(&ts(NOW), &end(6, Some(&current))).unwrap();
    assert!(
        matches!(written.outcome, Outcome::Appended(a) if a.first == Seq::new(28)),
        "{written:?}"
    );
}

#[test]
fn ac71_the_default_lease_bounds_the_clock_before_the_first_limits_set() {
    // A ledger of the genesis event alone, at 12:00, has no `limits_set`.
    let memory = Memory::new();
    let mut genesis = object(events(&valid()).remove(0));
    for name in ["seq", "prev_hash", "hash"] {
        genesis.remove(name);
    }
    genesis.insert("recorded_at".to_owned(), "2027-01-15T12:00:00Z".into());
    create(&memory, schemas(), vec![genesis], Duration::ZERO).unwrap();
    let mut w = writer(&memory);
    let behind = w.write(&ts("2027-01-15T09:59:00Z"), &end(1, None)).unwrap();
    assert_eq!(codes(refused(&behind)), [("clock_behind", Reason::Range)]);
    w.write(&ts("2027-01-15T10:01:00Z"), &end(1, None)).unwrap();
    assert_eq!(
        events(&memory).pop().unwrap()["recorded_at"],
        "2027-01-15T12:00:00Z"
    );
}

#[test]
fn spec_0002_ac61_the_due_events_are_recorded_first_at_the_last_time() {
    let memory = valid();
    let engine = Fake {
        due: vec![renewed(&hash(7))],
        ..end(1, None)
    };
    // The clock is ten minutes behind the last event, 09:45.
    let written = writer(&memory)
        .write(&ts("2027-01-16T09:35:00Z"), &engine)
        .unwrap();
    let due = written.due.unwrap();
    let Outcome::Appended(input) = written.outcome else {
        panic!("not appended");
    };
    assert!(due.last < input.first);
    let lines = events(&memory);
    let (due_event, input_event) = (&lines[24], &lines[25]);
    assert_eq!(due_event["kind"], "lease_renewed");
    assert_eq!(input_event["kind"], "session_ended");
    assert_eq!(due_event["recorded_at"], "2027-01-16T09:45:00Z");
}

#[test]
fn a_writer_that_waits_past_its_timeout_fails_with_ledger_locked() {
    let memory = valid();
    let held = memory.lock(layout::LOCK, Duration::ZERO).unwrap().unwrap();
    let before = ledger_files(&memory);
    let failure = writer(&memory).write(&ts(NOW), &end(1, None)).unwrap_err();
    assert_eq!(
        codes(refusal_of(&failure)),
        [("ledger_locked", Reason::State)]
    );
    assert_eq!(ledger_files(&memory), before);
    // The default wait is `lock_timeout_seconds`, 10 seconds; a wait with a fraction of a second
    // is named by the whole seconds above it.
    assert_eq!(Options::default().lock_timeout, Duration::from_secs(10));
    assert!(
        refusal_of(&failure)
            .first()
            .message()
            .contains(" 10 seconds")
    );
    let short = Options {
        lock_timeout: Duration::from_millis(1_500),
    };
    let failure = Writer::new(memory.clone(), schemas(), short)
        .write(&ts(NOW), &end(1, None))
        .unwrap_err();
    assert!(
        refusal_of(&failure)
            .first()
            .message()
            .contains(" 2 seconds")
    );
    drop(held);
    writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
}

#[test]
fn the_lock_of_the_file_system_excludes_a_second_holder_until_it_is_released() {
    let project = TempProject::new("ledger-lock", &[]);
    let one = Files::new(project.root());
    let two = Files::new(project.root());
    let held = one.lock(layout::LOCK, Duration::ZERO).unwrap();
    assert!(held.is_some());
    let waited = two.lock(layout::LOCK, Duration::from_millis(30)).unwrap();
    assert!(waited.is_none(), "a second holder while the first holds it");
    drop(held);
    assert!(
        two.lock(layout::LOCK, Duration::from_millis(30))
            .unwrap()
            .is_some()
    );
}

#[test]
fn r21_a_refused_input_appends_the_events_it_records_with_its_refusal() {
    // The cost of a stale result is appended and its refusal reported, from one decision (#48,
    // decided by the maintainer on 2026-12-21).
    let memory = valid();
    let mut fake = renewal(41);
    let stale = wayloop_core::Error::new(
        wayloop_core::state::codes::DISPATCH_STALE,
        "stale",
        wayloop_core::Pointer::root().join("dispatch"),
        Reason::Stale,
    );
    fake.refusal = Some(Box::new(ErrorReport::single(stale)));
    let written = writer(&memory).write(&ts(NOW), &fake).unwrap();
    match &written.outcome {
        Outcome::RefusedAfter { appended, refusal } => {
            assert_eq!(appended.first, appended.last);
            assert_eq!(refusal.first().code().id(), "dispatch_stale");
        }
        other => panic!("not refused after its events: {other:?}"),
    }
    assert_eq!(caused_by(&memory, 41), 1);
    assert!(valid_chain(&memory));
}

#[test]
fn a_genesis_the_verifier_refuses_is_a_failure_of_the_engine_and_writes_nothing() {
    // #500, second contract audit: the genesis events are drafted by the engine; when its own
    // verifier refuses them before the write, no ledger exists, so the refusal is a failure of
    // the engine (exit code 5) that names the first code, never an error of the ledger (3).
    let mut genesis = object(events(&valid()).remove(0));
    for name in ["seq", "prev_hash", "hash"] {
        genesis.remove(name);
    }
    genesis["payload"]
        .as_object_mut()
        .unwrap()
        .insert("note".to_owned(), json!("x"));
    let memory = Memory::new();
    let failure = create(&memory, schemas(), vec![genesis], Duration::ZERO).unwrap_err();
    let report = failure.report();
    assert_eq!(codes(&report), [("internal_error", Reason::Internal)]);
    assert!(
        report.first().message().contains("event_schema"),
        "{report}"
    );
    assert_eq!(report.first().location(), None);
    let accepted = wayloop_core::usage_error("init", "A stand-in for a run.");
    let envelope = wayloop_core::not_applied(&accepted, report);
    assert_eq!(envelope.exit_code().code(), 5);
    assert_eq!(ledger_files(&memory).len(), 0);
}

// SPEC-0002 T10, the replay clauses that need no projection (SPEC-0002 AC46 and the replay clause
// of AC47; SPEC-0003 R3 on the state): a full replay is `load`, the fold of `apply` over the
// verified events from the genesis event, and takes no engine.

/// One write of the sequences of the replay test: what is done to the ledger before the writer
/// writes, and what it writes.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// A new command.
    End,
    /// A renewal of a lease, never a retry (R52).
    Renewal,
    /// The command 1 again: a retry answered from its events, nothing appended (R52).
    Retry,
    /// A torn line left at the end of the segment, which the writer repairs first (R20).
    Torn,
    /// A second writer, another process, appends a command first (R18).
    Other,
}

const STEPS: [Step; 5] = [
    Step::End,
    Step::Renewal,
    Step::Retry,
    Step::Torn,
    Step::Other,
];

/// The state, the last `seq` and the revision of `loaded`.
fn summary(loaded: &Loaded<'_>) -> (State, Seq, Sha256) {
    let last = loaded.chain().last().unwrap();
    (loaded.state().clone(), last.seq, last.hash.clone())
}

/// The state, the last `seq` and the revision of a full replay of the ledger in `memory`, read by
/// a reader that starts from the genesis event.
fn replayed(memory: &Memory) -> (State, Seq, Sha256) {
    summary(load(memory, schemas()).unwrap().loaded())
}

/// The state, the last `seq` and the revision the writer `w` folded as it appended.
fn folded(w: &Writer<'static, Memory>) -> (State, Seq, Sha256) {
    summary(w.loader().loaded())
}

#[test]
fn spec_0002_ac47_a_full_replay_equals_the_state_the_writer_folded_after_every_write() {
    // Every ordered pair of writes over the five kinds of write, on the valid ledger: after each
    // write, the state, the last `seq` and the revision of a full replay equal those the writer
    // folded incrementally (SPEC-0002 R1, R2; SPEC-0003 R3 on the state).
    const LENGTH: u32 = 2;
    let count = STEPS.len().pow(LENGTH);
    for code in 0..count {
        let memory = valid();
        let mut w = writer(&memory);
        let mut other = writer(&memory);
        // The command 1, which every `Retry` sends again.
        w.write(&ts(NOW), &end(1, None)).unwrap();
        let mut next: u8 = 1;
        let mut rest = code;
        for position in 0..LENGTH {
            let step = STEPS[rest % STEPS.len()];
            rest /= STEPS.len();
            next += 1;
            let engine = match step {
                Step::End => end(next, None),
                Step::Renewal => renewal(next),
                Step::Retry => end(1, None),
                Step::Torn => {
                    let mut bytes = memory.file(SEGMENT).unwrap();
                    bytes.extend_from_slice(b"{\"seq\": ");
                    memory.put(SEGMENT, &bytes);
                    end(next, None)
                }
                Step::Other => {
                    other.write(&ts(NOW), &end(next, None)).unwrap();
                    assert_eq!(replayed(&memory), folded(&other), "{code} {position} other");
                    next += 1;
                    end(next, None)
                }
            };
            let written = w.write(&ts(NOW), &engine).unwrap();
            // Each kind of write does what it stands for, so the sequences cover them all.
            match step {
                Step::Retry => {
                    assert!(
                        matches!(written.outcome, Outcome::Retried(_)),
                        "{written:?}"
                    );
                }
                Step::Torn => assert_eq!(written.warnings.len(), 1, "{written:?}"),
                Step::End | Step::Renewal | Step::Other => {
                    assert!(
                        matches!(written.outcome, Outcome::Appended(_)),
                        "{written:?}"
                    );
                }
            }
            assert_eq!(
                replayed(&memory),
                folded(&w),
                "sequence {code}, write {position}: {step:?}"
            );
        }
    }
    // A full replay is `load`, whose only inputs are the storage and the schemas of the events: it
    // takes no `Engine`, so it cannot call `decide` (SPEC-0002 R2).
}

/// The draft of a `limits_set` of the valid ledger caused by the command of `n`, whose limit of
/// turns per issue is `turns`.
fn limits_set(n: u8, turns: u64) -> Fake {
    let mut draft = object(events(&valid()).remove(1));
    assert_eq!(draft["kind"], "limits_set");
    for name in ["seq", "prev_hash", "hash", "recorded_at"] {
        draft.remove(name);
    }
    draft.insert("input_hash".to_owned(), json!(hash(n).as_str()));
    draft["payload"]["limits"]["turns_per_issue"] = json!(turns);
    Fake {
        events: vec![draft],
        ..Fake::default()
    }
}

#[test]
fn spec_0002_ac46_a_replay_applies_the_latest_limits_set_and_never_the_configuration_file() {
    // The ledger records 20 turns, then 30, then 20 again; the configuration file of the project
    // was changed to 30 after the last one. A full replay applies 20 (SPEC-0002 R7).
    let project = TempProject::new(
        "replay-limits",
        &[("wayloop.toml", b"[limits]\nturns_per_issue = 30\n")],
    );
    let root = project.root().join(layout::ROOT);
    let files = Files::new(&root);
    files.create(SEGMENT).unwrap();
    files.append(SEGMENT, &VALID).unwrap();
    let mut w = Writer::new(Files::new(&root), schemas(), Options::default());
    // After each `limits_set`, a full replay applies that one: a fold that kept the first, or
    // any earlier one, fails at the first or the second write.
    for (n, turns) in [(1, 30), (2, 20)] {
        let written = w.write(&ts(NOW), &limits_set(n, turns)).unwrap();
        assert!(
            matches!(written.outcome, Outcome::Appended(_)),
            "{written:?}"
        );
        let loader = load(&Files::new(&root), schemas()).unwrap();
        let settings = loader.loaded().state().settings.as_ref().unwrap();
        assert_eq!(settings.limits.turns_per_issue.get().get(), turns);
        assert_eq!(loader.loaded().state(), w.loader().loaded().state());
    }
}

/// The projection `state.yaml` of a full replay of the ledger in `memory` (SPEC-0003 R25).
fn projected(memory: &Memory) -> Vec<u8> {
    let loader = load(memory, schemas()).unwrap();
    text(loader.loaded().state()).unwrap().unwrap().into_bytes()
}

/// The keys of the lines of `yaml` that are not indented, in their order.
fn top_keys(yaml: &str) -> Vec<&str> {
    yaml.lines()
        .filter(|line| !line.starts_with(' '))
        .filter_map(|line| line.split_once(':').map(|(key, _)| key))
        .collect()
}

#[test]
fn ac69_the_projection_holds_revision_seq_and_the_state_with_the_sizes_of_its_collections() {
    let memory = valid();
    writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
    let file = String::from_utf8(memory.file(layout::PROJECTION).unwrap()).unwrap();
    assert_eq!(top_keys(&file), ["\"revision\"", "\"seq\"", "\"state\""]);
    let last = load(&memory, schemas()).unwrap();
    let last = last.loaded().chain().last().unwrap().clone();
    assert!(
        file.starts_with(&format!(
            "\"revision\": \"{}\"\n\"seq\": \"{}\"\n\"state\":\n",
            last.hash.as_str(),
            last.seq.get()
        )),
        "{file}"
    );
    for counted in ["input_hashes_count", "external_ids_count", "segment_count"] {
        assert!(
            file.contains(&format!("\n  \"{counted}\": \"")),
            "{counted}"
        );
    }
    for full in ["input_hashes", "external_ids", "segment"] {
        assert!(!file.contains(&format!("\n  \"{full}\":")), "{full}");
    }
    // The members of `state` are in the canonical order of its JSON.
    let members: Vec<&str> = file
        .lines()
        .filter(|line| line.starts_with("  \""))
        .filter_map(|line| line.trim_start().split_once(':').map(|(key, _)| key))
        .collect();
    let mut sorted = members.clone();
    sorted.sort_unstable();
    assert_eq!(members, sorted);
    assert_eq!(file.as_bytes(), projected(&memory));
}

#[test]
fn r25_every_append_rewrites_the_projection_and_a_write_without_events_leaves_it() {
    let memory = valid();
    let mut w = writer(&memory);
    for n in 1..=3 {
        w.write(&ts(NOW), &end(n, None)).unwrap();
        assert_eq!(
            memory.file(layout::PROJECTION).unwrap(),
            projected(&memory),
            "{n}"
        );
    }
    let before = memory.file(layout::PROJECTION).unwrap();
    let retried = w.write(&ts(NOW), &end(1, None)).unwrap();
    assert!(
        matches!(retried.outcome, Outcome::Retried(_)),
        "{retried:?}"
    );
    assert_eq!(memory.file(layout::PROJECTION).unwrap(), before);
    // A second writer finds the projection the first wrote, and reports nothing.
    let other = writer(&memory).write(&ts(NOW), &end(4, None)).unwrap();
    assert!(other.warnings.is_empty(), "{other:?}");
    assert_eq!(memory.file(layout::PROJECTION).unwrap(), projected(&memory));
}

#[test]
fn r25_the_genesis_writes_the_projection_of_its_events() {
    let memory = Memory::new();
    let genesis = events(&valid()).remove(0);
    let mut draft = object(genesis);
    for name in ["seq", "prev_hash", "hash"] {
        draft.remove(name);
    }
    create(&memory, schemas(), vec![draft], Duration::ZERO).unwrap();
    assert_eq!(memory.file(layout::PROJECTION).unwrap(), projected(&memory));
    // The first write finds the projection of the genesis and reports nothing.
    let written = writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
    assert!(written.warnings.is_empty(), "{written:?}");
}

#[test]
fn ac22_an_edited_projection_is_reported_and_rewritten_at_the_next_append() {
    let memory = valid();
    let mut w = writer(&memory);
    w.write(&ts(NOW), &end(1, None)).unwrap();
    let mut edited = memory.file(layout::PROJECTION).unwrap();
    edited.extend_from_slice(b"\"edited\": \"by hand\"\n");
    memory.put(layout::PROJECTION, &edited);
    // A write that appends nothing does not look at the projection.
    let retried = w.write(&ts(NOW), &end(1, None)).unwrap();
    assert!(retried.warnings.is_empty(), "{retried:?}");
    let written = w.write(&ts(NOW), &end(2, None)).unwrap();
    assert!(
        matches!(written.outcome, Outcome::Appended(_)),
        "{written:?}"
    );
    let warnings: Vec<_> = written
        .warnings
        .iter()
        .map(|w| (w.code().id(), w.reason()))
        .collect();
    assert_eq!(warnings, [("projection_mismatch", Reason::Conflict)]);
    assert_eq!(memory.file(layout::PROJECTION).unwrap(), projected(&memory));
}

#[test]
fn r25_a_missing_projection_is_written_without_a_warning() {
    // The ledger of the fixture has no projection, as a ledger whose projection a person removed:
    // nothing differs from the state, and the derived file is written again.
    let memory = valid();
    let written = writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
    assert!(written.warnings.is_empty(), "{written:?}");
    assert_eq!(memory.file(layout::PROJECTION).unwrap(), projected(&memory));
}

#[test]
fn ac22_a_failed_rewrite_leaves_the_previous_or_the_new_projection() {
    for at in 0.. {
        let memory = valid();
        writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
        let previous = memory.file(layout::PROJECTION).unwrap();
        memory.inject(Fault::Fail(at));
        let outcome = writer(&memory).write(&ts(NOW), &end(2, None));
        let died = memory.died();
        memory.revive();
        let file = memory.file(layout::PROJECTION).unwrap();
        let new = projected(&memory);
        assert!(file == previous || file == new, "{at}");
        if !died {
            outcome.unwrap();
            assert_eq!(file, new);
            break;
        }
        assert!(failed_or_unprojected(&outcome), "{at}");
    }
}

/// The measure of the rewrite of `state.yaml` on a ledger of 10,000 events (SPEC-0002 T10b-3;
/// SPEC-0003 Q16, counter-review item 75), run on demand with
/// `cargo test --release -p wayloop-runtime --test ledger_writer -- --ignored --nocapture`: the
/// ledger is written in memory through the writer, one event per write, then the projection of
/// its state is rendered and written through the storage of the file system.
#[test]
#[ignore = "a measure reported in the pull request, not a check"]
#[expect(
    clippy::disallowed_methods,
    reason = "a measure of time reads the clock of the machine; it decides nothing"
)]
fn measure_the_rewrite_of_the_projection_on_a_ledger_of_10000_events() {
    const EVENTS: u32 = 10_000;
    const ROUNDS: u32 = 100;
    let memory = valid();
    let mut w = writer(&memory);
    let start = std::time::Instant::now();
    for n in 0..EVENTS {
        let mut digest = [0_u8; 32];
        digest[..4].copy_from_slice(&n.to_be_bytes());
        let input = Sha256::from_digest(&digest);
        let engine = Fake {
            command: Some(command(InputName::SessionEndRequested, &input, None)),
            events: vec![ended(&input)],
            ..Fake::default()
        };
        w.write(&ts(NOW), &engine).unwrap();
    }
    let writes = start.elapsed();
    let state = w.loader().loaded().state().clone();
    let project = TempProject::new("projection-measure", &[]);
    let files = Files::new(project.root());
    let start = std::time::Instant::now();
    let mut size = 0;
    for _ in 0..ROUNDS {
        let bytes = text(&state).unwrap().unwrap().into_bytes();
        size = bytes.len();
        replace(&files, layout::PROJECTION, &bytes).unwrap();
    }
    let rewrite = start.elapsed() / ROUNDS;
    let start = std::time::Instant::now();
    for _ in 0..ROUNDS {
        std::hint::black_box(text(&state).unwrap());
    }
    let render = start.elapsed() / ROUNDS;
    println!(
        "{EVENTS} writes in memory, each with its projection: {writes:?}; projection of {size} \
         bytes: rendered in {render:?}, rendered and written to the file system with its flushes \
         in {rewrite:?}"
    );
}

/// The index, among the operations of `calls` from `from`, of the rename that puts the
/// projection in place.
fn projection_rename(calls: &[(Operation, String)], from: usize) -> usize {
    calls[from..]
        .iter()
        .position(|(operation, path)| *operation == Operation::Rename && path == layout::PROJECTION)
        .unwrap()
}

/// The codes and reasons of `warnings`.
fn warned(warnings: &[wayloop_core::Error]) -> Vec<(&str, Reason)> {
    warnings
        .iter()
        .map(|w| (w.code().id(), w.reason()))
        .collect()
}

#[test]
fn r25_a_failed_rewrite_after_the_append_keeps_the_events_and_warns_that_the_projection_is_not_current()
 {
    // #528, decided by the maintainer on 2026-12-27: the ledger is the source of truth, so the
    // command succeeds; the next write rebuilds the projection with `projection_mismatch`.
    let probe = valid();
    writer(&probe).write(&ts(NOW), &end(1, None)).unwrap();
    let from = probe.calls().len();
    writer(&probe).write(&ts(NOW), &end(2, None)).unwrap();
    let at = projection_rename(&probe.calls(), from);

    let memory = valid();
    writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
    let previous = memory.file(layout::PROJECTION).unwrap();
    memory.inject(Fault::Fail(at));
    let written = writer(&memory).write(&ts(NOW), &end(2, None)).unwrap();
    assert!(memory.died());
    memory.revive();
    assert!(
        matches!(written.outcome, Outcome::Appended(_)),
        "{written:?}"
    );
    assert_eq!(
        warned(&written.warnings),
        [("projection_not_current", Reason::State)]
    );
    assert_eq!(caused_by(&memory, 2), 1);
    assert_eq!(memory.file(layout::PROJECTION).unwrap(), previous);
    let next = writer(&memory).write(&ts(NOW), &end(3, None)).unwrap();
    assert_eq!(
        warned(&next.warnings),
        [("projection_mismatch", Reason::Conflict)]
    );
    assert_eq!(memory.file(layout::PROJECTION).unwrap(), projected(&memory));
}

#[test]
fn r25_a_genesis_whose_projection_cannot_be_written_is_created_with_the_warning() {
    let genesis = || {
        let mut draft = object(events(&valid()).remove(0));
        for name in ["seq", "prev_hash", "hash"] {
            draft.remove(name);
        }
        draft
    };
    let probe = Memory::new();
    create(&probe, schemas(), vec![genesis()], Duration::ZERO).unwrap();
    let at = projection_rename(&probe.calls(), 0);

    let memory = Memory::new();
    memory.inject(Fault::Fail(at));
    let created = create(&memory, schemas(), vec![genesis()], Duration::ZERO).unwrap();
    memory.revive();
    assert_eq!(created.created, Created::Created);
    assert_eq!(
        warned(&created.warnings),
        [("projection_not_current", Reason::State)]
    );
    assert!(memory.file(layout::PROJECTION).is_none());
    // The next write finds no projection and writes it without a warning (#528, decided by the
    // maintainer on 2026-12-27).
    let written = writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
    assert!(written.warnings.is_empty(), "{written:?}");
    assert_eq!(memory.file(layout::PROJECTION).unwrap(), projected(&memory));
}

#[test]
fn r25_a_failed_flush_of_the_folder_after_the_rename_keeps_the_new_projection_and_says_so() {
    // The rename put the new projection in place; only the flush of its folder failed, so the
    // file holds the projection, and the next append finds nothing that differs (#528, wording
    // corrected after review on 2026-12-27).
    let probe = valid();
    writer(&probe).write(&ts(NOW), &end(1, None)).unwrap();
    let from = probe.calls().len();
    writer(&probe).write(&ts(NOW), &end(2, None)).unwrap();
    let calls = probe.calls();
    let at = projection_rename(&calls, from) + 1;
    assert_eq!(calls[from + at], (Operation::Flush, String::new()));

    let memory = valid();
    writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
    memory.inject(Fault::Fail(at));
    let written = writer(&memory).write(&ts(NOW), &end(2, None)).unwrap();
    memory.revive();
    assert_eq!(
        warned(&written.warnings),
        [("projection_not_current", Reason::State)]
    );
    let message = written.warnings[0].message();
    assert!(message.contains("holds the projection"), "{message}");
    assert_eq!(memory.file(layout::PROJECTION).unwrap(), projected(&memory));
    let next = writer(&memory).write(&ts(NOW), &end(3, None)).unwrap();
    assert!(next.warnings.is_empty(), "{next:?}");
}

#[test]
fn r25_a_write_that_fails_after_an_append_was_flushed_still_rewrites_the_projection() {
    // Decided by the orchestrator on 2026-12-27 (#528, review of #544, S6): the events due were
    // flushed, then the append of the input failed; the projection follows the events flushed.
    let engine = || Fake {
        due: vec![renewed(&hash(7))],
        ..end(2, None)
    };
    let probe = valid();
    writer(&probe).write(&ts(NOW), &end(1, None)).unwrap();
    let from = probe.calls().len();
    writer(&probe).write(&ts(NOW), &engine()).unwrap();
    let appends: Vec<usize> = probe.calls()[from..]
        .iter()
        .enumerate()
        .filter(|(_, (operation, path))| *operation == Operation::Append && path == SEGMENT)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(appends.len(), 2, "the events due, then the input");

    let memory = valid();
    writer(&memory).write(&ts(NOW), &end(1, None)).unwrap();
    memory.inject(Fault::Refuse(appends[1]));
    let failure = writer(&memory).write(&ts(NOW), &engine()).unwrap_err();
    assert!(
        matches!(
            failure,
            Failure::Storage {
                operation: Operation::Append,
                ..
            }
        ),
        "{failure:?}"
    );
    assert_eq!(caused_by(&memory, 7), 1, "the events due are recorded");
    assert_eq!(memory.file(layout::PROJECTION).unwrap(), projected(&memory));
}

#[cfg(unix)]
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the test puts a link in place of the projection on the file system"
)]
fn r25_a_stored_projection_that_is_not_a_regular_file_is_rewritten_without_being_read() {
    // A link to a device that never ends is not read past the size of the projection: it is not
    // a regular file, so it differs, and the rename puts a file in its place.
    let project = TempProject::new("projection-link", &[]);
    let files = Files::new(project.root());
    files.create(SEGMENT).unwrap();
    files.append(SEGMENT, &VALID).unwrap();
    let path = project.root().join(layout::PROJECTION);
    std::os::unix::fs::symlink("/dev/zero", &path).unwrap();
    let written = Writer::new(files.clone(), schemas(), Options::default())
        .write(&ts(NOW), &end(1, None))
        .unwrap();
    assert_eq!(
        warned(&written.warnings),
        [("projection_mismatch", Reason::Conflict)]
    );
    assert!(
        std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_file()
    );
    let loader = load(&files, schemas()).unwrap();
    let expected = text(loader.loaded().state()).unwrap().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), expected.into_bytes());
}
