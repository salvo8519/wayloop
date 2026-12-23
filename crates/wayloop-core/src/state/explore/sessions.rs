//! The two sessions of the model (plan rule 10, Model; task T16b): rows S1 to S6 beside the
//! issue, so that invariant 6 is explored.
//!
//! The model holds two sessions, each `none`, open, ended or abandoned, and which of them holds
//! the checkout of the issue. A session whose session ended, or that never started, takes a new
//! session with S1, so that two slots stand for every session of a run. The runtime or an agent
//! starts a session, ends it with a hand-over or without one, renews its lease and submits a
//! late hand-over; the runtime produces the end of its lease. A claim names the session that
//! makes it. An input of a session whose row releases the checkouts of the session (S2, S6) is
//! also the input of the issue whose checkout it holds (I30, I31), as `decide` takes it for each
//! checkout of the session.
//!
//! Limit: the late hand-over of S5 from an open session whose checkout R88 released with `held`
//! needs the reason of a release, which the model does not hold; S5 is explored from an abandoned
//! session only, its guard holding while no other session holds the issue.

use wayloop_schemas::event::machine::InputName;

use super::super::invariants::names_an_open_session;
use super::super::transitions::{
    Effect, InputKind, Record, SessionPhase, Source, Transition, effects_flat, records_flat, row,
};

/// The number of sessions of the model.
pub(crate) const SLOTS: usize = 2;

/// The sessions of the model and the one that holds the checkout of the issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Sessions {
    /// The state of the session of each slot.
    pub(crate) phases: [SessionPhase; SLOTS],
    /// The slot whose session holds the checkout of the issue.
    pub(crate) holder: Option<usize>,
}

impl Sessions {
    /// No session yet.
    pub(crate) const NONE: Self = Self {
        phases: [SessionPhase::None; SLOTS],
        holder: None,
    };

    /// The source of `on` for the session of `slot`: `none` for a start, which takes a new
    /// session in its slot.
    pub(crate) fn source(&self, slot: usize, on: InputKind) -> Source {
        if on == InputKind::Input(InputName::SessionStartRequested) {
            return Source::Session(SessionPhase::None);
        }
        Source::Session(self.phases.get(slot).copied().unwrap_or(SessionPhase::None))
    }

    /// The same sessions with the holder in the first slot, and without a holder the slots in
    /// order: the sessions are alike but for the checkout, so one world stands for both orders.
    pub(crate) fn canonical(mut self) -> Self {
        match self.holder {
            Some(0) => {}
            Some(h) => {
                self.phases.swap(0, h);
                self.holder = Some(0);
            }
            None => self.phases.sort(),
        }
        self
    }

    /// Invariant 6 on the model: a session holds the checkout exactly while the issue is checked
    /// out, and that session is open ([`names_an_open_session`]).
    pub(crate) fn checkout_of_an_open_session(&self, checked_out: bool) -> bool {
        if !checked_out {
            return self.holder.is_none();
        }
        let open = self
            .holder
            .and_then(|h| self.phases.get(h))
            .map(|p| *p == SessionPhase::Open);
        names_an_open_session(open)
    }

    /// The slots whose inputs the environment offers: the holder, and one slot of each state
    /// among the others, which are alike.
    pub(crate) fn distinct(&self) -> Vec<usize> {
        (0..SLOTS)
            .filter(|s| {
                Some(*s) == self.holder
                    || !(0..*s).any(|t| Some(t) != self.holder && self.phases[t] == self.phases[*s])
            })
            .collect()
    }
}

/// Whether row `r` of a session releases the checkouts of its session: its effect `released`
/// (S2) or a row of the issue it chains for each checkout (S6, I31), read from the table.
pub(crate) fn releases_checkouts(r: &'static Transition) -> bool {
    effects_flat(r.effects).contains(&Effect::Released)
        || records_flat(r.records).iter().any(|record| {
            matches!(record, Record::Chain(id)
                if row(*id).is_some_and(|c| c.from.iter().any(|f| matches!(f, Source::Issue(_)))))
        })
}

#[cfg(test)]
mod tests {
    use super::super::super::transitions::TransitionId;
    use super::*;

    #[test]
    fn only_the_end_of_a_session_and_of_its_lease_release_its_checkouts() {
        let releasing: Vec<TransitionId> = [
            TransitionId::S1,
            TransitionId::S2,
            TransitionId::S3,
            TransitionId::S4,
            TransitionId::S5,
            TransitionId::S6,
        ]
        .into_iter()
        .filter(|id| row(*id).is_some_and(releases_checkouts))
        .collect();
        assert_eq!(releasing, [TransitionId::S2, TransitionId::S6]);
    }

    #[test]
    fn the_holder_is_the_first_slot_and_the_others_are_in_order() {
        let s = Sessions {
            phases: [SessionPhase::Ended, SessionPhase::Open],
            holder: Some(1),
        };
        assert_eq!(
            s.canonical(),
            Sessions {
                phases: [SessionPhase::Open, SessionPhase::Ended],
                holder: Some(0),
            }
        );
        let free = Sessions {
            phases: [SessionPhase::Open, SessionPhase::None],
            holder: None,
        };
        assert_eq!(
            free.canonical().phases,
            [SessionPhase::None, SessionPhase::Open]
        );
        assert_eq!(Sessions::NONE.distinct(), [0]);
    }

    #[test]
    fn invariant_6_holds_for_a_checkout_of_an_open_session_only() {
        let open = Sessions {
            phases: [SessionPhase::Open, SessionPhase::None],
            holder: Some(0),
        };
        assert!(open.checkout_of_an_open_session(true));
        let closed = Sessions {
            phases: [SessionPhase::Abandoned, SessionPhase::None],
            ..open
        };
        assert!(!closed.checkout_of_an_open_session(true));
        assert!(!Sessions::NONE.checkout_of_an_open_session(true));
        assert!(Sessions::NONE.checkout_of_an_open_session(false));
    }
}
