//! The dialogs of the Chart Design tab: Change Chart Type, Select Data Source, the titles and Move Chart.

use crate::charts::ActiveChart;
use crate::commands::{ChartState, StateBinding};
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, ViewCommand};
use calc_skin::{ChartChoice, ChartDestination, ChartEdit, ChartFacts, ModelChange};
use leptos::prelude::GetUntracked;

/// The chart the dialog opened on. The dialog does not show it.
const NAME: FieldId = "chart.name";
const KIND: FieldId = "chart.kind";
const RANGE: FieldId = "chart.range";
const TITLE: FieldId = "chart.title";
const HORIZONTAL: FieldId = "chart.horizontal-title";
const VERTICAL: FieldId = "chart.vertical-title";
const PLACE: FieldId = "move-chart.place";
const NEW_SHEET: FieldId = "move-chart.new-sheet";
const WORKSHEET: FieldId = "move-chart.worksheet";

/// The kinds a chart can change to, by the names that Insert > Charts gives them.
pub const KINDS: [(ChartChoice, &str); 28] = [
    (ChartChoice::Column, "Clustered Column"),
    (ChartChoice::ColumnStacked, "Stacked Column"),
    (ChartChoice::ColumnPercent, "100% Stacked Column"),
    (ChartChoice::Line, "Line"),
    (ChartChoice::LineStacked, "Stacked Line"),
    (ChartChoice::LinePercent, "100% Stacked Line"),
    (ChartChoice::Pie, "Pie"),
    (ChartChoice::Doughnut, "Doughnut"),
    (ChartChoice::Bar, "Clustered Bar"),
    (ChartChoice::BarStacked, "Stacked Bar"),
    (ChartChoice::BarPercent, "100% Stacked Bar"),
    (ChartChoice::Area, "Area"),
    (ChartChoice::AreaStacked, "Stacked Area"),
    (ChartChoice::AreaPercent, "100% Stacked Area"),
    (ChartChoice::Scatter, "Scatter"),
    (ChartChoice::Bubble, "Bubble"),
    (ChartChoice::Stock, "Stock"),
    (ChartChoice::Radar, "Radar"),
    (ChartChoice::RadarMarkers, "Radar with Markers"),
    (ChartChoice::RadarFilled, "Filled Radar"),
    (ChartChoice::Treemap, "Treemap"),
    (ChartChoice::Sunburst, "Sunburst"),
    (ChartChoice::Histogram, "Histogram"),
    (ChartChoice::Pareto, "Pareto"),
    (ChartChoice::BoxWhisker, "Box & Whisker"),
    (ChartChoice::Waterfall, "Waterfall"),
    (ChartChoice::Funnel, "Funnel"),
    (ChartChoice::Combo, "Clustered Column - Line on Secondary Axis"),
];

pub fn kind_choices() -> Vec<Choice> {
    KINDS.iter().map(|(_, label)| Choice::new(*label, *label)).collect()
}

fn facts(session: Session) -> Result<ChartFacts, String> {
    Ok(session.local::<ActiveChart>().0.get_untracked().ok_or("Select one chart.")?.facts.clone())
}

const fn family(id: &'static str, command: &'static str, label: &'static str, spec: fn(&Target) -> Spec) -> Family {
    Family {
        id,
        command,
        label,
        chords: &[],
        when: "!editing && writable",
        target: |session| {
            facts(session)?;
            Target::sheet(session)
        },
        spec,
        begin: Family::no_read,
        poll: |session, _, state| {
            let Some(chart) = session.local::<ActiveChart>().0.get_untracked() else { return Live::Loading };
            state.set_text(NAME, chart.name.clone());
            let facts = &chart.facts;
            if let Some((_, label)) = KINDS.iter().find(|(kind, _)| Some(*kind) == facts.kind) {
                state.set_choice(KIND, *label);
            }
            state.set_text(RANGE, facts.source.map(|area| format!("={}", super::absolute_area(area))).unwrap_or_default());
            state.set_text(TITLE, facts.title.clone().unwrap_or_default());
            for (field, axis) in [(HORIZONTAL, &facts.horizontal), (VERTICAL, &facts.vertical)] {
                state.set_text(field, axis.as_ref().and_then(|axis| axis.title.clone()).unwrap_or_default());
            }
            Live::Ready(())
        },
        end: Family::no_end,
        enabled: Family::always,
        shown: |_, field| field != NAME,
        changed: Family::unlinked,
        press: Family::unlinked,
        custom: Family::no_custom,
        commit: |_, _| Ok(Commit::Nothing),
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

fn edit(state: &State, target: &Target, label: &str, change: ChartEdit) -> Commit {
    let name = state.text(NAME).to_owned();
    Commit::Edit(target.batch(label, ModelChange::ChangeChart { sheet: target.sheet, name, change }))
}

fn one_tab(id: &'static str, title: &'static str, mut fields: Vec<Field>) -> Spec {
    fields.push(Field::new(NAME, "", Kind::Note));
    Spec { id, title, accept: "OK", tabs: vec![Tab { id, label: title, fields }] }
}

pub static FAMILIES: [Family; 4] = [
    Family {
        commit: |state, target| {
            let kind = KINDS.iter().find(|(_, label)| state.choice(KIND) == Some(*label)).ok_or("Choose a chart type.")?.0;
            Ok(edit(state, target, "Change Chart Type", ChartEdit::Kind(kind)))
        },
        ..family("chart-kind", "classic.chart-kind", "Change Chart Type", |_| one_tab("chart-kind", "Change Chart Type", vec![
            Field::new(KIND, "&Chart type:", Kind::List(kind_choices(), 10)),
        ]))
    },
    Family {
        commit: |state, target| {
            let area = super::parse_range(state.text(RANGE), target.sheet).ok_or("The reference is not valid.")?;
            Ok(edit(state, target, "Select Data", ChartEdit::Source(area)))
        },
        ..family("chart-data", "classic.chart-data", "Select Data", |_| one_tab("chart-data", "Select Data Source", vec![
            Field::new(RANGE, "Chart &data range:", Kind::Edit { max_length: 255 }),
        ]))
    },
    Family {
        commit: |state, target| {
            let text = |field| Some(state.text(field).trim().to_owned()).filter(|text: &String| !text.is_empty());
            let change = ChartEdit::Titles { title: text(TITLE), horizontal: text(HORIZONTAL), vertical: text(VERTICAL) };
            Ok(edit(state, target, "Chart Titles", change))
        },
        ..family("chart-titles", "classic.chart-titles", "Edit Titles", |_| one_tab("chart-titles", "Chart Titles", vec![
            Field::new(TITLE, "&Chart title:", Kind::Edit { max_length: 255 }),
            Field::new(HORIZONTAL, "&Horizontal axis title:", Kind::Edit { max_length: 255 }),
            Field::new(VERTICAL, "&Vertical axis title:", Kind::Edit { max_length: 255 }),
        ]))
    },
    Family {
        poll: poll_place,
        enabled: |state, field| match field {
            NEW_SHEET => state.choice(PLACE) == Some("new"),
            WORKSHEET => state.choice(PLACE) == Some("object"),
            _ => true,
        },
        commit: |state, target| {
            let to = if state.choice(PLACE) == Some("new") {
                ChartDestination::NewSheet(state.text(NEW_SHEET).to_owned())
            } else {
                let sheet = state.choice(WORKSHEET).and_then(super::sheet_tabs::parse_sheet).ok_or("Choose a worksheet.")?;
                if sheet == target.sheet {
                    return Ok(Commit::Nothing);
                }
                ChartDestination::Object(sheet)
            };
            let name = state.text(NAME).to_owned();
            Ok(Commit::Edit(target.batch("Move Chart", ModelChange::MoveChart { sheet: target.sheet, name, to })))
        },
        ..family("move-chart", "classic.move-chart", "Move Chart", |_| one_tab("move-chart", "Move Chart", vec![
            Field::new(PLACE, "Choose where you want the chart to be placed:", Kind::Options(vec![
                Choice::new("new", "New &sheet"), Choice::new("object", "&Object in"),
            ])),
            Field::new(NEW_SHEET, "Sheet &name:", Kind::Edit { max_length: 31 }),
            Field::new(WORKSHEET, "&Worksheet:", Kind::DropDown(Vec::new())),
        ]))
    },
];

fn poll_place(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(chart) = session.local::<ActiveChart>().0.get_untracked() else { return Live::Loading };
    let Some(book) = session.summary() else { return Live::Loading };
    state.set_text(NAME, chart.name.clone());
    let taken = |name: &String| book.sheets.iter().any(|entry| entry.name.eq_ignore_ascii_case(name));
    let own = book.sheets.iter().find(|entry| entry.sheet == target.sheet && entry.chart);
    let next = || (1..).map(|number| format!("Chart{number}")).find(|name| !taken(name)).unwrap_or_default();
    state.set_text(NEW_SHEET, own.map_or_else(next, |own| own.name.clone()));
    let worksheets = book.sheets.iter().filter(|entry| entry.worksheet && entry.visible);
    let first = worksheets.clone().next().map(|entry| entry.sheet);
    state.set_choices(WORKSHEET, worksheets.map(|entry| Choice::new(super::sheet_tabs::sheet_value(entry.sheet), entry.name.clone())).collect());
    if let Some(sheet) = if own.is_some() { first } else { Some(target.sheet) } {
        state.set_choice(WORKSHEET, super::sheet_tabs::sheet_value(sheet));
    }
    state.set_choice(PLACE, if own.is_some() { "new" } else { "object" });
    state.settle();
    Live::Ready(())
}

/// These commands are for one chart.
pub(super) fn stated(command: ViewCommand) -> ViewCommand {
    if FAMILIES.iter().any(|family| family.command == command.spec.id.as_str()) {
        command.state(StateBinding::Chart(ChartState::Any))
    } else {
        command
    }
}
