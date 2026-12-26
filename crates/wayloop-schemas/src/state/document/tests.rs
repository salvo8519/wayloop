//! The contract of the state (T10b-2a): both forms stay in the rules of the contracts as
//! documents as recorded, and the rules a schema cannot state are kept by the types.

use serde_json::json;

use super::{Counted, Deadlines, Full, IssueTouched, Projection, StateDocument};
use crate::contract::{Direction, MAX_OBJECT_LEVELS, Problem, schema_as_recorded, schema_for};
use crate::event::values::SortedSet;

#[test]
fn both_forms_are_contracts_as_recorded_and_deeper_than_c4() {
    for direction in [Direction::Input, Direction::Output] {
        schema_as_recorded::<Projection>(direction).unwrap();
        schema_as_recorded::<StateDocument<Full>>(direction).unwrap();
        // The state keeps the depth of the ledger, which the four levels of C4 refuse: the
        // exemption is needed, not a convenience.
        assert_eq!(
            schema_for::<Projection>(direction).unwrap_err().problem,
            Problem::TooDeep(MAX_OBJECT_LEVELS)
        );
    }
}

#[test]
fn the_projection_holds_the_sizes_and_the_snapshot_form_the_collections() {
    let counted = serde_json::to_value(Counted::default()).unwrap();
    assert_eq!(
        counted,
        json!({"input_hashes_count": 0, "external_ids_count": 0, "segment_count": 0})
    );
    let full = serde_json::to_value(Full::default()).unwrap();
    assert_eq!(full, json!({"input_hashes": [], "external_ids": []}));
}

#[test]
fn deadlines_stop_at_two() {
    assert_eq!(Deadlines::new(2).map(Deadlines::get), Some(2));
    assert_eq!(Deadlines::new(3), None);
    assert!(serde_json::from_value::<Deadlines>(json!(3)).is_err());
    assert_eq!(
        serde_json::from_value::<Deadlines>(json!(1)).unwrap().get(),
        1
    );
}

#[test]
fn issues_are_ordered_by_number_not_by_text() {
    let nine = json!({"issue": 9, "seq": 1});
    let ten = json!({"issue": 10, "seq": 2});
    assert!(serde_json::from_value::<SortedSet<IssueTouched>>(json!([nine, ten])).is_ok());
    assert!(serde_json::from_value::<SortedSet<IssueTouched>>(json!([ten, nine])).is_err());
}
