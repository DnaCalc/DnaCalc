//! The chart that is selected alone, which the commands of the Chart Design tab show and change.

use std::collections::BTreeSet;
use std::sync::Arc;

use calc_skin::grid::{Key, Sheet};
use calc_skin::{Batch, Change, ChartFacts, ModelChange, SourceRef, Stamp};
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
