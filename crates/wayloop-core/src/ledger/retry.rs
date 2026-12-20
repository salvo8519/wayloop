//! The retry of a command (SPEC-0003 R52; SPEC-0002 section Revisions): a command other than
//! `lease_renewal_requested` whose `input_hash` the ledger already records appends nothing and
//! is answered from the events it caused, before its expected revision is evaluated (R19). The
//! map from each `input_hash` to the events it caused is part of the state, so the check needs no
//! scan of the ledger.

use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::value::SessionId;

use crate::state::model::{Caused, State};

/// The first and the last event that the command `input` of `session`, of `input_hash`, already
/// caused in `state`: the answer of a retry (R52). A command of a session is a retry only of an
/// event of the same session; a command without a session is a retry of an event of any session
/// or of none. `None` for a command not recorded yet and for every `lease_renewal_requested`,
/// which is never a retry (second counter-review B8). The lookup reads only the entries of
/// `input_hash`, one per session that sent it.
#[must_use]
pub fn recorded(
    state: &State,
    input: InputName,
    session: Option<&SessionId>,
    input_hash: &Sha256,
) -> Option<Caused> {
    if input == InputName::LeaseRenewalRequested {
        return None;
    }
    match session {
        Some(session) => state
            .commands
            .get(&(input_hash.clone(), Some(session.clone())))
            .copied(),
        None => state
            .commands
            .range((input_hash.clone(), None)..)
            .take_while(|((hash, _), _)| hash == input_hash)
            .map(|(_, caused)| *caused)
            .min_by_key(|caused| caused.first),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wayloop_schemas::event::machine::InputName;
    use wayloop_schemas::event::{EventPayload, Seq};
    use wayloop_schemas::hash::Sha256;
    use wayloop_schemas::value::SessionId;

    use super::recorded;
    use crate::state::model::State;

    const ONE: &str = "session-5b0c7a1e-2027-01-15-01";
    const TWO: &str = "session-5b0c7a1e-2027-01-15-02";

    /// The state after a `session_ended` of `session`, caused by the command of `input_hash`, at
    /// `seq`.
    fn ended(state: &mut State, seq: u64, session: Option<&str>, input_hash: &Sha256) {
        let mut event = json!({
            "seq": seq, "kind": "session_ended", "schema_version": 1,
            "recorded_at": "2027-01-15T09:00:00Z", "actor": {"kind": "engine", "id": "wayloop"},
            "input_hash": input_hash.as_str(), "payload": {"outcome": "completed"},
            "prev_hash": format!("{seq:064x}"), "hash": format!("{:064x}", seq + 1)
        });
        if let Some(session) = session {
            event["session"] = json!(session);
        }
        state.apply(&EventPayload::read(&event).unwrap());
    }

    #[test]
    fn a_command_is_a_retry_only_in_the_session_that_recorded_it() {
        let hash = Sha256::from_digest(&[7; 32]);
        let (one, two) = (SessionId::new(ONE), SessionId::new(TWO));
        let mut state = State::default();
        let end = InputName::SessionEndRequested;
        assert_eq!(recorded(&state, end, Some(&one), &hash), None);
        ended(&mut state, 4, Some(ONE), &hash);
        let caused = recorded(&state, end, Some(&one), &hash).unwrap();
        assert_eq!((caused.first, caused.last), (Seq::new(4), Seq::new(4)));
        // The same command from another session is not a retry of the first.
        assert_eq!(recorded(&state, end, Some(&two), &hash), None);
        ended(&mut state, 5, Some(TWO), &hash);
        let first = recorded(&state, end, Some(&one), &hash).unwrap();
        assert_eq!(
            first.last,
            Seq::new(4),
            "the second session keeps its own entry"
        );
        assert_eq!(
            recorded(&state, end, Some(&two), &hash).unwrap().first,
            Seq::new(5)
        );
        // A renewal is never a retry.
        let renewal = InputName::LeaseRenewalRequested;
        assert_eq!(recorded(&state, renewal, Some(&one), &hash), None);
    }

    #[test]
    fn a_command_without_a_session_is_a_retry_of_any_event_of_the_ledger() {
        let hash = Sha256::from_digest(&[8; 32]);
        let mut state = State::default();
        let step = InputName::ProjectStepRequested;
        assert_eq!(recorded(&state, step, None, &hash), None);
        ended(&mut state, 9, Some(ONE), &hash);
        assert_eq!(
            recorded(&state, step, None, &hash).unwrap().first,
            Seq::new(9)
        );
        let mut without = State::default();
        ended(&mut without, 3, None, &hash);
        assert_eq!(
            recorded(&without, step, None, &hash).unwrap().first,
            Seq::new(3)
        );
    }
}
