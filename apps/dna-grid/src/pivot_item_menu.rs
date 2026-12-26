//! The submenus that only the label of a PivotTable's item has: Filter, Expand/Collapse and Move, with their commands
//! (Excel 16.0.20625, dc-2y7n7).

use calc_skin::{ModelChange, PivotCell, PivotCellItem, PivotFacts, PivotGroupEdit, PivotItemEdit, PivotItemMove, PivotPlace, PivotRule, PivotTest, PivotTop, query};
use dna_kit::commands::{PivotState, StateBinding};
use dna_kit::dialog::Target;
use dna_kit::dialogs::{pivot_filter, pivot_group, pivot_sort};
use dna_kit::pivots::{FieldArea, Moved, Slot, automatic_caption, count, moved};
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;

use super::cell_menu::Entry;
use super::pivot_menu::{refuse, slot, table, with_cell};
use super::{model_batch, pivot_detail};

const MORE_SORT: &str = "grid.pivot-more-sort-options";
const CLEAR: &str = "grid.pivot-clear-item-filter";
const KEEP: &str = "grid.pivot-keep-items";
const HIDE: &str = "grid.pivot-hide-items";
const TOP: &str = "grid.pivot-top-items";
const LABELS: &str = "grid.pivot-filter-labels";
const VALUES: &str = "grid.pivot-filter-values";
const EXPAND: &str = "grid.pivot-expand-item";
const COLLAPSE: &str = "grid.pivot-collapse-item";
const EXPAND_FIELD: &str = "grid.pivot-expand-field";
const COLLAPSE_FIELD: &str = "grid.pivot-collapse-field";
/// Expand to and Collapse to, for the fields of the label's axis in their order. Eight of them are offered.
const TO: [&str; 8] = [
    "grid.pivot-detail-to-1", "grid.pivot-detail-to-2", "grid.pivot-detail-to-3", "grid.pivot-detail-to-4",
    "grid.pivot-detail-to-5", "grid.pivot-detail-to-6", "grid.pivot-detail-to-7", "grid.pivot-detail-to-8",
];
const TO_LABELS: [&str; 8] = [
    "Expand or Collapse to the First Field", "Expand or Collapse to the Second Field", "Expand or Collapse to the Third Field",
    "Expand or Collapse to the Fourth Field", "Expand or Collapse to the Fifth Field", "Expand or Collapse to the Sixth Field",
    "Expand or Collapse to the Seventh Field", "Expand or Collapse to the Eighth Field",
];
const GROUP: &str = "grid.pivot-group";
const GROUP_FIELD: &str = "grid.pivot-group-field";
const UNGROUP: &str = "grid.pivot-ungroup";
const OTHER_AXIS: &str = "grid.pivot-move-field-across";

/// The ways an item moves, and those of its field. `true` for a way back.
const ITEM_MOVES: [(&str, &str, &str, PivotItemMove, bool); 4] = [
    ("grid.pivot-item-to-beginning", "to Beginning", "Move Item to Beginning", PivotItemMove::Beginning, true),
    ("grid.pivot-item-back", "Up", "Move Item Up or Left", PivotItemMove::Back, true),
    ("grid.pivot-item-forward", "Down", "Move Item Down or Right", PivotItemMove::Forward, false),
    ("grid.pivot-item-to-end", "to End", "Move Item to End", PivotItemMove::End, false),
];
const FIELD_MOVES: [(&str, &str, &str, PivotItemMove); 4] = [
    ("grid.pivot-field-to-beginning", "to Beginning", "Move Field to Beginning", PivotItemMove::Beginning),
    ("grid.pivot-field-back", "Up", "Move Field Up or Left", PivotItemMove::Back),
    ("grid.pivot-field-forward", "Down", "Move Field Down or Right", PivotItemMove::Forward),
    ("grid.pivot-field-to-end", "to End", "Move Field to End", PivotItemMove::End),
];

/// The field whose item `cell` labels: its place on the rows or the columns, and its name.
fn field(facts: &PivotFacts, cell: &PivotCell) -> Option<(Slot, String)> {
    let field = cell.label?;
    Some((slot(facts, PivotPlace::Field(field))?, facts.fields.get(field as usize)?.name.clone()))
}

/// More Sort Options, the last entry of Sort.
pub(super) fn more_sort() -> Entry {
    (MORE_SORT, "More Sort Options…".into())
}

pub(super) fn filters(session: Session, cell: &PivotCell) -> Vec<Entry> {
    let name = table(session).and_then(|facts| Some(field(&facts, cell)?.1)).unwrap_or_default();
    vec![
        (CLEAR, format!("Clear Filter From \u{201c}{name}\u{201d}").into()),
        (KEEP, "Keep Only Selected Items".into()),
        (HIDE, "Hide Selected Items".into()),
        (TOP, "Top 10…".into()),
        (LABELS, "Label Filters…".into()),
        (VALUES, "Value Filters…".into()),
    ]
}

/// The fields on the axis of the label, without the values, and the place of its own field among them.
fn axis(facts: &PivotFacts, cell: &PivotCell) -> Option<(Vec<u32>, usize)> {
    let label = cell.label?;
    let slot = slot(facts, PivotPlace::Field(label))?;
    let places = if slot.area == FieldArea::Rows { &facts.arrangement.rows } else { &facts.arrangement.columns };
    let fields: Vec<u32> = places.iter().filter_map(|place| match place {
        PivotPlace::Field(field) => Some(*field),
        PivotPlace::Values => None,
    }).collect();
    let at = fields.iter().position(|field| *field == label)?;
    Some((fields, at))
}

pub(super) fn details(session: Session, cell: &PivotCell) -> Vec<Entry> {
    let mut entries: Vec<Entry> = [(EXPAND, "Expand"), (COLLAPSE, "Collapse"), (EXPAND_FIELD, "Expand Entire Field"), (COLLAPSE_FIELD, "Collapse Entire Field")]
        .map(|(id, label)| (id, label.into())).to_vec();
    if let Some(facts) = table(session)
        && let Some((fields, own)) = axis(&facts, cell).filter(|(fields, _)| fields.len() > 1)
    {
        entries.extend(fields.iter().zip(TO).enumerate().map(|(at, (field, id))| {
            let name = facts.fields.get(*field as usize).map_or("", |field| &field.name);
            let way = if at <= own { "Collapse to" } else { "Expand to" };
            (id, format!("{way} \u{201c}{name}\u{201d}").into())
        }));
    }
    entries
}

pub(super) fn groups() -> [Entry; 2] {
    [(GROUP, "Group…".into()), (UNGROUP, "Ungroup…".into())]
}

/// Group, for the PivotTable at the active cell: several labels get one item over them, and one label opens the Grouping
/// window for its field.
pub(super) fn group(session: Session) -> Result<(), String> {
    let several = Target::selection(session)?.areas.iter().map(|area| (u64::from(area.1.2 - area.0.2) + 1) * (u64::from(area.1.3 - area.0.3) + 1)).sum::<u64>() > 1;
    if several { regroup(session, pivot_group::GROUP, PivotGroupEdit::Items) } else { group_field(session) }
}

pub(super) fn ungroup(session: Session) -> Result<(), String> {
    regroup(session, pivot_group::UNGROUP, PivotGroupEdit::Ungroup)
}

fn regroup(session: Session, undo: &'static str, edit: PivotGroupEdit) -> Result<(), String> {
    with_label(session, move |at, _, stamp| {
        let Ok(Target { areas, .. }) = Target::selection(session) else { return };
        session.submit(model_batch(stamp, undo, ModelChange::GroupPivotItems { at, areas, edit }));
    })
}

fn group_field(session: Session) -> Result<(), String> {
    with_cell(session, move |cell| {
        let Some(grouping) = cell.item.and_then(|item| item.ranges) else {
            // Excel's own words, also for a single text.
            return refuse(session, "Cannot group that selection.");
        };
        let Ok(target) = Target::selection(session) else { return };
        session.local::<pivot_group::OpenGrouping>().0.set(Some(pivot_group::Label { target, grouping }));
        let _ = session.command(pivot_group::GROUPING);
    })
}

/// How a way of moving is called on the columns, where Up and Down are Left and Right.
fn way(label: &'static str, area: FieldArea) -> &'static str {
    match label {
        "Up" if area == FieldArea::Columns => "Left",
        "Down" if area == FieldArea::Columns => "Right",
        label => label,
    }
}

pub(super) fn moves(session: Session, cell: &PivotCell) -> Vec<Entry> {
    let Some((facts, item)) = table(session).zip(cell.item.as_ref()) else { return Vec::new() };
    let Some((slot, name)) = field(&facts, cell) else { return Vec::new() };
    let mut entries: Vec<Entry> = ITEM_MOVES.iter()
        .map(|(id, label, ..)| (*id, format!("Move \u{201c}{}\u{201d} {}", item.name, way(label, slot.area)).into())).collect();
    entries.extend(FIELD_MOVES.iter().map(|(id, label, ..)| (*id, format!("Move \u{201c}{name}\u{201d} {}", way(label, slot.area)).into())));
    let across = if slot.area == FieldArea::Rows { FieldArea::Columns } else { FieldArea::Rows };
    entries.push((OTHER_AXIS, format!("Move \u{201c}{name}\u{201d} to {}", across.label()).into()));
    entries
}

/// Where the entry `command` puts the field, as the entry of its area before which it goes.
fn field_target(facts: &PivotFacts, from: Slot, command: &str) -> Option<Slot> {
    let last = count(&facts.arrangement, from.area);
    if command == OTHER_AXIS {
        let area = if from.area == FieldArea::Rows { FieldArea::Columns } else { FieldArea::Rows };
        // The names of the values stay the last of the columns.
        let places = if area == FieldArea::Rows { &facts.arrangement.rows } else { &facts.arrangement.columns };
        let at = places.iter().position(|place| *place == PivotPlace::Values).unwrap_or(places.len());
        return Some(Slot { area, at });
    }
    let (.., to) = FIELD_MOVES.iter().find(|(id, ..)| *id == command)?;
    let at = match to {
        PivotItemMove::Beginning => 0,
        PivotItemMove::Back => from.at.checked_sub(1)?,
        PivotItemMove::Forward if from.at + 1 < last => from.at + 2,
        PivotItemMove::Forward => return None,
        PivotItemMove::End => last,
    };
    Some(Slot { area: from.area, at })
}

/// Why the entry `command` is grey for `cell`.
pub(super) fn off(session: Session, cell: &PivotCell, command: &str) -> Option<&'static str> {
    let item = cell.item.clone().unwrap_or_default();
    let ends = |back: bool| if back { "It stands first." } else { "It stands last." };
    if let Some((.., back)) = ITEM_MOVES.iter().find(|(id, ..)| *id == command) {
        return match (item.back, item.forward) {
            (false, false) => Some("The item cannot take another place here."),
            (at, _) if *back && !at => Some(ends(true)),
            (_, at) if !*back && !at => Some(ends(false)),
            _ => None,
        };
    }
    if command == OTHER_AXIS || FIELD_MOVES.iter().any(|(id, ..)| *id == command) {
        let facts = table(session)?;
        let (from, _) = field(&facts, cell)?;
        let to = field_target(&facts, from, command).and_then(|to| moved(&facts, Moved::Slot(from), to));
        return to.is_none().then_some("The field stands there already.");
    }
    // An item of the innermost field closes the one above it, and asks for a field to show under it. Excel keeps Expand
    // and Collapse black where they change nothing.
    let above = || table(session).and_then(|facts| axis(&facts, cell)).is_some_and(|(_, at)| at > 0);
    match command {
        MORE_SORT if cell.label.is_none() && cell.value_sorts.is_empty() => Some("Select a row or column label or a value of the PivotTable for these options."),
        CLEAR if !item.filtered => Some("The field has no filter to clear."),
        COLLAPSE if item.expanded.is_none() && !above() => Some("There is nothing under the item to hide."),
        COLLAPSE_FIELD if item.expanded.is_none() && !above() => Some("There is nothing under the items of this field."),
        _ => None,
    }
}

/// Runs `then` with the label at the active cell: its place in the PivotTable and its field.
fn with_label(session: Session, then: impl FnOnce(calc_skin::grid::Key, u32, calc_skin::Stamp) + 'static) -> Result<(), String> {
    with_cell(session, move |cell| match (session.active(), cell.label, session.stamp()) {
        (Some(at), Some(field), Some(stamp)) => then(at, field, stamp),
        _ => refuse(session, "Select a row or column label of the PivotTable."),
    })
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let command = |id: &'static str, label: &'static str, run: fn(Session) -> Result<(), String>| {
        ViewCommand::new(view, id, label, &[], move |_| run(session)).when("mode:ready && writable").state(StateBinding::Pivot(PivotState::Any))
    };
    let edit = |id: &'static str, label: &'static str, undo: &'static str, change: PivotItemEdit| {
        ViewCommand::new(view, id, label, &[], move |_| {
            with_label(session, move |at, _, stamp| {
                let Ok(Target { areas, .. }) = Target::selection(session) else { return };
                session.submit(model_batch(stamp, undo, ModelChange::ChangePivotItems { at, areas, change }));
            })
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any))
    };
    // The dialogs of the filter arrow, for the field of the label.
    let ask = |id: &'static str, label: &'static str| {
        ViewCommand::new(view, id, label, &[], move |_| {
            with_label(session, move |at, field, stamp| {
                session.ask_once(query::PivotItemsAt { at, field: Some(field) }, move |answer| {
                    let choices = match answer {
                        Ok(answer) if session.stamp() == Some(stamp) && session.active() == Some(at) => answer.body,
                        Ok(_) => return,
                        Err(reason) => return session.refuse(reason),
                    };
                    let Ok(target) = Target::selection(session) else { return };
                    let offered = if id == LABELS { choices.by_label || choices.by_date } else { choices.by_value };
                    if !offered {
                        return refuse(session, "The field cannot be filtered this way.");
                    }
                    let (command, start) = match id {
                        LABELS if choices.by_date => (pivot_filter::DATES, PivotRule::Date { test: PivotTest::Equal, date: String::new(), upper: None, whole_days: false }),
                        LABELS => (pivot_filter::LABELS, PivotRule::Label { test: PivotTest::Equal, text: String::new(), upper: None }),
                        TOP => (pivot_filter::TOP_TEN, PivotRule::Top { measure: 0, by: PivotTop::Items, smallest: false, amount: "10".into() }),
                        _ => (pivot_filter::VALUES, PivotRule::Value { measure: 0, test: PivotTest::Equal, number: String::new(), upper: None }),
                    };
                    // The dialog opens with the filter that the field has.
                    let start = choices.rules.iter().find(|rule| std::mem::discriminant(*rule) == std::mem::discriminant(&start)).cloned().unwrap_or(start);
                    session.local::<pivot_filter::OpenArrow>().0.set(Some(pivot_filter::Arrow { target, choices, start }));
                    let _ = session.command(command);
                });
            })
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any))
    };
    let across = |id: &'static str, label: &'static str| {
        ViewCommand::new(view, id, label, &[], move |_| {
            with_cell(session, move |cell| {
                let Some(facts) = table(session) else { return refuse(session, "Select a cell of a PivotTable.") };
                let Some((from, _)) = field(&facts, &cell) else {
                    return refuse(session, "Select a row or column label of the PivotTable.");
                };
                let arrangement = field_target(&facts, from, id).and_then(|to| moved(&facts, Moved::Slot(from), to));
                let (Some(arrangement), Some(stamp)) = (arrangement, session.stamp()) else { return };
                session.submit(model_batch(stamp, "Move Field", ModelChange::ArrangePivot { at: facts.area.0, arrangement }));
            })
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any))
    };
    let mut commands = vec![
        command(MORE_SORT, "More Sort Options", more_sorts),
        ViewCommand::new(view, CLEAR, "Clear PivotTable Field Filter", &[], move |_| {
            with_label(session, move |at, field, stamp| {
                session.submit(model_batch(stamp, "Clear Filter", ModelChange::FilterPivotBy { at, field, rule: None }));
            })
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any)),
        edit(KEEP, "Keep Only Selected Items", pivot_filter::LABEL, PivotItemEdit::Keep),
        edit(HIDE, "Hide Selected Items", pivot_filter::LABEL, PivotItemEdit::Hide),
        ask(TOP, "Top 10 Items"),
        ask(LABELS, "Filter PivotTable Labels"),
        ask(VALUES, "Filter PivotTable Values"),
        // An item of the innermost field asks for the field to show under it, as a double-click does.
        command(EXPAND, "Expand Item", |session| turn(session, true)),
        command(COLLAPSE, "Collapse Item", |session| turn(session, false)),
        command(EXPAND_FIELD, "Expand Field", |session| {
            with_cell(session, move |cell| match (session.active(), cell.item) {
                (Some(at), Some(PivotCellItem { expanded: None, .. })) => pivot_detail::show(session, at),
                (Some(_), Some(_)) => change_items(session, PivotItemEdit::ExpandField(true)),
                _ => refuse(session, "Select a row or column label of the PivotTable."),
            })
        }),
        edit(COLLAPSE_FIELD, "Collapse Field", dna_kit::dialogs::pivot_detail::LABEL, PivotItemEdit::ExpandField(false)),
        command(GROUP, "Group PivotTable Items", group),
        command(GROUP_FIELD, "Group PivotTable Field", group_field),
        command(UNGROUP, "Ungroup PivotTable Items", ungroup),
        across(OTHER_AXIS, "Move Field to the Other Axis"),
    ];
    commands.extend(ITEM_MOVES.map(|(id, _, label, to, _)| edit(id, label, "Move Item", PivotItemEdit::Move(to))));
    commands.extend(TO.into_iter().enumerate().map(|(place, id)| {
        ViewCommand::new(view, id, TO_LABELS[place], &[], move |_| with_cell(session, move |cell| {
            let to = table(session).and_then(|facts| axis(&facts, &cell)?.0.get(place).copied());
            match to {
                Some(field) => change_items(session, PivotItemEdit::To(field)),
                None => refuse(session, "Select a row or column label of the PivotTable that has this field on its axis."),
            }
        }))
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any))
    }));
    commands.extend(FIELD_MOVES.map(|(id, _, label, _)| across(id, label)));
    commands
}

/// The window for the field of a label, or the one for a value.
fn more_sorts(session: Session) -> Result<(), String> {
    with_cell(session, move |cell| {
        let (Some(at), Some(stamp), Ok(target)) = (session.active(), session.stamp(), Target::selection(session)) else { return };
        if let Some(facts) = table(session).filter(|_| !cell.value_sorts.is_empty()) {
            let field = |field: u32| facts.fields.get(field as usize).map(|field| field.name.clone()).unwrap_or_default();
            let value = cell.value.and_then(|value| facts.arrangement.values.get(value as usize)).map(|value| {
                if value.caption.is_empty() { automatic_caption(&facts, value.summary, value.field) } else { value.caption.clone() }
            });
            let ways = cell.value_sorts.iter().map(|way| (field(way.field), way.clone())).collect();
            session.local::<pivot_sort::OpenValue>().0.set(Some(pivot_sort::ByValue { target, value: value.unwrap_or_default(), ways }));
            let _ = session.command(pivot_sort::SORT_BY_VALUE);
            return;
        }
        let Some(field) = cell.label else { return refuse(session, "Select a label or a value of the PivotTable.") };
        session.ask_once(query::PivotItemsAt { at, field: Some(field) }, move |answer| match answer {
            Ok(answer) if session.stamp() == Some(stamp) && session.active() == Some(at) => {
                session.local::<pivot_sort::OpenArrow>().0.set(Some(pivot_sort::Arrow { target, choices: answer.body }));
                let _ = session.command(pivot_sort::SORT);
            }
            Ok(_) => {}
            Err(reason) => session.refuse(reason),
        });
    })
}

/// Changes the items at the active cell, what shows under them included.
fn change_items(session: Session, change: PivotItemEdit) {
    let (Some(at), Some(stamp), Ok(Target { areas, .. })) = (session.active(), session.stamp(), Target::selection(session)) else { return };
    session.submit(model_batch(stamp, dna_kit::dialogs::pivot_detail::LABEL, ModelChange::ChangePivotItems { at, areas, change }));
}

/// Shows or hides what is under the item at the active cell.
fn turn(session: Session, expand: bool) -> Result<(), String> {
    with_cell(session, move |cell| match (session.active(), cell.item.clone()) {
        (Some(at), Some(PivotCellItem { expanded: Some(now), .. })) => {
            if now != expand {
                pivot_detail::turn(session, at, expand);
            }
        }
        (Some(at), Some(_)) if expand => pivot_detail::show(session, at),
        (Some(_), Some(_)) => {
            let above = table(session).and_then(|facts| {
                let (fields, at) = axis(&facts, &cell)?;
                fields.get(at.checked_sub(1)?).copied()
            });
            match above {
                Some(field) => change_items(session, PivotItemEdit::To(field)),
                None => refuse(session, "There is nothing under the item to hide."),
            }
        }
        _ => refuse(session, "Select a row or column label of the PivotTable that has items under it."),
    })
}
