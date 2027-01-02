//! The Classic Sort family uses published worksheet values and the shared review seam.

use crate::dialog::piece::{BOX, BUTTON, Piece, known, picked};
use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target};
use crate::{fill_lists, InputMode, Live, Seam, Session, ViewCommand};
use calc_skin::grid::{Area, Key};
use calc_skin::{Interest, ModelChange, Refusal, RowSort, SpecialCells, address, query};
use dna_skin_runtime::client::Watch;
use dna_forms::{Event, Kind as Drawn, Value as Shown};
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
    session.submit(sort_batch(&target, vec![active_key(&target, descending).into()], true, false));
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
    // One cell of a list with a filter: the filter's range, and no row under or beside it.
    let listed = match untrack(|| session.worksheet_geometry()) {
        crate::Live::Ready(shown) => shown.body.auto_filter_areas.into_iter().find(|Area(from, to)| {
            (from.0, from.1) == (first.0, first.1) && (from.2..=to.2).contains(&first.2) && (from.3..=to.3).contains(&first.3)
        }),
        _ => None,
    };
    if first != last {
        if first.2 == last.2 {
            return Err("Select at least two rows to sort.".into());
        }
        // The row with the filter's arrows is the heading of what is selected under it, and stays.
        if listed.is_some_and(|Area(top, end)| top.2 == first.2 && last.2 <= end.2 && last.3 <= end.3) {
            return sort_column(session, target, Area(first, last), descending);
        }
        session.submit(sort_batch(&target, vec![active_key(&target, descending).into()], false, false));
        return Ok(());
    }
    if let Some(area) = listed {
        return sort_column(session, target, area, descending);
    }

    // When only a cell was selected, confirm the expanded region and the
    // header choice in Sort before offering the same review as an explicit range.
    let stamp = session.stamp();
    let view = session.view();
    let selection = session.selection();
    session.ask_in_turn_with_budget(query::SpecialCellsOf {
        areas: target.areas.clone(), active: target.active, kind: SpecialCells::CurrentRegion,
    }, crate::LIST_BUDGET, move |result| {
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
                Field::new(LEVELS, "", Kind::Own(&ROWS)),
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
    if let Err(message) = dialog::complete(session, Commit::Edit(batch)) {
        dialog::say(session, message);
    }
}

/// The columns of the range by their headings, or by their letters.
fn labels(session: Session, target: &Target) -> Vec<String> {
    let Area(first, last) = target.areas[0];
    let mut labels: Vec<_> = (first.3..=last.3).map(|column| format!("Column {}", address::column_letters(column))).collect();
    if dialog::read(session, |state| state.flag(HEADER)) == Some(Some(true))
        && let Some(watch) = session.local::<SortDialog>().headings.get()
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
}

/// The columns that a level can sort by: those that no other level sorts by.
fn free(levels: &[Level], index: usize, columns: usize) -> Vec<u32> {
    let taken = |column: u32| levels.iter().enumerate().any(|(at, level)| at != index && level.sort.column == column);
    (0..columns as u32).filter(|column| !taken(*column)).collect()
}

/// A line for each level: its column, its order and a button that removes it.
static ROWS: Own = Own {
    hear,
    ..Own::drawn(|session| {
        let mut piece = Piece::default();
        let Some(target) = dialog::target(session) else { return piece };
        let (labels, lists) = (labels(session, &target), orders(session));
        let levels = session.local::<SortDialog>().levels.get();
        piece.text("range", &crate::dialogs::absolute_area(target.areas[0]), 0., 0., false, 300.).marks = known("classic-sort-range");
        let mut y = 18.;
        for (index, level) in levels.iter().enumerate() {
            let number = |mut marks: Vec<(String, String)>, label: &str| {
                marks.push(("data-level".into(), (index + 1).to_string()));
                marks.push(("aria-label".into(), label.into()));
                marks
            };
            let by = if index == 0 { "Sort by" } else { "Then by" };
            piece.text(format!("by{index}"), by, 0., y + 3., false, 60.);
            let columns = free(&levels, index, labels.len());
            let key = piece.put(format!("key{index}"), Drawn::Drop, 40., y, 130., BOX);
            key.value = Shown::Rows(columns.iter().position(|column| *column == level.sort.column).into_iter().collect());
            key.items = columns.iter().map(|column| vec![labels[*column as usize].clone()]).collect();
            key.names = columns.iter().map(u32::to_string).collect();
            key.marks = number(known("classic-sort-key"), by);
            piece.text(format!("in{index}"), "Order", 180., y + 3., false, 40.);
            let order = piece.put(format!("order{index}"), Drawn::Drop, 210., y, 110., BOX);
            order.items = ["Ascending".to_owned(), "Descending".to_owned()].into_iter()
                .chain(lists.iter().map(|list| list.join(", "))).map(|text| vec![text]).collect();
            order.names = ["ascending".to_owned(), "descending".to_owned()].into_iter()
                .chain((0..lists.len()).map(|list| format!("list-{list}"))).collect();
            let chosen = match lists.iter().position(|list| !level.order.is_empty() && *list == level.order) {
                Some(list) => list + 2,
                None => usize::from(level.sort.descending),
            };
            order.value = Shown::Rows(vec![chosen]);
            order.marks = number(known("classic-sort-order"), "Order");
            let remove = piece.button(format!("remove{index}"), "Remove level", &mut 330., y - 1.);
            remove.enabled = levels.len() > 1;
            remove.marks = number(Vec::new(), &format!("Remove level {}", index + 1));
            y += BUTTON + 4.;
        }
        let add = piece.button("add", "Add Level", &mut 0., y + 2.);
        add.enabled = levels.len() < labels.len().min(32);
        add.marks = known("classic-sort-add-level");
        piece
    })
};

fn hear(session: Session, event: &Event) {
    let Some(target) = dialog::target(session) else { return };
    let Area(first, last) = target.areas[0];
    let columns = (last.3 - first.3 + 1) as usize;
    let index = |id: &str, name: &str| id.strip_prefix(name)?.parse::<usize>().ok();
    let lists = untrack(|| orders(session));
    session.local::<SortDialog>().levels.update(|levels| match event {
        Event::Pressed { id } if id == "add" => {
            if let Some(column) = free(levels, levels.len(), columns).first() {
                levels.push(RowSort { column: *column, descending: false }.into());
            }
        }
        Event::Pressed { id } => {
            if let Some(index) = index(id, "remove").filter(|index| levels.len() > 1 && *index < levels.len()) {
                levels.remove(index);
            }
        }
        _ => {
            let Some((id, row)) = picked(event) else { return };
            if let Some(index) = index(id, "key") {
                let column = free(levels, index, columns).get(row).copied();
                if let Some((level, column)) = levels.get_mut(index).zip(column) {
                    level.sort.column = column;
                }
            } else if let Some(level) = index(id, "order").and_then(|index| levels.get_mut(index)) {
                level.sort.descending = row == 1;
                level.order = row.checked_sub(2).and_then(|list| lists.get(list).cloned()).unwrap_or_default();
            }
        }
    });
}
