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
use leptos::prelude::{Set, untrack};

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
    let Some(card) = drawn.cards.get(&row) else { return };
    let mut changes = Vec::new();
    let mut set = |axis: Axis, group: &Group| if takes(drawn, axis) && !crate::model::same(&card.fields[axis.column].text, &group.text) {
        changes.push(value(drawn.source.cell(row, axis.column), &group.entry));
    };
    set(drawn.plan.lanes, lane);
    if let Some((axis, band)) = drawn.plan.bands.zip(band) {
        set(axis, band);
    }
    if changes.is_empty() {
        return;
    }
    state.follow.set(Some(row));
    told(session, submit(session, &format!("Move card to {}", called(&lane.text)), changes, || {}));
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
    let mut set = |axis: Axis, group: &Group| if takes(drawn, axis) && axis.column != drawn.plan.title && !group.entry.is_empty() {
        changes.push(value(source.cell(row, axis.column), &group.entry));
    };
    set(drawn.plan.lanes, lane);
    if let Some((axis, band)) = drawn.plan.bands.zip(band) {
        set(axis, band);
    }
    submit(session, &format!("Add card to {}", called(&lane.text)), changes, move || state.follow.set(Some(row)))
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
