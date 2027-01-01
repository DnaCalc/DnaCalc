//! How the board changes the workbook. A card is a row of the list: moving it enters a value in the row's own cell,
//! and a new one is a new row under the last. Each is one step that Undo takes back.

use crate::model::{Axis, Group, Kind};
use crate::reading::Drawn;
use crate::sources::BUDGET;
use crate::state::State;
use calc_skin::grid::{Area, Key};
use calc_skin::{Change, ModelChange, TableEdit, TableShift, ValidationAllow, ValidationRule, query};
use dna_kit::Session;
use dna_kit::changes::{enter, literal, submit, told};
use leptos::prelude::{GetValue, Set, SetValue, WithUntracked, untrack};

/// A value of a lane or a band entered in a cell, exactly as the other rows have it.
fn value(at: Key, entry: &str) -> Change {
    match entry.parse::<f64>() {
        Ok(number) if number.is_finite() => literal(at, number),
        _ => enter(at, entry),
    }
}

pub(crate) fn writable(session: Session) -> bool {
    !untrack(|| session.summary()).is_some_and(|summary| summary.capabilities.read_only)
}

/// Whether a person can put a card in this group.
pub(crate) fn takes(drawn: &Drawn, axis: Axis) -> bool {
    !drawn.formula(axis)
}

/// Moves a card to a lane, and to a band where the board has them.
pub(crate) fn move_card(session: Session, state: State, drawn: &Drawn, row: u32, lane: &Group, band: Option<&Group>) {
    let changes = match moved(drawn, row, lane, band) {
        Ok(changes) if changes.is_empty() => return,
        Ok(changes) => changes,
        Err(reason) => return told(session, Err(reason)),
    };
    state.follow.set(Some(row));
    told(session, submit(session, &format!("Move card to {}", called(&lane.text)), changes, || {}));
}

/// What a move enters. A card that cannot take every value of the place it is dropped on stays where it is.
fn moved(drawn: &Drawn, row: u32, lane: &Group, band: Option<&Group>) -> Result<Vec<Change>, String> {
    let (Some(card), Some((own_lane, own_band))) = (drawn.cards.get(&row), drawn.spot(row)) else { return Ok(Vec::new()) };
    let mut changes = Vec::new();
    let mut set = |axis: Axis, group: &Group, own: Option<&Group>| {
        if own == Some(group) {
            return Ok(());
        }
        let column = &drawn.source.columns[axis.column];
        if axis.month {
            return Err(format!("The card was not moved: a month is no day for {column}. Change the date in its row."));
        }
        if card.fields[axis.column].formula {
            return Err(format!("The card was not moved: a formula works out its {column}."));
        }
        if !group.open() {
            return Err(format!("The card was not moved: {} is no value for {column}.", group.text));
        }
        changes.push(value(drawn.source.cell(row, axis.column), &group.entry));
        Ok(())
    };
    set(drawn.plan.lanes, lane, drawn.lanes.get(own_lane))?;
    if let Some((axis, band)) = drawn.plan.bands.zip(band) {
        set(axis, band, drawn.bands.get(own_band))?;
    }
    Ok(changes)
}

/// Whether a new card in this group gets its value, or needs none.
pub(crate) fn adds(axis: Axis, group: &Group) -> bool {
    group.open() && (!axis.month || group.text.is_empty())
}

/// A group as it is called on the board.
pub(crate) fn called(text: &str) -> &str {
    if text.is_empty() { "(Blank)" } else { text }
}

/// Adds a card with this title under the last row of the list.
pub(crate) fn add_card(session: Session, state: State, drawn: &Drawn, title: &str, lane: &Group, band: Option<&Group>) -> Result<(), String> {
    let source = &drawn.source;
    let body = source.body().ok_or("The list has no rows.")?;
    let last = body.1.2;
    if source.kind == Kind::Plain && drawn.free.is_none() && drawn.blocked {
        return Err(format!("Row {} is the last free row before other cells, and a card there would join them to this list. Insert rows there first, or make the list a table.", last + 1));
    }
    let (row, mut changes) = match (drawn.free, source.kind) {
        (_, Kind::Named) => return Err(format!("{} is a name for a list, so its rows are added where the list is.", source.name)),
        (Some(row), _) => (row, Vec::new()),
        (None, Kind::Plain) => (last + 1, Vec::new()),
        // A table takes in the row under it, as when its corner is dragged, so nothing else on the sheet moves.
        (None, Kind::Table) if source.totals == 0 && !drawn.blocked => {
            let Area(top, end) = source.area;
            (last + 1, vec![ModelChange::ChangeTable { at: top, change: TableEdit::Resize(Area(top, Key(end.0, end.1, end.2 + 1, end.3))) }])
        }
        (None, Kind::Table) => {
            let at = source.cell(last, 0);
            (last + 1, vec![ModelChange::ShiftTable { selected: Area(at, at), shift: TableShift::RowBelow }])
        }
    };
    let mut changes: Vec<Change> = changes.drain(..).map(Change::Model).collect();
    changes.push(enter(source.cell(row, drawn.plan.title), title));
    let mut filled = vec![drawn.plan.title];
    let mut set = |axis: Axis, entry: &str| if takes(drawn, axis) && !filled.contains(&axis.column) {
        filled.push(axis.column);
        if !entry.is_empty() {
            changes.push(value(source.cell(row, axis.column), entry));
        }
    };
    set(drawn.plan.lanes, &lane.entry);
    if let Some((axis, band)) = drawn.plan.bands.zip(band) {
        set(axis, &band.entry);
    }
    // A card added to what a filter shows belongs to it, and would be gone from sight otherwise.
    if let Some((column, entry)) = state.only.with_untracked(|only| only.value.clone())
        && (Group { text: entry.trim_start_matches('\'').into(), ..Group::default() }).open()
    {
        set(Axis { column, month: false }, &entry);
    }
    let empty: Vec<_> = source.columns.iter().enumerate().take(crate::model::COLUMNS)
        .filter(|(column, _)| !filled.contains(column) && !source.calculated.get(*column).copied().unwrap_or(false))
        .map(|(column, name)| (source.cell(row, column), name.clone())).collect();
    let (title, typed) = (title.to_owned(), state.draft);
    submit(session, &format!("Add card to {}", called(&lane.text)), changes, move || {
        state.follow.set(Some(row));
        // The text stays in the field until the card is there; the next one may have been begun.
        if typed.with_untracked(|text| text.trim() == title) {
            typed.set(String::new());
        }
        ask_for(session, title, empty);
    })
}

/// Opens the Row panel for a new card when its list wants a value in a cell that is still empty.
fn ask_for(session: Session, title: String, empty: Vec<(Key, String)>) {
    let asked = leptos::prelude::StoredValue::new(false);
    for (at, name) in empty {
        let title = title.clone();
        session.ask_once(query::Rules { at }, move |answer| {
            if answer.is_ok_and(|answer| answer.body.required) && asked.try_get_value() == Some(false) {
                asked.set_value(true);
                session.select_cell(at);
                crate::row::open(session);
                told(session, Err(format!("{title} has no {name} yet, and this list doesn't allow that. Fill it in under {name} in the Row panel.")));
            }
        });
    }
}

/// Adds a lane. A column with a typed list of allowed values takes the new one in; another has nothing to keep it
/// in until a card is there, so the board does.
pub(crate) fn add_lane(session: Session, state: State, drawn: &Drawn, name: &str) -> Result<(), String> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err("Type a name for the lane.".into());
    }
    if drawn.lanes.iter().chain(&drawn.other).any(|lane| crate::model::same(&lane.text, &name)) {
        return Err(format!("The board has a lane {name}."));
    }
    let source = drawn.source.clone();
    let column = drawn.plan.lanes.column;
    let body = source.body().ok_or("The list has no rows.")?;
    let selected = Area(source.cell(body.0.2, column), source.cell(body.1.2, column));
    session.ask_once_with_budget(query::ValidationRuleFor { selected }, BUDGET, move |answer| {
        let listed = answer.as_ref().ok().is_some_and(|answer| {
            let rule = &answer.body;
            rule.allow == ValidationAllow::List && rule.show_error_alert && rule.error_style == calc_skin::ValidationAlert::Stop && (name.contains(',') || rule.first.starts_with('='))
        });
        if listed {
            return told(session, Err(if name.contains(',') {
                format!("This column takes only the values of its list, and {name} can't be added to that because of its comma. Choose a name without one.")
            } else {
                "This column takes only the values of a list on a worksheet. Add the new value there, and its lane comes by itself.".into()
            }));
        }
        let typed = answer.ok().map(|answer| answer.body)
            .filter(|rule| rule.allow == ValidationAllow::List && !rule.first.is_empty() && !rule.first.starts_with('=') && !name.contains(','));
        match typed {
            Some(rule) => {
                let rule = ValidationRule { first: format!("{},{name}", rule.first), ..rule };
                let change = Change::Model(ModelChange::SetValidationRule { selected, rule: Box::new(rule) });
                told(session, submit(session, &format!("Add lane {name}"), vec![change], || {}));
            }
            None => state.set(session, &source, |setting| setting.added.push(name)),
        }
    });
    Ok(())
}
