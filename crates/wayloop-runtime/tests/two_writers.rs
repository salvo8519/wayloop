//! AC13 of SPEC-0003 (R18, R24), end to end: two processes of this test binary, each in its own
//! worktree of one clone, send 1,000 lease renewals of their own session through the writer of
//! the ledger under the git common directory, with a clock that never ends a lease. The ledger
//! then holds every acknowledged event once, in one valid chain, and no event of `due_events`.
//! CI runs it on Linux, macOS and Windows.
// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test starts processes of itself in the worktrees of a temporary clone"
)]

use std::collections::BTreeSet;
use std::env;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::Duration;

use serde_json::{Map, Value, json};
use wayloop_core::ledger::layout;
use wayloop_core::state::model::State;
use wayloop_core::{Error, ErrorReport};
use wayloop_runtime::ledger::loader::{Loader, load};
use wayloop_runtime::ledger::writer::{self, Engine, Options, Outcome, Writer};
use wayloop_runtime::ledger::{Files, Storage, root};
use wayloop_runtime::test_support::TempProject;
use wayloop_runtime::test_support::ledger::{example, object, schemas};
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::SessionId;

static VALID: LazyLock<Vec<u8>> = LazyLock::new(|| example("ledger.valid.jsonl"));

/// The renewals each process sends.
const RENEWALS: usize = 1_000;

/// The time of every write: the events of the set-up are recorded at it, so no lease ends.
const NOW: &str = "2027-01-16T10:00:00Z";

/// The variables that make this binary a child process of the test.
const WORKTREE: &str = "WAYLOOP_AC13_WORKTREE";
const LANE: &str = "WAYLOOP_AC13_LANE";

/// The lanes: the session, its holder and its issue.
const LANES: [(&str, &str, u64); 2] = [
    ("session-5b0c7a1e-2027-01-16-01", "agent-lane-1", 13),
    ("session-5b0c7a1e-2027-01-16-02", "agent-lane-2", 14),
];

/// A renewal carries no expected revision: nothing is compared (SPEC-0002, Revisions).
fn not_compared(_: &State, _: &writer::Command) -> Option<Error> {
    None
}

fn options() -> Options {
    Options {
        lock_timeout: Duration::from_secs(120),
        revision: not_compared,
    }
}

/// An engine that records the drafts it is given, once each write, and no event due.
struct Script {
    command: Option<writer::Command>,
    events: Vec<Map<String, Value>>,
}

impl Engine for Script {
    fn command(&self) -> Option<&writer::Command> {
        self.command.as_ref()
    }

    fn due(&self, _: &State, _: &Timestamp) -> Result<Vec<Map<String, Value>>, Box<ErrorReport>> {
        Ok(Vec::new())
    }

    fn decide(
        &self,
        _: &State,
        at: &Timestamp,
    ) -> Result<Vec<Map<String, Value>>, Box<ErrorReport>> {
        Ok(self
            .events
            .iter()
            .map(|e| {
                let mut e = e.clone();
                e.insert("recorded_at".to_owned(), at.as_str().into());
                e
            })
            .collect())
    }
}

/// The header of an event of the agent `holder` in `session` about `issue`.
fn of_lane(
    kind: &str,
    lane: (&str, &str, u64),
    input_hash: &str,
    payload: &Value,
) -> Map<String, Value> {
    let (session, holder, issue) = lane;
    object(json!({
        "kind": kind, "schema_version": 1, "actor": {"kind": "agent", "id": holder},
        "session": session, "issue": issue, "input_hash": input_hash, "payload": payload
    }))
}

/// The ledger of the valid fixture, then a session and a checkout of its own issue for each
/// lane: N events.
fn set_up(storage: &Files) -> usize {
    storage
        .create(&layout::segment(wayloop_schemas::event::Seq::new(0)))
        .unwrap();
    storage
        .append(
            &layout::segment(wayloop_schemas::event::Seq::new(0)),
            &VALID,
        )
        .unwrap();
    let mut events = Vec::new();
    for (index, lane) in LANES.into_iter().enumerate() {
        let (_, holder, issue) = lane;
        let started = Sha256::from_digest(&[u8::try_from(index).unwrap() + 1; 32]);
        let mut session = of_lane(
            "session_started",
            lane,
            started.as_str(),
            &json!({"executor": "fake", "holder": holder, "mode": "unattended"}),
        );
        session.remove("issue");
        events.push(session);
        let claimed = Sha256::from_digest(&[u8::try_from(index).unwrap() + 11; 32]);
        events.push(of_lane(
            "checkout_acquired",
            lane,
            claimed.as_str(),
            &json!({
                "branch": format!("feat/{issue}-lane"), "executor": "fake", "holder": holder,
                "worktree": format!("wayloop-{issue}")
            }),
        ));
    }
    let mut writer = Writer::new(storage.clone(), schemas(), options());
    let written = writer
        .write(
            &Timestamp::parse(NOW).unwrap(),
            &Script {
                command: None,
                events,
            },
        )
        .unwrap();
    assert!(
        matches!(written.outcome, Outcome::Appended(_)),
        "{written:?}"
    );
    let loader = load(storage, schemas()).unwrap();
    usize::try_from(loader.loaded().chain().last().unwrap().seq.get()).unwrap() + 1
}

/// The renewal of a lane: one `input_hash`, repeated at every heartbeat.
fn renewal(lane: (&str, &str, u64)) -> Script {
    let input_hash = Sha256::from_digest(&[lane.2.to_le_bytes()[0]; 32]);
    Script {
        command: Some(writer::Command {
            name: InputName::LeaseRenewalRequested,
            input_hash: input_hash.clone(),
            issue: None,
            session: Some(SessionId::new(lane.0)),
            expected_revision: None,
        }),
        events: vec![of_lane(
            "lease_renewed",
            lane,
            input_hash.as_str(),
            &json!({}),
        )],
    }
}

/// The child process: the renewals of one lane from its worktree, each acknowledged `seq` on
/// standard output.
#[test]
#[ignore = "run by ac13_two_processes_in_two_worktrees_share_one_writer as a child process"]
fn ac13_child() {
    let (Some(worktree), Some(lane)) = (env::var_os(WORKTREE), env::var_os(LANE)) else {
        return;
    };
    let lane = LANES[lane.to_str().unwrap().parse::<usize>().unwrap()];
    let storage = Files::new(root(Path::new(&worktree)).unwrap());
    let mut writer = Writer::new(storage, schemas(), options());
    let now = Timestamp::parse(NOW).unwrap();
    let engine = renewal(lane);
    for _ in 0..RENEWALS {
        let written = writer.write(&now, &engine).unwrap();
        let Outcome::Appended(appended) = written.outcome else {
            panic!("not appended: {written:?}");
        };
        assert!(written.due.is_none());
        println!("ack {}", appended.first.get());
    }
}

/// The child of `lane`, started in `worktree`.
fn child(worktree: &Path, lane: usize) -> std::process::Child {
    Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "ac13_child",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(WORKTREE, worktree)
        .env(LANE, lane.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn ac13_two_processes_in_two_worktrees_share_one_writer() {
    let project = TempProject::new("ac13", &[("README.md", b"AC13\n")]);
    project.git(&["init", "--quiet"]);
    project.git(&["add", "README.md"]);
    project.git(&["commit", "--quiet", "-m", "start"]);
    project.git(&["worktree", "add", "--quiet", "lane-2", "-b", "lane-2"]);
    let first = project.root().to_path_buf();
    let second = first.join("lane-2");
    // Both worktrees name one folder of the ledger, under the git common directory (R24).
    let ledger = root(&first).unwrap();
    assert_eq!(
        ledger.canonicalize().ok(),
        root(&second).unwrap().canonicalize().ok()
    );
    assert_eq!(root(&first).unwrap(), root(&second).unwrap());
    let storage = Files::new(&ledger);
    let n = set_up(&storage);
    let children = [child(&first, 0), child(&second, 1)];
    let mut acknowledged: Vec<BTreeSet<u64>> = Vec::new();
    for running in children {
        let output = running.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        let lines: Vec<u64> = text
            .lines()
            // The harness writes the name of the test before the first line of its output.
            .filter_map(|line| line.split_once("ack ").map(|(_, seq)| seq))
            .map(|seq| seq.parse().unwrap())
            .collect();
        let acks: BTreeSet<u64> = lines.iter().copied().collect();
        assert_eq!(
            (lines.len(), acks.len()),
            (RENEWALS, RENEWALS),
            "every write is acknowledged with its own seq: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        acknowledged.push(acks);
    }
    // One valid chain of N + 2,000 events, without a torn tail.
    let mut loader = Loader::new(schemas());
    assert!(matches!(loader.catch_up(&storage), Ok(None)));
    let last = loader.loaded().chain().last().unwrap().seq.get();
    assert_eq!(usize::try_from(last).unwrap() + 1, n + 2 * RENEWALS);
    // Every acknowledged event is present once, as a renewal of the lane that acknowledged it,
    // and every event after the set-up is one: none was appended by `due_events`.
    let text = String::from_utf8(
        storage
            .read(&layout::segment(wayloop_schemas::event::Seq::new(0)), 0)
            .unwrap(),
    )
    .unwrap();
    let mut by_lane = [BTreeSet::new(), BTreeSet::new()];
    for line in text.lines().skip(n) {
        let event: Value = serde_json::from_str(line).unwrap();
        assert_eq!(event["kind"], "lease_renewed", "{event}");
        let index = LANES
            .iter()
            .position(|(session, _, _)| event["session"] == *session)
            .unwrap();
        by_lane[index].insert(event["seq"].as_u64().unwrap());
    }
    assert_eq!(by_lane[0], acknowledged[0]);
    assert_eq!(by_lane[1], acknowledged[1]);
}
