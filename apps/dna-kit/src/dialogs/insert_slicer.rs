//! Insert Slicers: the columns of a table that get buttons to filter it.

use super::table_design::{self, selected_table};
use crate::dialog::piece::{self, Piece};
use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Own, Spec, Tab};
use crate::{Live, Session};
use calc_skin::ModelChange;
use calc_skin::grid::{Area, Key};
use leptos::prelude::*;

const COLUMNS: FieldId = "insert-slicer.columns";
const INSERT: FieldId = "insert-slicer.insert";

pub(super) static FAMILY: Family = Family {
    id: "insert-slicer",
    command: "classic.insert-slicer",
    label: "Insert Slicer",
    chords: &[],
    when: "mode:ready && writable",
    target: table_design::target,
    spec: |_| Spec {
        id: "insert-slicer",
        title: "Insert Slicers",
        accept: "OK",
        tabs: vec![Tab {
            id: "insert-slicer",
            label: "Insert Slicers",
            fields: vec![Field::new(COLUMNS, "", Kind::Own(&LIST))],
        }],
    },
    begin: |session, _| {
        let names = selected_table(session).map(|table| table.columns).unwrap_or_default();
        let local = session.local::<Local>();
        local.chosen.set(vec![false; names.len()]);
        local.names.set(names);
    },
    poll: |_, _, _| Live::Ready(()),
    end: |_| {},
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: |session, _, field| {
        if field == INSERT {
            insert(session);
        }
    },
    commit: |_, _| Ok(Commit::Press(INSERT)),
    done: |_, _, _| {},
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Local {
    names: RwSignal<Vec<String>>,
    chosen: RwSignal<Vec<bool>>,
}

fn insert(session: Session) {
    let Some(target) = dialog::target(session) else { return };
    let columns: Vec<u32> =
        session.local::<Local>().chosen.with_untracked(|chosen| (0..).zip(chosen).filter(|(_, on)| **on).map(|(column, _)| column).collect());
    // Beside the table, near the active cell.
    let (Area(first, last), at) = (target.areas[0], target.active);
    let corner = Key(at.0, at.1, at.2.saturating_sub(3).max(first.2), (last.3 + 2).min(16_384));
    let commit = if columns.is_empty() {
        Commit::Nothing
    } else {
        Commit::Edit(target.batch("Insert Slicers", ModelChange::InsertSlicers { at, columns, corner }))
    };
    if let Err(reason) = dialog::complete(session, commit) {
        dialog::say(session, reason);
    }
}

static LIST: Own = Own {
    hear: |session, event| piece::check(event, session.local::<Local>().chosen),
    ..Own::drawn(|session| {
        let local = session.local::<Local>();
        let names = local.names.get();
        local.chosen.with(|chosen| piece::checks("Columns:", "insert-slicer-column", &names, chosen))
    })
};
