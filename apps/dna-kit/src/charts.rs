//! The chart that is selected alone, which the commands of the Chart Design tab show and change.

use std::collections::BTreeSet;
use std::sync::Arc;

use calc_skin::grid::{Key, Sheet};
use calc_skin::{Batch, Change, ChartEdit, ChartFacts, ChartLook, ChartPart, DrawingEdit, ModelChange, SourceRef, Stamp, TextLook};
use calc_skin::nodes::{Choice, CommandNode};
use leptos::prelude::*;

use crate::{Session, chart_parts};

#[derive(Clone, Debug, PartialEq)]
pub struct SelectedChart {
    pub sheet: Sheet,
    pub name: String,
    pub facts: ChartFacts,
}

/// The worksheet states it from the objects it draws, so it costs the window no question to the host.
#[derive(Clone, Copy)]
pub struct ActiveChart(pub RwSignal<Option<Arc<SelectedChart>>>);

impl Default for ActiveChart {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}

/// The part of the selected chart that is chosen. It counts for the chart it was chosen in, while that one is selected.
#[derive(Clone, Copy)]
struct ChosenPart(RwSignal<Option<(Sheet, String, ChartPart)>>);

impl Default for ChosenPart {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}

/// The chosen part of the chart that is selected alone. None is the chart itself.
pub fn chosen_part(session: Session) -> Option<ChartPart> {
    let chart = session.local::<ActiveChart>().0;
    session.local::<ChosenPart>().0.with(|chosen| {
        let (sheet, name, part) = chosen.as_ref()?;
        chart.with(|chart| chart.as_ref().is_some_and(|chart| chart.sheet == *sheet && chart.name == *name)).then_some(*part)
    })
}

/// Chooses a part of the chart that is selected alone, or the chart itself.
pub fn choose_part(session: Session, part: Option<ChartPart>) {
    let chart = session.local::<ActiveChart>().0.get_untracked();
    let chosen = session.local::<ChosenPart>().0;
    let next = part.and_then(|part| chart.map(|chart| (chart.sheet, chart.name.clone(), part)));
    if chosen.with_untracked(|now| *now != next) {
        chosen.set(next);
    }
}

/// What the texts of the selected shapes have in common. The worksheet states it from the objects it draws.
#[derive(Clone, Copy)]
pub struct ObjectText(pub RwSignal<Option<TextLook>>);

impl Default for ObjectText {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}

/// How the text looks that the Home tab shows and changes while an object is selected: that of the part that is chosen in
/// a chart, or of the shapes.
pub(crate) fn object_text(session: Session) -> Option<TextLook> {
    let chart = session.local::<ActiveChart>().0;
    if chart.with(Option::is_none) {
        return session.local::<ObjectText>().0.get();
    }
    let part = match chosen_part(session) {
        Some(ChartPart::Label { series, .. }) => Some(ChartPart::Labels(series)),
        Some(ChartPart::LegendEntry(_)) => Some(ChartPart::Legend),
        part => part,
    };
    chart.with(|chart| chart.as_ref()?.facts.fonts.iter().find(|font| font.part == part).map(|font| font.look.clone()))
}

/// Changes the selected objects, or in a chart that is selected alone the part that is chosen there.
pub fn change(session: Session, label: &str, change: DrawingEdit) -> Result<(), String> {
    let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
    let chart = session.local::<ActiveChart>().0.get_untracked();
    let change = if let (Some(chart), Some(look)) = (chart, ChartLook::of(&change)) {
        let part = untrack(|| chosen_part(session));
        ModelChange::ChangeChart { sheet: chart.sheet, name: chart.name.clone(), change: ChartEdit::Look { part, look } }
    } else {
        let selection = session.selection().ok_or(NO_OBJECT)?;
        let (sheet, names) = selection.target.object_names().ok_or(NO_OBJECT)?;
        ModelChange::ChangeDrawings { sheet, names: names.to_vec(), change }
    };
    session.submit(crate::edits::batch(stamp, label, change));
    Ok(())
}

pub const NO_OBJECT: &str = "Select a worksheet object first.";

/// Whether an object is selected, or a chart on a sheet of its own is shown, and no cells.
pub(crate) fn object_selected(session: Session) -> bool {
    session.local::<ActiveChart>().0.with_untracked(Option::is_some)
        || session.selection().is_some_and(|selection| selection.target.object_names().is_some())
}

/// The command of the ribbon's Chart Elements box.
pub const PART: &str = "grid.chart-part";

/// The tree with the parts of the selected chart in its Chart Elements box.
pub(crate) fn with_parts(session: Session, mut tree: Vec<CommandNode>) -> Vec<CommandNode> {
    if let Some(node) = tree.iter_mut().find(|node| node.command.as_deref() == Some(PART)) {
        node.choices = session.local::<ActiveChart>().0.with(|chart| chart.as_ref().map(|chart| {
            chart_parts::parts(&chart.facts).into_iter().map(|(_, name)| Choice { value: name.clone().into(), label: name }).collect()
        })).unwrap_or_default();
    }
    tree
}

/// What the Name Box and the formula bar show while objects are selected and no cell: the name of the object, and of a
/// chart's series its formula.
pub fn shown_object(session: Session) -> Option<(String, String)> {
    let target = session.selection()?.target;
    let (_, names) = target.object_names()?;
    let name = if let [name] = names { name.clone() } else { String::new() };
    let part = chosen_part(session);
    let formula = session.local::<ActiveChart>().0.with(|chart| {
        let facts = &chart.as_ref()?.facts;
        match part? {
            ChartPart::Series(series) | ChartPart::Point { series, .. } => facts.series.get(series as usize).map(|series| series.formula.clone()),
            ChartPart::Title => facts.title_formula.clone(),
            ChartPart::AxisTitle(id) => facts.axes.iter().find(|axis| axis.id == id)?.title_formula.clone(),
            _ => None,
        }
    });
    Some((name, formula.unwrap_or_default()))
}

/// The part of the selected chart whose formula the formula bar changes: a series, or a title.
pub fn formula_part(session: Session) -> Option<ChartPart> {
    chosen_part(session).map(|part| match part {
        ChartPart::Point { series, .. } => ChartPart::Series(series),
        part => part,
    }).filter(|part| matches!(part, ChartPart::Series(_) | ChartPart::Title | ChartPart::AxisTitle(_)))
}

/// The kind of trendline the ribbon asked for, and its forecast, where the chart has several series. The dialog that asks for the series
/// takes it.
#[derive(Clone, Copy)]
pub struct AskedTrendline(pub RwSignal<Option<(calc_skin::TrendlineKind, Option<String>)>>);

impl Default for AskedTrendline {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}

/// The height and the width of the selected objects in inches, each where they all have the same. The worksheet states
/// it as it draws them.
#[derive(Clone, Copy)]
pub struct ObjectSize(pub RwSignal<Option<(Option<f64>, Option<f64>)>>);

impl Default for ObjectSize {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}

/// Objects that are asked for and not drawn yet.
#[derive(Clone)]
pub struct NewObjects {
    pub sheet: Sheet,
    /// The objects there were before.
    pub before: BTreeSet<String>,
    /// The selection the ask comes from, with its active cell.
    pub selected: SourceRef,
    pub active: Option<Key>,
}

#[derive(Clone, Copy, Default)]
struct Awaited(RwSignal<Option<NewObjects>>);

/// The objects the sheet had when they were last read.
#[derive(Clone, Copy)]
struct Known(StoredValue<(Option<Sheet>, BTreeSet<String>)>);

impl Default for Known {
    fn default() -> Self {
        Self(StoredValue::new((None, BTreeSet::new())))
    }
}

/// Notes the objects the sheet has, as they are drawn.
pub fn note(session: Session, sheet: Sheet, names: BTreeSet<String>) {
    session.mounted::<Known>().0.set_value((Some(sheet), names));
}

/// Selects the next objects that come onto the sheet, unless the person goes on to something else first.
pub fn expect(session: Session, sheet: Sheet) {
    let Some(selection) = session.selection() else { return };
    let before = session.mounted::<Known>().0.with_value(|(on, names)| if *on == Some(sheet) { names.clone() } else { BTreeSet::new() });
    session.mounted::<Awaited>().0.set(Some(NewObjects { sheet, before, selected: selection.target, active: selection.active }));
}

/// The objects that are awaited now.
pub fn awaited(session: Session) -> Option<NewObjects> {
    session.mounted::<Awaited>().0.get()
}

/// The awaited objects are drawn.
pub fn arrived(session: Session) {
    session.mounted::<Awaited>().0.set(None);
}

/// One change of worksheet objects as a batch over the workbook as it is at `stamp`.
pub(crate) fn batch(stamp: Stamp, label: &str, change: ModelChange) -> Batch {
    Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(label.into()),
        changes: vec![Change::Model(change)],
    }
}
