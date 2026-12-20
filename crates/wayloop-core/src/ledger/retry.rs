//! The retry of a command (SPEC-0003 R52; SPEC-0002 section Revisions): a command other than
//! `lease_renewal_requested` whose `input_hash` the ledger already records appends nothing and
//! is answered from the events it caused, before its expected revision is evaluated (R19). The
//! map from each `input_hash` to the events it caused is part of the state, so the check needs no
//! scan of the ledger.

use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::hash::Sha256;

use crate::state::model::{Caused, State};

/// The first and the last event that the command `input`, of `input_hash`, already caused in
/// `state`: the answer of a retry; `None` for a command not recorded yet and for every
/// `lease_renewal_requested`, which is never a retry (second counter-review B8).
#[must_use]
pub fn recorded(state: &State, input: InputName, input_hash: &Sha256) -> Option<Caused> {
    if input == InputName::LeaseRenewalRequested {
        return None;
    }
    state.commands.get(input_hash).copied()
}

#[cfg(test)]
mod tests {
    use wayloop_schemas::event::Seq;
    use wayloop_schemas::event::machine::InputName;
    use wayloop_schemas::hash::Sha256;

    use super::recorded;
    use crate::state::model::{Caused, State};

    #[test]
    fn a_recorded_command_is_a_retry_and_a_renewal_never_is() {
        let hash = Sha256::from_digest(&[7; 32]);
        let caused = Caused {
            first: Seq::new(4),
            last: Seq::new(6),
        };
        let mut state = State::default();
        assert_eq!(recorded(&state, InputName::ClaimRequested, &hash), None);
        state.commands.insert(hash.clone(), caused);
        assert_eq!(
            recorded(&state, InputName::ClaimRequested, &hash),
            Some(caused)
        );
        assert_eq!(
            recorded(&state, InputName::LeaseRenewalRequested, &hash),
            None
        );
    }
}
