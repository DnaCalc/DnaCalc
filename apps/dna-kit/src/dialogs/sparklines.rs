//! Create Sparklines: the data range and the cells that get a sparkline each. Its three commands are the Insert tab's
//! Line, Column and Win/Loss. The dialogs of the Sparkline tab follow it.

use super::cell_read;
use crate::commands::{SparklineState, StateBinding};
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Picks, Spec, State, Tab, Target};
use crate::sparklines::ActiveSparkline;
use crate::{Live, Session, ViewCommand};
use calc_skin::{EmptyPoints, ModelChange, Sparkline, SparklineEdit, SparklineEnd, SparklineKind, query};
use dna_skin_runtime::client::Watch;
use leptos::prelude::*;

const DATA: FieldId = "create-sparklines.data";
const CELLS: FieldId = "create-sparklines.cells";

const COMMANDS: [(&str, &str, &str, SparklineKind); 3] = [
    ("create-line-sparklines", "classic.line-sparklines", "Line Sparklines", SparklineKind::Line),
    ("create-column-sparklines", "classic.column-sparklines", "Column Sparklines", SparklineKind::Column),
    ("create-win-loss-sparklines", "classic.win-loss-sparklines", "Win/Loss Sparklines", SparklineKind::WinLoss),
];

pub static FAMILIES: [Family; 3] = [family::<0>(), family::<1>(), family::<2>()];

const fn family<const N: usize>() -> Family {
    Family {
        id: COMMANDS[N].0,
        command: COMMANDS[N].1,
        label: COMMANDS[N].2,
        chords: &[],
        when: "mode:ready && writable",
        target: one_area,
        spec: |_| Spec {
            id: COMMANDS[N].0,
            title: "Create Sparklines",
            accept: "OK",
            tabs: vec![Tab {
                id: COMMANDS[N].0,
                label: "Create Sparklines",
                fields: vec![
                    Field::new(DATA, "&Data Range:", Kind::Edit { max_length: 255 }).picks(Picks::Cells)
                        .in_group("Choose the data that you want"),
                    Field::new(CELLS, "&Location Range:", Kind::Edit { max_length: 255 }).picks(Picks::Cells)
                        .in_group("Choose where you want the sparklines to be placed"),
                ],
            }],
        },
        begin: cell_read::begin,
        poll: defaults,
        end: cell_read::end,
        enabled: Family::always,
        shown: Family::always,
        changed: Family::unlinked,
        press: Family::unlinked,
        commit: |state, target| commit(state, target, COMMANDS[N].3),
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

fn one_area(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    if target.areas.len() != 1 {
        return Err("Select one range of cells for sparklines.".into());
    }
    Ok(target)
}

/// Empty cells are the place of the sparklines; cells with something in them are their data.
fn defaults(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let cell = match cell_read::read(session, target) {
        Live::Ready(cell) => cell,
        Live::Refused(reason) => return Live::Refused(reason),
        _ => return Live::Loading,
    };
    let field = if cell.is_none_or(|cell| cell.text.is_empty()) { CELLS } else { DATA };
    state.set_text(field, super::absolute_area(target.areas[0]));
    Live::Ready(())
}

fn commit(state: &State, target: &Target, kind: SparklineKind) -> Result<Commit, String> {
    let range = |field, missing: &str| state.area(field, target.sheet).ok_or(missing.to_owned());
    let data = range(DATA, "The data range is not valid.")?;
    let cells = range(CELLS, "The location reference is not valid.")?;
    Ok(Commit::Edit(target.batch("Insert Sparklines", ModelChange::InsertSparklines { data, cells, kind })))
}

const VALUE: FieldId = "sparkline.value";
const POINTS: FieldId = "sparkline.points";
const HIDDEN: FieldId = "sparkline.hidden";

const REFERENCE: Kind = Kind::Edit { max_length: 255 };
const NUMBER: Kind = Kind::Edit { max_length: 32 };

const EMPTY: [(&str, EmptyPoints); 3] = [("gap", EmptyPoints::Gap), ("zero", EmptyPoints::Zero), ("span", EmptyPoints::Span)];

/// The dialogs of the Sparkline tab.
pub static EDITS: [Family; 7] = [
    Family {
        spec: |_| Spec {
            tabs: one_tab(vec![
                Field::new(DATA, "&Data Range:", REFERENCE).picks(Picks::Cells).in_group("Choose the data that you want"),
                Field::new(CELLS, "&Location Range:", REFERENCE).picks(Picks::Cells).in_group("Choose where you want the sparklines to be placed"),
            ]),
            ..spec("sparkline-edit-group", "Edit Sparklines")
        },
        poll: |session, _, state| with_sources(session, |sources| {
            state.set_text(DATA, sources.group_data.unwrap_or_default());
            state.set_text(CELLS, sources.cells.unwrap_or_default());
        }),
        commit: |state, target| {
            if !state.changed(DATA) && !state.changed(CELLS) {
                return Ok(Commit::Nothing);
            }
            let (data, cells) = (reference(state, DATA)?, reference(state, CELLS)?);
            edit(target, "Edit Sparklines", SparklineEdit::Place { data, cells })
        },
        ..editing("sparkline-edit-group", "classic.sparkline-edit-group", "Edit Group Location & Data")
    },
    Family {
        spec: |_| Spec {
            tabs: one_tab(vec![Field::new(DATA, "Select a source &data range for the sparkline", REFERENCE).picks(Picks::Cells)]),
            ..spec("sparkline-edit-data", "Edit Sparkline Data")
        },
        poll: |session, _, state| with_sources(session, |sources| state.set_text(DATA, sources.data.unwrap_or_default())),
        commit: |state, target| if state.changed(DATA) {
            edit(target, "Edit Sparkline Data", SparklineEdit::Data(reference(state, DATA)?))
        } else {
            Ok(Commit::Nothing)
        },
        ..editing("sparkline-edit-data", "classic.sparkline-edit-data", "Edit Single Sparkline's Data")
    },
    Family {
        spec: |_| Spec {
            tabs: one_tab(vec![
                Field::new(POINTS, "Show empty cells as:", Kind::Options(vec![
                    Choice::new("gap", "&Gaps"), Choice::new("zero", "&Zero"), Choice::new("span", "&Connect data points with line"),
                ])),
                Field::new(HIDDEN, "Show data in &hidden rows and columns", Kind::Check),
            ]),
            ..spec("sparkline-empty-cells", "Hidden and Empty Cell Settings")
        },
        poll: |session, _, state| with_active(session, |line| {
            let shown = EMPTY.iter().find(|(_, empty)| *empty == line.empty).map_or("gap", |(name, _)| name);
            state.set_choice(POINTS, shown);
            state.set_flag(HIDDEN, line.hidden_data);
        }),
        commit: |state, target| {
            let mut changes = Vec::new();
            let chosen = EMPTY.iter().find(|(name, _)| state.choice(POINTS) == Some(name));
            if let Some((_, empty)) = chosen.filter(|_| state.changed(POINTS)) {
                changes.push(SparklineEdit::Empty(*empty));
            }
            if let Some(shown) = state.flag(HIDDEN).filter(|_| state.changed(HIDDEN)) {
                changes.push(SparklineEdit::HiddenData(shown));
            }
            if changes.is_empty() { Ok(Commit::Nothing) } else { edit(target, "Hidden and Empty Cells", SparklineEdit::Several(changes)) }
        },
        ..editing("sparkline-empty-cells", "classic.sparkline-empty-cells", "Hidden & Empty Cells")
    },
    Family {
        spec: |_| Spec {
            tabs: one_tab(vec![Field::new(VALUE, "&Enter the Sparkline weight", NUMBER)]),
            ..spec("sparkline-weight", "Sparkline Weight")
        },
        poll: |session, _, state| with_active(session, |line| state.set_text(VALUE, format!("{} pt", line.weight))),
        commit: |state, target| {
            // As in Excel, a text that is no weight changes nothing.
            let text = state.text(VALUE).trim();
            let weight = text.strip_suffix("pt").unwrap_or(text).trim().parse().ok();
            let Some(weight) = weight.filter(|_| state.changed(VALUE)) else { return Ok(Commit::Nothing) };
            edit(target, "Sparkline Weight", SparklineEdit::Weight(weight))
        },
        ..editing("sparkline-weight", "classic.sparkline-weight", "Custom Sparkline Weight")
    },
    Family {
        spec: |_| Spec {
            tabs: one_tab(vec![Field::new(VALUE, "&Enter the minimum value for the vertical axis", NUMBER)]),
            ..spec("sparkline-minimum", "Sparkline Vertical Axis Setting")
        },
        poll: |session, _, state| with_active(session, |line| state.set_text(VALUE, end(line.lowest))),
        commit: |state, target| {
            edit(target, "Sparkline Axis Minimum", SparklineEdit::Lowest(SparklineEnd::Value(number(state).ok_or("Enter a number.")?)))
        },
        ..editing("sparkline-minimum", "classic.sparkline-minimum", "Custom Minimum of the Vertical Axis")
    },
    Family {
        spec: |_| Spec {
            tabs: one_tab(vec![Field::new(VALUE, "&Enter the maximum value for the vertical axis", NUMBER)]),
            ..spec("sparkline-maximum", "Sparkline Vertical Axis Setting")
        },
        poll: |session, _, state| with_active(session, |line| state.set_text(VALUE, end(line.highest))),
        commit: |state, target| {
            edit(target, "Sparkline Axis Maximum", SparklineEdit::Highest(SparklineEnd::Value(number(state).ok_or("Enter a number.")?)))
        },
        ..editing("sparkline-maximum", "classic.sparkline-maximum", "Custom Maximum of the Vertical Axis")
    },
    Family {
        spec: |_| Spec {
            tabs: one_tab(vec![Field::new(DATA, "&Select the range that contains the date values for the Sparkline data", REFERENCE).picks(Picks::Cells)]),
            ..spec("sparkline-dates", "Sparkline Date Range")
        },
        poll: |session, _, state| with_sources(session, |sources| state.set_text(DATA, sources.dates.unwrap_or_default())),
        commit: |state, target| if state.changed(DATA) {
            edit(target, "Sparkline Date Axis", SparklineEdit::Dates(state.text(DATA).trim().to_owned()))
        } else {
            Ok(Commit::Nothing)
        },
        ..editing("sparkline-dates", "classic.sparkline-dates", "Sparkline Date Axis")
    },
];

const fn editing(id: &'static str, command: &'static str, label: &'static str) -> Family {
    Family {
        id,
        command,
        label,
        chords: &[],
        when: "mode:ready && writable",
        target: |session| {
            session.local::<ActiveSparkline>().0.with_untracked(Option::is_some).then_some(())
                .ok_or("Select a cell that holds a sparkline.")?;
            Target::selection(session)
        },
        spec: |_| spec("", ""),
        begin,
        poll: Family::ready,
        end: stop,
        enabled: Family::always,
        shown: Family::always,
        changed: Family::unlinked,
        press: Family::unlinked,
        commit: |_, _| Ok(Commit::Nothing),
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

fn spec(id: &'static str, title: &'static str) -> Spec {
    Spec { id, title, accept: "OK", tabs: Vec::new() }
}

fn one_tab(fields: Vec<Field>) -> Vec<Tab> {
    vec![Tab { id: "sparkline", label: "Sparkline", fields }]
}

/// The state of a dialog's command, where the Sparkline tab shows it.
pub(super) fn stated(command: ViewCommand) -> ViewCommand {
    let state = match command.spec.id.as_str() {
        "classic.sparkline-minimum" => SparklineState::LowestValue,
        "classic.sparkline-maximum" => SparklineState::HighestValue,
        "classic.sparkline-dates" => SparklineState::Dated(true),
        id if id.starts_with("classic.sparkline-") => SparklineState::Any,
        _ => return command,
    };
    command.state(StateBinding::Sparkline(state))
}

#[derive(Clone, Copy, Default)]
struct Sources(RwSignal<Option<Watch<query::SparklineSourcesAt>>>);

fn begin(session: Session, target: &Target) {
    stop(session);
    session.local::<Sources>().0.set(Some(session.watch(query::SparklineSourcesAt { at: target.active })));
}

fn stop(session: Session) {
    if let Some(watch) = session.local::<Sources>().0.try_update(Option::take).flatten() {
        session.unwatch(watch);
    }
}

fn with_sources(session: Session, fill: impl FnOnce(calc_skin::SparklineSources)) -> Live<()> {
    let Some(watch) = session.local::<Sources>().0.get() else { return Live::Loading };
    match session.read(watch) {
        Live::Ready(answer) => {
            fill(answer.body.unwrap_or_default());
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn with_active(session: Session, fill: impl FnOnce(&Sparkline)) -> Live<()> {
    session.local::<ActiveSparkline>().0.with(|line| match line {
        Some(line) => {
            fill(line);
            Live::Ready(())
        }
        None => Live::Loading,
    })
}

fn end(end: SparklineEnd) -> String {
    match end {
        SparklineEnd::Value(value) => value.to_string(),
        _ => "0.0".into(),
    }
}

fn number(state: &State) -> Option<f64> {
    state.text(VALUE).trim().parse().ok().filter(|value: &f64| value.is_finite())
}

/// The workbook reads the reference: it may name another sheet, or be a name.
fn reference(state: &State, field: FieldId) -> Result<String, String> {
    let text = state.text(field).trim();
    if text.is_empty() { Err("Data source reference is not valid.".into()) } else { Ok(text.to_owned()) }
}

fn edit(target: &Target, label: &str, change: SparklineEdit) -> Result<Commit, String> {
    Ok(Commit::Edit(target.batch(label, ModelChange::EditSparklines {
        selected: target.areas.clone(),
        active: target.active,
        change,
    })))
}
