//! Insert > Charts: a new chart over the selected cells. The Chart Design tab: what it changes on the chart that is
//! selected alone.

use std::collections::BTreeSet;

use calc_skin::grid::{Key, Sheet};
use calc_skin::{
    ChartChoice, ChartEdit, ChartSide, DrawingKind, DrawingObject, LabelPlace, LegendPlace, ModelChange, Selection, SourceRef, WorksheetObjects,
};
use dna_kit::charts::{ActiveChart, SelectedChart};
use dna_kit::commands::{Args, ChartState, StateBinding};
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;
use serde_json::json;

use super::{model_batch, object_draw, paging, selected_areas};

/// Entries that set one thing.
const SETS: [(&str, &str, ChartState); 18] = [
    ("grid.chart-title-none", "None", ChartState::Title(false)),
    ("grid.chart-title-above", "Above Chart", ChartState::Title(true)),
    ("grid.chart-legend-none", "None", ChartState::Legend(None)),
    ("grid.chart-legend-right", "Right", ChartState::Legend(Some(LegendPlace::Right))),
    ("grid.chart-legend-top", "Top", ChartState::Legend(Some(LegendPlace::Top))),
    ("grid.chart-legend-left", "Left", ChartState::Legend(Some(LegendPlace::Left))),
    ("grid.chart-legend-bottom", "Bottom", ChartState::Legend(Some(LegendPlace::Bottom))),
    ("grid.chart-labels-none", "None", ChartState::Labels(None)),
    ("grid.chart-labels-show", "Show", ChartState::Labels(Some(LabelPlace::Automatic))),
    ("grid.chart-labels-center", "Center", ChartState::Labels(Some(LabelPlace::Center))),
    ("grid.chart-labels-left", "Left", ChartState::Labels(Some(LabelPlace::Left))),
    ("grid.chart-labels-right", "Right", ChartState::Labels(Some(LabelPlace::Right))),
    ("grid.chart-labels-above", "Above", ChartState::Labels(Some(LabelPlace::Above))),
    ("grid.chart-labels-below", "Below", ChartState::Labels(Some(LabelPlace::Below))),
    ("grid.chart-labels-inside-end", "Inside End", ChartState::Labels(Some(LabelPlace::InsideEnd))),
    ("grid.chart-labels-inside-base", "Inside Base", ChartState::Labels(Some(LabelPlace::InsideBase))),
    ("grid.chart-labels-outside-end", "Outside End", ChartState::Labels(Some(LabelPlace::OutsideEnd))),
    ("grid.chart-labels-best-fit", "Best Fit", ChartState::Labels(Some(LabelPlace::BestFit))),
];

/// Entries that show a part or take it away. A horizontal gridline starts at the axis that stands upright.
const SHOWS: [(&str, &str, ChartState); 8] = [
    ("grid.chart-axis-horizontal", "Primary Horizontal", ChartState::Axis(ChartSide::Horizontal)),
    ("grid.chart-axis-vertical", "Primary Vertical", ChartState::Axis(ChartSide::Vertical)),
    ("grid.chart-axis-title-horizontal", "Primary Horizontal", ChartState::AxisTitle(ChartSide::Horizontal)),
    ("grid.chart-axis-title-vertical", "Primary Vertical", ChartState::AxisTitle(ChartSide::Vertical)),
    ("grid.chart-gridlines-major-horizontal", "Primary Major Horizontal", ChartState::Gridlines { axis: ChartSide::Vertical, minor: false }),
    ("grid.chart-gridlines-major-vertical", "Primary Major Vertical", ChartState::Gridlines { axis: ChartSide::Horizontal, minor: false }),
    ("grid.chart-gridlines-minor-horizontal", "Primary Minor Horizontal", ChartState::Gridlines { axis: ChartSide::Vertical, minor: true }),
    ("grid.chart-gridlines-minor-vertical", "Primary Minor Vertical", ChartState::Gridlines { axis: ChartSide::Horizontal, minor: true }),
];

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let mut commands = vec![
        ViewCommand::new(view, "grid.insert-chart", "Insert Chart", &[], move |invocation| {
            let chart = serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose one of the charts.")?;
            insert(session, chart)
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": "string", "minLength": 1 }))),
        // Excel's default chart, clustered columns.
        ViewCommand::new(view, "grid.insert-default-chart", "Create Chart of the Current Range", &["Alt+F1"], move |_| {
            insert(session, ChartChoice::Column)
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.chart-switch-rows", "Switch Row/Column", &[], move |_| {
            design(session, "Switch Row/Column", |_| ChartEdit::SwitchRowColumn)
        })
        .when("mode:object && writable")
        .state(StateBinding::Chart(ChartState::Any)),
    ];
    commands.extend(SETS.into_iter().chain(SHOWS).map(|(id, label, state)| {
        ViewCommand::new(view, id, label, &[], move |_| design(session, label, |chart| edit(state, chart)))
            .when("mode:object && writable")
            .state(StateBinding::Chart(state))
    }));
    commands
}

/// What the entry does to the chart as it is now.
fn edit(state: ChartState, chart: &SelectedChart) -> ChartEdit {
    let facts = &chart.facts;
    let on = |side: ChartSide| match side {
        ChartSide::Horizontal => facts.horizontal.clone(),
        ChartSide::Vertical => facts.vertical.clone(),
    }.unwrap_or_default();
    match state {
        ChartState::Any => ChartEdit::SwitchRowColumn,
        ChartState::Title(shown) => ChartEdit::Title(shown.then(|| facts.title.clone().unwrap_or_else(|| "Chart Title".into()))),
        ChartState::Axis(axis) => ChartEdit::Axis { axis, shown: !on(axis).shown },
        ChartState::AxisTitle(axis) => ChartEdit::AxisTitle { axis, title: on(axis).title.is_none().then(|| "Axis Title".into()) },
        ChartState::Gridlines { axis, minor } => {
            let now = if minor { on(axis).minor_gridlines } else { on(axis).major_gridlines };
            ChartEdit::Gridlines { axis, minor, shown: !now }
        }
        ChartState::Legend(place) => ChartEdit::Legend(place),
        ChartState::Labels(place) => ChartEdit::Labels(place),
    }
}

fn design(session: Session, label: &str, change: impl FnOnce(&SelectedChart) -> ChartEdit) -> Result<(), String> {
    let chart = session.local::<ActiveChart>().0.get_untracked().ok_or("Select one chart.")?;
    let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
    let change = ModelChange::ChangeChart { sheet: chart.sheet, name: chart.name.clone(), change: change(&chart) };
    session.submit(model_batch(stamp, label, change));
    Ok(())
}

/// The object that is asked for and not drawn yet: the objects there were before it, and the selection it comes from with
/// its active cell.
#[derive(Clone, Copy, Default)]
struct NewObject(RwSignal<Option<(Sheet, BTreeSet<String>, SourceRef, Option<Key>)>>);

/// The objects the sheet had when they were last read.
#[derive(Clone, Copy)]
struct Known(StoredValue<(Option<Sheet>, BTreeSet<String>)>);

impl Default for Known {
    fn default() -> Self {
        Self(StoredValue::new((None, BTreeSet::new())))
    }
}

fn names(objects: &WorksheetObjects) -> impl Iterator<Item = &String> {
    let charts = objects.charts.iter().filter_map(|chart| match &chart.source {
        SourceRef::Object { name, .. } => Some(name),
        _ => None,
    });
    let drawings = objects.drawings.iter().filter(|drawing| !drawing.hidden && drawing.frame.is_some());
    charts.chain(drawings.map(|drawing| &drawing.name))
}

/// Notes the objects the sheet has, as they are drawn.
pub(super) fn note(session: Session, sheet: Sheet, objects: &WorksheetObjects) {
    session.mounted::<Known>().0.set_value((Some(sheet), names(objects).cloned().collect()));
}

/// Selects the next object that comes onto the sheet, unless the person goes on to something else first.
pub(super) fn expect(session: Session, sheet: Sheet) {
    let Some(selection) = session.selection() else { return };
    let before = session.mounted::<Known>().0.with_value(|(on, names)| if *on == Some(sheet) { names.clone() } else { BTreeSet::new() });
    session.mounted::<NewObject>().0.set(Some((sheet, before, selection.target, selection.active)));
}

fn insert(session: Session, chart: ChartChoice) -> Result<(), String> {
    let areas = selected_areas(session);
    let [selected] = areas[..] else { return Err("Select one range of cells for the chart.".into()) };
    let stamp = session.stamp().ok_or("Select the cells for the chart.")?;
    let shown = paging::in_view(session).ok_or("The worksheet is still loading.")?;
    expect(session, Sheet(selected.0.0, selected.0.1));
    session.submit(model_batch(stamp, "Insert Chart", ModelChange::InsertChart { selected, chart, shown }));
    Ok(())
}

/// The sheet a new object is awaited on.
pub(super) fn awaited(session: Session) -> Option<Sheet> {
    session.mounted::<NewObject>().0.with(|awaited| awaited.as_ref().map(|(sheet, ..)| *sheet))
}

/// Takes in what the sheet draws now: an object that was just inserted is selected, as in Excel, unless the person went
/// on to something else.
pub(super) fn drawn(session: Session, sheet: Sheet, objects: &WorksheetObjects) {
    let state = session.mounted::<NewObject>().0;
    let awaited = state.get_untracked().filter(|(own, ..)| *own == sheet);
    let new = awaited.and_then(|(own, before, from, active)| Some((own, from, active, names(objects).find(|name| !before.contains(*name))?.clone())));
    let Some((own, from, active, name)) = new else { return };
    state.set(None);
    // Objects that became one group are gone, and their selection with them: the cell is active that was before.
    let gone = from.object_names().is_some_and(|(_, held)| held.iter().any(|held| names(objects).all(|name| name != held)));
    if let Some(selection) = session.selection().filter(|now| now.target == from || (gone && now.active == active)) {
        session.select(Selection {
            seq: 0,
            target: SourceRef::Object { sheet: own, name: name.clone() },
            active: selection.active,
            grouped: Vec::new(),
            item: None,
        });
        // A new text box waits for its text.
        let empty = |drawing: &&DrawingObject| drawing.name == name && drawing.kind == DrawingKind::TextBox && drawing.text.is_none();
        if let Some(drawing) = objects.drawings.iter().find(empty) {
            object_draw::write_in(session, own, drawing);
        }
    }
}

/// The chart that is selected alone, with what the Chart Design tab shows of it.
pub(super) fn selected(objects: &WorksheetObjects, sheet: Sheet, names: &[String]) -> Option<SelectedChart> {
    let [name] = names else { return None };
    let held = objects.charts.iter().find(|chart| matches!(&chart.source, SourceRef::Object { name: held, .. } if held == name))?;
    Some(SelectedChart { sheet, name: name.clone(), facts: held.design.as_deref()?.clone() })
}
