//! Add Watch: the cells that Watch Window is to follow.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use calc_skin::ModelChange;

const CELLS: FieldId = "add-watch.cells";

pub(super) static FAMILY: Family = Family {
    id: "add-watch",
    command: "classic.add-watch",
    label: "Add Watch",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "add-watch",
        title: "Add Watch",
        accept: "Add",
        tabs: vec![Tab {
            id: "add-watch",
            label: "Add Watch",
            fields: vec![Field::new(
                CELLS,
                "Select the cells that you would like to watch the value of:",
                Kind::Edit { max_length: 255 },
            )],
        }],
    },
    begin: Family::no_read,
    poll: |_, target, state| {
        let areas: Vec<_> = target.areas.iter().map(|area| super::absolute_area(*area)).collect();
        state.set_text(CELLS, areas.join(","));
        crate::Live::Ready(())
    },
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |state, target| {
        let add = state.text(CELLS).split(',')
            .map(|text| super::parse_range(text.trim(), target.sheet))
            .collect::<Option<Vec<_>>>()
            .ok_or("Reference isn't valid.")?;
        Ok(Commit::Edit(target.batch("Add Watch", ModelChange::Watch { add, remove: Vec::new() })))
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};
