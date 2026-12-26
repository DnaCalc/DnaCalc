//! Insert Slicers: the columns of a table, or the fields of a PivotTable, that get buttons to filter it. Report
//! Connections: the PivotTables that the selected slicer filters.

use super::table_design::{self, selected_table};
use crate::dialog::piece;
use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Own, Spec, Tab, Target};
use crate::pivots::ActivePivot;
use crate::{Live, Session, Watch};
use calc_skin::grid::{Area, Key};
use calc_skin::{ModelChange, Refusal, query};
use leptos::prelude::*;

const COLUMNS: FieldId = "insert-slicer.columns";
const INSERT: FieldId = "insert-slicer.insert";

pub(super) static FAMILY: Family = Family {
    id: "insert-slicer",
    command: "classic.insert-slicer",
    label: "Insert Slicer",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        let Some(pivot) = session.local::<ActivePivot>().0.get() else { return table_design::target(session) };
        let mut target = Target::selection(session)?;
        target.areas = vec![pivot.area];
        Ok(target)
    },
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
        let local = session.local::<Local>();
        // A calculated field has no items of its own.
        let pivot = session.local::<ActivePivot>().0.get_untracked().map(|pivot| {
            (0..).zip(&pivot.fields).filter(|(_, field)| field.formula.is_none()).map(|(at, field)| (at, field.name.clone())).unzip::<u32, String, Vec<_>, Vec<_>>()
        });
        local.heading.set(if pivot.is_some() { "Fields:" } else { "Columns:" });
        let (places, names) = pivot.unwrap_or_else(|| {
            let names = selected_table(session).map(|table| table.columns).unwrap_or_default();
            ((0..names.len() as u32).collect(), names)
        });
        local.places.set(places);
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
    /// The place of each name in the data.
    places: RwSignal<Vec<u32>>,
    heading: RwSignal<&'static str>,
    chosen: RwSignal<Vec<bool>>,
}

fn insert(session: Session) {
    let Some(target) = dialog::target(session) else { return };
    let local = session.local::<Local>();
    let columns: Vec<u32> = local.places.get_untracked().into_iter().zip(local.chosen.get_untracked()).filter(|(_, on)| *on).map(|(place, _)| place).collect();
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
        local.chosen.with(|chosen| piece::checks(local.heading.get(), "insert-slicer-column", &names, chosen))
    })
};

const PIVOTS: FieldId = "slicer-connections.pivots";
const CONNECT: FieldId = "slicer-connections.connect";

pub(super) static CONNECTIONS: Family = Family {
    id: "slicer-connections",
    command: "classic.slicer-connections",
    label: "Report Connections",
    chords: &[],
    when: "mode:object && writable",
    target: Target::sheet,
    spec: |_| Spec {
        id: "slicer-connections",
        title: "Report Connections",
        accept: "OK",
        tabs: vec![Tab {
            id: "slicer-connections",
            label: "Report Connections",
            fields: vec![Field::new(PIVOTS, "", Kind::Own(&PIVOT_LIST))],
        }],
    },
    begin: |session, target| {
        session.local::<Connections>().watch.set(Some(session.watch(query::Objects { sheet: target.sheet })));
    },
    poll: |session, _, _| read_connections(session),
    end: |session| {
        if let Some(watch) = session.local::<Connections>().watch.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: |session, _, field| {
        if field == CONNECT {
            connect(session);
        }
    },
    commit: |_, _| Ok(Commit::Press(CONNECT)),
    done: |_, _, _| {},
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Connections {
    watch: RwSignal<Option<Watch<query::Objects>>>,
    slicer: RwSignal<u32>,
    names: RwSignal<Vec<String>>,
    pivots: RwSignal<Vec<Key>>,
    chosen: RwSignal<Vec<bool>>,
}

fn read_connections(session: Session) -> Live<()> {
    let local = session.local::<Connections>();
    let refused = |reason: &str| Live::Refused(Refusal::Excel { reason: reason.into() });
    let objects = match local.watch.get().map(|watch| session.read(watch)) {
        Some(Live::Ready(answer)) => answer.body,
        Some(Live::Refused(reason)) => return Live::Refused(reason),
        _ => return Live::Loading,
    };
    let selection = session.selection();
    let names = selection.as_ref().and_then(|selection| selection.target.object_names()).map(|(_, names)| names).unwrap_or_default();
    let chosen = objects.drawings.iter().find(|drawing| names.len() == 1 && drawing.name == names[0])
        .and_then(|drawing| Some((drawing.id, drawing.slicer.as_ref()?)));
    let Some((id, slicer)) = chosen else { return refused("Select one slicer.") };
    if slicer.pivots.is_empty() {
        return refused("This slicer filters a table, which can't be exchanged for another.");
    }
    local.slicer.set(id);
    local.names.set(slicer.pivots.iter().map(|pivot| pivot.name.clone()).collect());
    local.pivots.set(slicer.pivots.iter().map(|pivot| pivot.at).collect());
    local.chosen.set(slicer.pivots.iter().map(|pivot| pivot.connected).collect());
    Live::Ready(())
}

fn connect(session: Session) {
    let Some(target) = dialog::target(session) else { return };
    let local = session.local::<Connections>();
    let pivots = local.pivots.get_untracked().into_iter().zip(local.chosen.get_untracked()).filter(|(_, on)| *on).map(|(at, _)| at).collect();
    let change = ModelChange::ConnectSlicer { sheet: target.sheet, slicer: local.slicer.get_untracked(), pivots };
    if let Err(reason) = dialog::complete(session, Commit::Edit(target.batch("Report Connections", change))) {
        dialog::say(session, reason);
    }
}

static PIVOT_LIST: Own = Own {
    hear: |session, event| piece::check(event, session.local::<Connections>().chosen),
    ..Own::drawn(|session| {
        let local = session.local::<Connections>();
        let names = local.names.get();
        local.chosen.with(|chosen| piece::checks("PivotTables:", "slicer-connection", &names, chosen))
    })
};
