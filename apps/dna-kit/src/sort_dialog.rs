//! The Classic Sort family uses published worksheet values and the shared review seam.

use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{fill_lists, InputMode, Live, Seam, Session, ViewCommand};
use calc_skin::grid::{Area, Key};
use calc_skin::{Interest, ModelChange, Refusal, RowSort, SpecialCells, address, query};
use dna_skin_runtime::client::Watch;
use leptos::prelude::*;

pub const ASCENDING: &str = "classic.sort-ascending";
pub const DESCENDING: &str = "classic.sort-descending";
pub const OPEN: &str = "classic.sort";
const REVIEW: FieldId = "sort.review";
const HEADER: FieldId = "sort.header";
const LEVELS: FieldId = "sort.levels";
const CASE_SENSITIVE: FieldId = "sort.case-sensitive";

/// One line of the dialog: a column, and its direction or the list that orders its texts.
#[derive(Clone, PartialEq)]
struct Level {
    sort: RowSort,
    order: Vec<String>,
}

impl From<RowSort> for Level {
    fn from(sort: RowSort) -> Self {
        Self { sort, order: Vec::new() }
    }
}

/// The lists a level can sort by: the user's own, then the days and months.
fn orders(session: Session) -> Vec<Vec<String>> {
    fill_lists::own(session).into_iter()
        .chain(fill_lists::BUILT_IN.iter().map(|list| list.iter().map(|&word| word.to_owned()).collect()))
        .collect()
}

#[derive(Clone, Copy, Default)]
struct SortDialog {
    levels: RwSignal<Vec<Level>>,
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

pub fn commands(view: &crate::view::Scope, session: Session) -> [ViewCommand; 2] {
    [(ASCENDING, "Sort Ascending", false), (DESCENDING, "Sort Descending", true)]
        .map(|(id, label, descending)| {
            ViewCommand::new(view, id, label, &[], move |_| quick_sort(session, descending))
                .when(FAMILY.when)
        })
}

fn active_key(target: &Target, descending: bool) -> RowSort {
    RowSort { column: target.active.3 - target.areas[0].0.3, descending }
}

fn sort_batch(target: &Target, levels: Vec<Level>, header: bool, case_sensitive: bool) -> calc_skin::Batch {
    let ordered = levels.iter().any(|level| !level.order.is_empty());
    let (keys, orders): (Vec<_>, Vec<_>) = levels.into_iter().map(|level| (level.sort, level.order)).unzip();
    target.batch("Sort rows", ModelChange::SortRows {
        selected: target.areas[0], keys, header, case_sensitive, orders: if ordered { orders } else { Vec::new() },
    })
}

/// Sorts the rows below the header of a filtered range by the column of the active cell.
pub fn sort_column(session: Session, mut target: Target, area: Area, descending: bool) -> Result<(), String> {
    if area.1.2 <= area.0.2 + 1 {
        return Err("Select at least two rows to sort.".into());
    }
    target.areas = vec![area];
    session.submit_for_review(sort_batch(&target, vec![active_key(&target, descending).into()], true, false));
    Ok(())
}

/// Opens Sort over a filtered range, whose first row is its header.
pub fn open_over(session: Session, mut target: Target, area: Area) -> Result<(), String> {
    let key = area.0.3..=area.1.3;
    let first = key.contains(&target.active.3).then(|| target.active.3 - area.0.3).unwrap_or(0);
    target.areas = vec![area];
    dialog::open_with_target(session, &FAMILY, || Ok(target))?;
    dialog::change(session, HEADER, dialog::Value::Flag(Some(true)));
    session.local::<SortDialog>().levels.set(vec![RowSort { column: first, descending: false }.into()]);
    Ok(())
}

fn quick_sort(session: Session, descending: bool) -> Result<(), String> {
    let mut target = target(session)?;
    let Area(first, last) = target.areas[0];
    if first != last {
        if first.2 == last.2 {
            return Err("Select at least two rows to sort.".into());
        }
        session.submit_for_review(sort_batch(&target, vec![active_key(&target, descending).into()], false, false));
        return Ok(());
    }

    // When only a cell was selected, confirm the expanded region and the
    // header choice in Sort before offering the same review as an explicit range.
    let stamp = session.stamp();
    let view = session.view();
    let selection = session.selection();
    session.ask_once(query::SpecialCellsOf {
        areas: target.areas.clone(), active: target.active, kind: SpecialCells::CurrentRegion,
    }, move |result| {
        if session.stamp() != stamp || session.view() != view || session.selection() != selection
            || session.mode() != InputMode::Ready || !matches!(session.seam(), Seam::Idle)
            || dialog::open(session).is_some()
        {
            return;
        }
        let region = match result {
            Ok(answer) if Some(answer.stamp) == stamp => answer.body,
            Ok(_) => return,
            Err(why) => return session.refuse(why),
        };
        let [Area(start, end)] = region.areas.as_slice() else { return };
        if start.2 == end.2 || !(start.3..=end.3).contains(&target.active.3) {
            return session.refuse(Refusal::Invalid { reason: "Select at least two rows to sort.".into() });
        }
        target.areas = region.areas;
        let key = active_key(&target, descending);
        match dialog::open_with_target(session, &FAMILY, || Ok(target)) {
            Ok(()) => session.local::<SortDialog>().levels.set(vec![key.into()]),
            Err(reason) => session.refuse(Refusal::Invalid { reason }),
        }
    });
    Ok(())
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
    }.into()]);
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
    let batch = sort_batch(
        &target,
        session.local::<SortDialog>().levels.get_untracked(),
        state.flag(HEADER) == Some(true),
        state.flag(CASE_SENSITIVE) == Some(true),
    );
    if let Err(message) = dialog::complete(session, Commit::Review(batch)) {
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
            <span data-dnacalc="classic-sort-range">{crate::dialogs::absolute_area(target.areas[0])}</span>
            <For each=move || 0..level_count() key=|index| *index
                children=move |index| sort_level(session, dialog.levels, index, labels) />
            <button type="button" data-dnacalc="classic-sort-add-level" disabled=full
                on:keydown=keep_button_enter
                on:click=move |_| dialog.levels.update(|levels| {
                    if let Some(column) = (0..columns).find(|column| levels.iter().all(|level| level.sort.column != *column)) {
                        levels.push(RowSort { column, descending: false }.into());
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
    session: Session,
    levels: RwSignal<Vec<Level>>,
    index: usize,
    labels: Memo<Vec<String>>,
) -> impl IntoView {
    let key = move || levels.with(|levels| levels.get(index).map(|level| level.sort));
    let lists = orders(session);
    let order = {
        let lists = lists.clone();
        move || levels.with(|levels| levels.get(index).map_or_else(String::new, |level| {
            match lists.iter().position(|list| !level.order.is_empty() && *list == level.order) {
                Some(list) => format!("list-{list}"),
                None if level.sort.descending => "descending".into(),
                None => "ascending".into(),
            }
        }))
    };
    let choices: Vec<_> = lists.iter().enumerate()
        .map(|(index, list)| view! { <option value=format!("list-{index}")>{list.join(", ")}</option> })
        .collect();
    view! {
        <div class="dna-sort-level">
            <label>{if index == 0 { "Sort by" } else { "Then by" }}
                <select data-dnacalc="classic-sort-key"
                    prop:value=move || key().map_or_else(String::new, |key| key.column.to_string())
                    on:change=move |event| {
                        if let Ok(column) = event_target_value(&event).parse::<u32>() {
                            levels.update(|levels| {
                                if let Some(key) = levels.get_mut(index) {
                                    key.sort.column = column;
                                }
                            });
                        }
                    }>
                    {move || labels.get().into_iter().enumerate().map(|(column, label)| view! {
                        <option value=column.to_string()
                            selected=move || key().is_some_and(|key| key.column as usize == column)
                            disabled=move || levels.with(|levels| levels.iter().enumerate()
                                .any(|(i, key)| i != index && key.sort.column as usize == column))>{label}</option>
                    }).collect_view()}
                </select>
            </label>
            <label>"Order"
                <select data-dnacalc="classic-sort-order" prop:value=order
                    on:change=move |event| levels.update(|levels| {
                        if let Some(key) = levels.get_mut(index) {
                            let chosen = event_target_value(&event);
                            key.sort.descending = chosen == "descending";
                            key.order = chosen.strip_prefix("list-").and_then(|list| lists.get(list.parse::<usize>().ok()?).cloned())
                                .unwrap_or_default();
                        }
                    })>
                    <option value="ascending">"Ascending"</option>
                    <option value="descending">"Descending"</option>
                    {choices}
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
