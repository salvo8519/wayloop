//! The fold of the checklist of one issue and the rules of SPEC-0003 R64 that compare a checklist
//! event with the events before it for the same issue (#376, decided by the maintainer on
//! 2026-11-29). The fold is decision logic, so it lives in the core; the payloads, their rules of
//! one event and `CheckEvidence::fits` stay in `wayloop-schemas` (#393, decided by the maintainer
//! on 2026-11-30).

use wayloop_schemas::event::checklist::{
    ChecklistItemChecked, ChecklistItemConfirmed, ChecklistItemRefuted, ChecklistItemsDefined,
    ItemId,
};
use wayloop_schemas::event::rule;
use wayloop_schemas::state::document::{item_at, item_index};
use wayloop_schemas::state::{CyclePhase, EvidenceKind};

/// The state of one item in the fold of a checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ItemState {
    /// The phase of the item.
    phase: CyclePhase,
    /// The kind of its evidence.
    kind: EvidenceKind,
    /// Checked in the current pass.
    checked: bool,
    /// Confirmed in the current pass; only a checked item is confirmed, so a confirmed item is
    /// checked too.
    confirmed: bool,
    /// Dropped under SPEC-0002 R87: never checked, confirmed, refuted or reopened again.
    dropped: bool,
}

/// The checklist of one issue as its events define it, and the rules of SPEC-0003 R64 that
/// compare an event with the events before it (#376, decided by the maintainer on 2026-11-29).
/// The loader of the ledger is to apply the checklist events of the issue in order and report a
/// refusal with the code `event_schema` and the reason `conflict`; the current pass is to end
/// where the engine reopens items, which no checklist event records, with `apply` calling
/// [`reopen`](Self::reopen) and [`unconfirm`](Self::unconfirm) at the returns of SPEC-0002
/// (section Checklists, Later passes; R71) and [`drop_item`](Self::drop_item) under R87, so that
/// no rule here decides when a pass ends. Neither reads this fold yet: the loader and `apply`
/// read it with T6b of SPEC-0002, which covers SPEC-0003 AC73 (the order of the events); until
/// then only the contract tests (`tests/event_contracts.rs`) use it, and the reopen and the drop
/// of R87 are built on the state of the issue (`state::apply`). Each lookup is by the number of
/// the identifier, so the work is linear in the events.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Checklist {
    /// The items by number: the item `C<k>` at index `k - 1`.
    items: Vec<ItemState>,
}

impl Checklist {
    /// The next free identifier of the issue; `None` once every number up to the greatest `u32`
    /// is taken, when every further definition is refused.
    #[must_use]
    pub fn next_id(&self) -> Option<ItemId> {
        self.id_after(0)
    }

    /// The identifier `offset` places after the next free one, when it exists.
    fn id_after(&self, offset: usize) -> Option<ItemId> {
        item_at(self.items.len().checked_add(offset)?)
    }

    /// The state of the item `id`, when it is defined.
    fn item(&mut self, id: ItemId) -> Option<&mut ItemState> {
        self.items.get_mut(item_index(id))
    }

    /// The state of the item `id` when it is defined and not dropped.
    fn live(&mut self, id: ItemId) -> Result<&mut ItemState, &'static str> {
        let item = self
            .item(id)
            .ok_or("an item is checked, confirmed or refuted only once it is defined")?;
        if item.dropped {
            return Err("an item dropped under SPEC-0002 R87 is not checked, confirmed or refuted");
        }
        Ok(item)
    }

    /// Applies a definition: its identifiers are the next free ones of the issue, in order.
    /// Every identifier is checked before any item is added, so a refused definition leaves the
    /// checklist as it was.
    ///
    /// # Errors
    ///
    /// The rule of R64 it breaks: an identifier already defined, or other than the next free.
    pub fn define(&mut self, event: &ChecklistItemsDefined) -> Result<(), &'static str> {
        let in_order = event
            .items
            .iter()
            .enumerate()
            .all(|(offset, item)| self.id_after(offset) == Some(item.id));
        rule(
            in_order,
            "an item is defined once, with the next free identifier of the issue",
        )?;
        self.items.extend(event.items.iter().map(|item| ItemState {
            phase: item.target.phase,
            kind: item.target.kind,
            checked: false,
            confirmed: false,
            dropped: false,
        }));
        Ok(())
    }

    /// Applies a check: the item is defined, its evidence has the form of its kind, and only a
    /// derived `command` item of the phase `review` is checked without an agent.
    ///
    /// # Errors
    ///
    /// The rule of R64 it breaks.
    pub fn check(&mut self, event: &ChecklistItemChecked) -> Result<(), &'static str> {
        let item = self.live(event.item)?;
        rule(
            event.evidence.fits(item.kind),
            "the evidence of a check has the form of the kind of the item",
        )?;
        rule(
            event.by.is_some()
                || (item.kind == EvidenceKind::Command && item.phase == CyclePhase::Review),
            "only a command item of the phase review is checked without an agent",
        )?;
        item.checked = true;
        Ok(())
    }

    /// Applies a confirmation: the item is checked in the current pass.
    ///
    /// # Errors
    ///
    /// The rule of R64 it breaks.
    pub fn confirm(&mut self, event: &ChecklistItemConfirmed) -> Result<(), &'static str> {
        let item = self.live(event.item)?;
        rule(
            item.checked,
            "an item is confirmed only once it is checked in the current pass",
        )?;
        item.confirmed = true;
        Ok(())
    }

    /// Applies a refutation: the item is checked in the current pass, confirmed or not, since a
    /// confirmed item is checked. The items it reopens are reopened by `apply` (SPEC-0002 R71).
    ///
    /// # Errors
    ///
    /// The rule of R64 it breaks.
    pub fn refute(&mut self, event: &ChecklistItemRefuted) -> Result<(), &'static str> {
        let item = self.live(event.item)?;
        rule(
            item.checked,
            "an item is refuted only while it is checked or confirmed in the current pass",
        )
    }

    /// Reopens the item `id` for a new pass: neither checked nor confirmed; a dropped item is
    /// never reopened (SPEC-0002, Later passes, R87).
    pub fn reopen(&mut self, id: ItemId) {
        if let Some(item) = self.item(id).filter(|item| !item.dropped) {
            item.checked = false;
            item.confirmed = false;
        }
    }

    /// Sets the item `id` back to checked, not confirmed, for a return to `verify` without an
    /// attempt (SPEC-0002, Later passes); a dropped item is left as it is.
    pub fn unconfirm(&mut self, id: ItemId) {
        if let Some(item) = self.item(id).filter(|item| !item.dropped) {
            item.confirmed = false;
        }
    }

    /// Drops the item `id`, whatever its state, when the policy removes its check (SPEC-0002
    /// R87).
    pub fn drop_item(&mut self, id: ItemId) {
        if let Some(item) = self.item(id) {
            item.dropped = true;
        }
    }
}
