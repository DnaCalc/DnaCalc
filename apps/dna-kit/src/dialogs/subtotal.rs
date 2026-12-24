//! Subtotal: the column whose changes make the groups, what is worked out, the columns that get it, and Remove All.

use crate::dialog::piece;
use crate::dialog::{self, Choice, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::grid::Area;
use calc_skin::{ModelChange, SubtotalFunction, address, query};
use leptos::prelude::*;

const BY: FieldId = "subtotal.by";
const FUNCTION: FieldId = "subtotal.function";
const COLUMNS: FieldId = "subtotal.columns";
const REPLACE: FieldId = "subtotal.replace";
const PAGE_BREAKS: FieldId = "subtotal.page-breaks";
const BELOW: FieldId = "subtotal.below";
const REMOVE_ALL: FieldId = "subtotal.remove-all";
const ADD: FieldId = "subtotal.add";

pub(super) static FAMILY: Family = Family {
    id: "subtotal",
    command: "classic.subtotal",
    label: "Subtotal",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        let target = Target::selection(session)?;
        if target.areas.len() != 1 {
            return Err("Select one cell or one range of the list.".into());
        }
        Ok(target)
    },
    spec: |_| Spec {
        id: "subtotal",
        title: "Subtotal",
        accept: "OK",
        tabs: vec![Tab {
            id: "subtotal",
            label: "Subtotal",
            fields: vec![
                Field::new(BY, "&At each change in:", Kind::DropDown(Vec::new())),
                Field::new(FUNCTION, "&Use function:", Kind::DropDown(
                    SubtotalFunction::ALL.iter().map(|function| Choice::new(function.label(), function.label())).collect(),
                )),
                Field::new(COLUMNS, "", Kind::Own(&LIST)),
                Field::new(REPLACE, "Replace &current subtotals", Kind::Check),
                Field::new(PAGE_BREAKS, "&Page break between groups", Kind::Check),
                Field::new(BELOW, "&Summary below data", Kind::Check),
                Field::new(REMOVE_ALL, "&Remove All", Kind::Button),
            ],
        }],
    },
    // The first row of the list holds its labels.
    begin: |session, target| {
        let watch = session.watch(query::DuplicatesIn { selected: target.areas[0], columns: Vec::new(), header: Some(true) });
        session.local::<Local>().list.set(Some(watch));
    },
    poll,
    end: |session| {
        if let Some(watch) = session.local::<Local>().list.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act,
    commit: |_, _| Ok(Commit::Press(ADD)),
    done: |_, _, _| {},
    modal: true,
};

static LIST: Own = Own {
    hear: |session, event| piece::check(event, session.local::<Local>().chosen),
    ..Own::drawn(|session| {
        let local = session.local::<Local>();
        let names = match local.list.get().map(|watch| session.read(watch)) {
            Some(Live::Ready(answer)) => column_names(answer.body.area, answer.body.first_row),
            _ => Vec::new(),
        };
        local.chosen.with(|chosen| piece::checks("Add subtotal to:", "subtotal-column", &names, chosen))
    })
};

#[derive(Clone, Copy, Default)]
struct Local {
    list: RwSignal<Option<Watch<query::DuplicatesIn>>>,
    /// Whether each column of the list gets a subtotal.
    chosen: RwSignal<Vec<bool>>,
}

/// The columns by their labels, or their letters where the label is empty.
fn column_names(area: Area, labels: Vec<String>) -> Vec<String> {
    (area.0.3..)
        .zip(labels)
        .map(|(column, text)| if text.is_empty() { format!("Column {}", address::column_letters(column)) } else { text })
        .collect()
}

fn poll(session: Session, _: &Target, state: &mut State) -> Live<()> {
    let local = session.local::<Local>();
    let Some(watch) = local.list.get() else { return Live::Loading };
    match session.read(watch) {
        Live::Ready(answer) => {
            let names = column_names(answer.body.area, answer.body.first_row);
            // The last column is the one to add up, as Excel proposes it.
            local.chosen.set((1..=names.len()).map(|column| column == names.len() && column > 1).collect());
            state.set_choices(BY, (0..).zip(names).map(|(column, name): (u32, _)| Choice::new(column.to_string(), name)).collect());
            state.set_choice(BY, "0");
            state.set_choice(FUNCTION, SubtotalFunction::Sum.label());
            state.set_flag(REPLACE, true);
            state.set_flag(PAGE_BREAKS, false);
            state.set_flag(BELOW, true);
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn act(session: Session, state: &State, field: FieldId) {
    let Some(target) = dialog::target(session) else { return };
    let selected = target.areas[0];
    let change = match field {
        REMOVE_ALL => ModelChange::RemoveSubtotals { selected },
        ADD => {
            let columns = session.local::<Local>().chosen
                .with_untracked(|chosen| (0..).zip(chosen).filter(|(_, on)| **on).map(|(column, _)| column).collect());
            let function = SubtotalFunction::ALL.into_iter().find(|function| state.choice(FUNCTION) == Some(function.label()));
            let on = |field| state.flag(field) == Some(true);
            ModelChange::Subtotal {
                selected,
                by: state.choice(BY).and_then(|column| column.parse().ok()).unwrap_or_default(),
                function: function.unwrap_or_default(),
                columns,
                replace: on(REPLACE),
                page_breaks: on(PAGE_BREAKS),
                below: on(BELOW),
            }
        }
        _ => return,
    };
    if let Err(reason) = dialog::complete(session, Commit::Edit(target.batch("Subtotal", change))) {
        dialog::say(session, reason);
    }
}
