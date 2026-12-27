//! The chart that is selected alone, which the commands of the Chart Design tab show and change.

use std::collections::BTreeSet;
use std::sync::Arc;

use calc_skin::grid::{Key, Sheet};
use calc_skin::{Batch, Change, ChartFacts, ChartPart, ModelChange, SourceRef, Stamp};
use leptos::prelude::*;

use crate::Session;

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
