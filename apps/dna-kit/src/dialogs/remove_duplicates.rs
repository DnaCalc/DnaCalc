//! Remove Duplicates: the columns to compare, whether the first row holds headings, and what was removed.

use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::grid::Area;
use calc_skin::{ModelChange, address, query};
use leptos::prelude::*;

const SELECT_ALL: FieldId = "remove-duplicates.select-all";
const UNSELECT_ALL: FieldId = "remove-duplicates.unselect-all";
const HEADER: FieldId = "remove-duplicates.header";
const COLUMNS: FieldId = "remove-duplicates.columns";
const REMOVE: FieldId = "remove-duplicates.remove";

pub(super) static FAMILY: Family = Family {
    id: "remove-duplicates",
    command: "classic.remove-duplicates",
    label: "Remove Duplicates",
    chords: &[],
    when: "mode:ready && writable",
    target,
    spec: |_| Spec {
        id: "remove-duplicates",
        title: "Remove Duplicates",
        accept: "OK",
        tabs: vec![Tab {
            id: "remove-duplicates",
            label: "Remove Duplicates",
            fields: vec![
                Field::new(SELECT_ALL, "Select &All", Kind::Button),
                Field::new(UNSELECT_ALL, "&Unselect All", Kind::Button),
                Field::new(HEADER, "&My data has headers", Kind::Check),
                Field::new(COLUMNS, "", Kind::Custom),
            ],
        }],
    },
    begin,
    poll,
    end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act,
    custom: columns,
    commit: |_, _| Ok(Commit::Press(REMOVE)),
    done: |session, _, _| {
        if let Some(message) = session.local::<Local>().message.try_update(Option::take).flatten() {
            session.say(message);
        }
    },
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Local {
    range: RwSignal<Option<Watch<query::DuplicatesIn>>>,
    /// Whether each column of the range is compared.
    chosen: RwSignal<Vec<bool>>,
    /// What is told once the dialog has closed.
    message: RwSignal<Option<String>>,
}

fn target(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    if target.areas.len() != 1 {
        return Err("Select one rectangular range to remove duplicates from.".into());
    }
    Ok(target)
}

fn begin(session: Session, target: &Target) {
    let local = session.local::<Local>();
    local.message.set(None);
    local.chosen.set(Vec::new());
    local.range.set(Some(session.watch(query::DuplicatesIn { selected: target.areas[0], columns: Vec::new(), header: None })));
}

fn poll(session: Session, _: &Target, state: &mut State) -> Live<()> {
    let local = session.local::<Local>();
    let Some(watch) = local.range.get() else { return Live::Loading };
    match session.read(watch) {
        Live::Ready(answer) => {
            state.set_flag(HEADER, answer.body.header);
            local.chosen.set(vec![true; answer.body.first_row.len()]);
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn end(session: Session) {
    if let Some(watch) = session.local::<Local>().range.try_update(Option::take).flatten() {
        session.unwatch(watch);
    }
}

fn act(session: Session, state: &State, field: FieldId) {
    let local = session.local::<Local>();
    match field {
        SELECT_ALL | UNSELECT_ALL => local.chosen.update(|chosen| chosen.fill(field == SELECT_ALL)),
        REMOVE => {
            let Some(target) = dialog::target(session) else { return };
            let columns: Vec<u32> =
                local.chosen.with_untracked(|chosen| (0..).zip(chosen).filter(|(_, on)| **on).map(|(column, _)| column).collect());
            if columns.is_empty() {
                return dialog::say(session, "Select one or more columns that contain duplicates.".into());
            }
            let (selected, header) = (target.areas[0], state.flag(HEADER));
            session.ask_once(query::DuplicatesIn { selected, columns: columns.clone(), header }, move |answer| {
                if dialog::target(session).as_ref() != Some(&target) {
                    return;
                }
                let found = match answer {
                    Ok(answer) => answer.body,
                    Err(reason) => return dialog::say(session, crate::refusal_text(reason)),
                };
                let (message, commit) = match found.removed {
                    0 => ("No duplicate values found.".to_owned(), Commit::Nothing),
                    removed => (
                        format!("{removed} duplicate values found and removed; {} unique values remain.", found.remaining),
                        Commit::Edit(target.batch("Remove Duplicates", ModelChange::RemoveDuplicates { selected, columns, header })),
                    ),
                };
                local.message.set(Some(message));
                if let Err(reason) = dialog::complete(session, commit) {
                    dialog::say(session, reason);
                }
            });
        }
        _ => {}
    }
}

/// One box for each column, named by its heading or its letter.
fn columns(session: Session, _: FieldId) -> AnyView {
    let local = session.local::<Local>();
    let names = Memo::new(move |_| {
        let Some(Live::Ready(answer)) = local.range.get().map(|watch| session.read(watch)) else { return Vec::new() };
        let headings = dialog::read(session, |state| state.flag(HEADER)) == Some(Some(true));
        let Area(first, _) = answer.body.area;
        (first.3..)
            .zip(answer.body.first_row)
            .map(|(column, text)| match text {
                text if headings && !text.is_empty() => text,
                _ => format!("Column {}", address::column_letters(column)),
            })
            .collect::<Vec<_>>()
    });
    view! {
        <fieldset class="dna-column-choices">
            <legend>"Columns"</legend>
            {move || names.get().into_iter().enumerate().map(|(index, name)| view! {
                <label>
                    <input type="checkbox" data-dnacalc="remove-duplicates-column"
                        prop:checked=move || local.chosen.with(|chosen| chosen.get(index).copied().unwrap_or(false))
                        on:change=move |event| {
                            let on = event_target_checked(&event);
                            local.chosen.update(|chosen| if let Some(one) = chosen.get_mut(index) { *one = on; });
                        }/>
                    {name}
                </label>
            }).collect_view()}
        </fieldset>
    }.into_any()
}
