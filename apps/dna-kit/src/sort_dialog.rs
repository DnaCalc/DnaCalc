//! The Classic Sort family uses published worksheet values and the shared review seam.

use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::grid::{Area, Key};
use calc_skin::{Interest, ModelChange, RowSort, address, query};
use dna_skin_runtime::client::Watch;
use leptos::prelude::*;

pub const OPEN: &str = "classic.sort";
const REVIEW: FieldId = "sort.review";
const HEADER: FieldId = "sort.header";
const LEVELS: FieldId = "sort.levels";
const CASE_SENSITIVE: FieldId = "sort.case-sensitive";

#[derive(Clone, Copy, Default)]
struct SortDialog {
    levels: RwSignal<Vec<RowSort>>,
    headings: RwSignal<Option<Watch<query::Cells>>>,
}

pub static FAMILY: Family = Family {
    id: "sort",
    command: OPEN,
    label: "Sort",
    chords: &[],
    when: "mode:ready && writable",
    target,
    spec,
    begin: start,
    poll: Family::ready,
    end: stop,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: review,
    custom: sort_levels,
    commit: |_, _| Ok(Commit::Press(REVIEW)),
    done: Family::no_done,
    modal: true,
};

fn target(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    if target.areas.len() != 1 {
        return Err("Select one rectangular range to sort.".into());
    }
    Ok(target)
}

fn spec(_: &Target) -> Spec {
    Spec {
        id: FAMILY.id,
        title: FAMILY.label,
        accept: "Review sort",
        tabs: vec![Tab {
            id: "sort",
            label: "Sort",
            fields: vec![
                Field::new(HEADER, "My data has &headers", Kind::Check),
                Field::new(LEVELS, "", Kind::Custom),
                Field::new(CASE_SENSITIVE, "&Case sensitive", Kind::Check),
            ],
        }],
    }
}

fn start(session: Session, target: &Target) {
    let dialog = session.local::<SortDialog>();
    let Area(first, last) = target.areas[0];
    let header = Area(first, Key(first.0, first.1, first.2, last.3));
    dialog.headings.set(Some(session.watch(query::Cells {
        interest: Interest::Area(header),
    })));
    dialog.levels.set(vec![RowSort {
        column: 0,
        descending: false,
    }]);
}

fn stop(session: Session) {
    let dialog = session.local::<SortDialog>();
    if let Some(watch) = dialog.headings.get_untracked() {
        session.unwatch(watch);
    }
    dialog.headings.set(None);
    dialog.levels.set(Vec::new());
}

fn review(session: Session, state: &State, field: FieldId) {
    if field != REVIEW {
        return;
    }
    let Some(target) = dialog::target(session) else {
        return;
    };
    let change = ModelChange::SortRows {
        selected: target.areas[0],
        keys: session.local::<SortDialog>().levels.get_untracked(),
        header: state.flag(HEADER) == Some(true),
        case_sensitive: state.flag(CASE_SENSITIVE) == Some(true),
    };
    if let Err(message) =
        dialog::complete(session, Commit::Review(target.batch("Sort rows", change)))
    {
        dialog::say(session, message);
    }
}

fn sort_levels(session: Session, _: FieldId) -> AnyView {
    let Some(target) = dialog::target(session) else {
        return ().into_any();
    };
    let dialog = session.local::<SortDialog>();
    let Area(first, last) = target.areas[0];
    let columns = last.3 - first.3 + 1;
    let labels = Memo::new(move |_| {
        let mut labels: Vec<_> = (first.3..=last.3)
            .map(|column| format!("Column {}", address::column_letters(column)))
            .collect();
        if dialog::read(session, |state| state.flag(HEADER)) == Some(Some(true))
            && let Some(watch) = dialog.headings.get()
            && let Live::Ready(header) = session.read(watch)
        {
            for cell in header.body.cells {
                if let Some(index) = cell.at.3.checked_sub(first.3)
                    && let Some(label) = labels.get_mut(index as usize)
                    && !cell.text.is_empty()
                {
                    *label = cell.text;
                }
            }
        }
        labels
    });
    let level_count = move || dialog.levels.with(Vec::len);
    let full = move || level_count() >= columns.min(32) as usize;
    view! {
        <div class="dna-dialog-fields">
            <For each=move || 0..level_count() key=|index| *index
                children=move |index| sort_level(dialog.levels, index, labels) />
            <button type="button" data-dnacalc="classic-sort-add-level" disabled=full
                on:keydown=keep_button_enter
                on:click=move |_| dialog.levels.update(|levels| {
                    if let Some(column) = (0..columns).find(|column| levels.iter().all(|key| key.column != *column)) {
                        levels.push(RowSort { column, descending: false });
                    }
                })>"Add Level"</button>
        </div>
    }.into_any()
}

fn keep_button_enter(event: leptos::ev::KeyboardEvent) {
    if event.key() == "Enter" {
        event.stop_propagation();
    }
}

fn sort_level(
    levels: RwSignal<Vec<RowSort>>,
    index: usize,
    labels: Memo<Vec<String>>,
) -> impl IntoView {
    let key = move || levels.with(|levels| levels.get(index).copied());
    view! {
        <div class="dna-sort-level">
            <label>{if index == 0 { "Sort by" } else { "Then by" }}
                <select data-dnacalc="classic-sort-key"
                    prop:value=move || key().map_or_else(String::new, |key| key.column.to_string())
                    on:change=move |event| {
                        if let Ok(column) = event_target_value(&event).parse::<u32>() {
                            levels.update(|levels| {
                                if let Some(key) = levels.get_mut(index) {
                                    key.column = column;
                                }
                            });
                        }
                    }>
                    {move || labels.get().into_iter().enumerate().map(|(column, label)| view! {
                        <option value=column.to_string()
                            selected=move || key().is_some_and(|key| key.column as usize == column)
                            disabled=move || levels.with(|levels| levels.iter().enumerate()
                                .any(|(i, key)| i != index && key.column as usize == column))>{label}</option>
                    }).collect_view()}
                </select>
            </label>
            <label>"Order"
                <select prop:value=move || if key().is_some_and(|key| key.descending) { "descending" } else { "ascending" }
                    on:change=move |event| levels.update(|levels| {
                        if let Some(key) = levels.get_mut(index) {
                            key.descending = event_target_value(&event) == "descending";
                        }
                    })>
                    <option value="ascending">"Ascending"</option>
                    <option value="descending">"Descending"</option>
                </select>
            </label>
            <button type="button" disabled=move || levels.with(|levels| levels.len() < 2)
                on:keydown=keep_button_enter
                on:click=move |_| levels.update(|levels| {
                    if levels.len() > 1 && index < levels.len() {
                        levels.remove(index);
                    }
                })>"Remove level"</button>
        </div>
    }
}
