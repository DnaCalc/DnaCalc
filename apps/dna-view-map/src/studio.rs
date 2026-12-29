//! What the canvas holds while it is open: what it reads, what is on the scope, and how it is shown.

use super::*;
use crate::blocks::Picture;
use crate::layout::Layout;
use crate::model::Level;
use crate::recording::{Recording, Trigger};
use calc_skin::WorkbookCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

pub(super) type Values = Arc<BTreeMap<Key, WorkbookCell>>;

/// What the mounted canvas reads from the workbook.
#[derive(Clone, Copy)]
pub(super) struct Reading {
    pub picture: Memo<Option<Arc<Picture>>>,
    pub values: Memo<Values>,
    pub layout: Memo<Arc<Layout>>,
    /// The text that stands with the cells of each block that has no name.
    pub captions: Memo<Arc<HashMap<Area, String>>>,
}

/// The faces of the scope.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Face {
    #[default]
    Traces,
    Orbit,
    Log,
}

/// A block being made in the small form: its kind, and what is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    Stock,
    Memory,
}

#[derive(Clone, Copy)]
pub(super) struct Studio {
    pub reading: RwSignal<Option<Reading>>,
    pub recording: RwSignal<Recording>,
    /// The cells on the scope's channels, in order.
    pub probes: RwSignal<Vec<Key>>,
    pub scope: RwSignal<bool>,
    pub face: RwSignal<Face>,
    /// How many ticks the scope shows. `None` is all.
    pub span: RwSignal<Option<usize>>,
    pub trigger: RwSignal<Trigger>,
    /// The recording that stands still while the model runs on.
    pub held: RwSignal<Option<Recording>>,
    /// Each channel on a strip with its own scale.
    pub strips: RwSignal<bool>,
    pub compare: RwSignal<bool>,
    pub zoom: RwSignal<f64>,
    /// The model is kept small enough for the window, until a person chooses its size.
    pub fits: RwSignal<bool>,
    pub moved: RwSignal<BTreeMap<String, (f64, f64)>>,
    /// The loop that is pointed out.
    pub lit: RwSignal<Option<usize>>,
    pub form: RwSignal<Option<Form>>,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            reading: RwSignal::new(None),
            recording: RwSignal::default(),
            probes: RwSignal::default(),
            scope: RwSignal::new(false),
            face: RwSignal::default(),
            span: RwSignal::new(Some(200)),
            trigger: RwSignal::default(),
            held: RwSignal::new(None),
            strips: RwSignal::new(true),
            compare: RwSignal::new(true),
            zoom: RwSignal::new(1.0),
            fits: RwSignal::new(true),
            moved: RwSignal::default(),
            lit: RwSignal::new(None),
            form: RwSignal::new(None),
        }
    }
}

/// The most channels of the scope: as many as there are colors to tell apart.
pub(super) const CHANNELS: usize = 8;

impl Studio {
    pub fn picture(self) -> Option<Arc<Picture>> {
        self.reading.get_untracked()?.picture.try_get_untracked().flatten()
    }

    /// The cell that says what this memory becomes next. `None` for any other cell.
    pub fn next_of(self, at: Key) -> Option<Key> {
        self.picture()?.blocks.iter().filter_map(|block| block.memory).find(|memory| memory.now == at).map(|memory| memory.next)
    }

    pub fn values(self) -> Values {
        self.reading.get_untracked().and_then(|reading| reading.values.try_get_untracked()).unwrap_or_default()
    }

    /// The picture, when it has the whole model: time and memories belong to all of it.
    pub fn drawn(self) -> Result<Arc<Picture>, String> {
        self.picture().filter(|picture| picture.level == Level::Whole)
            .ok_or_else(|| format!("Time and memory are for a model that is drawn whole, with up to {} formulas. Open the workbook on the Model map first.", crate::model::SMALL_FORMULAS))
    }
}

/// A number that a cell shows.
pub(super) fn number(cell: &WorkbookCell) -> Option<f64> {
    match cell.shown.value {
        calc_skin::RawValue::Number { bits } => Some(f64::from_bits(bits)),
        calc_skin::RawValue::Logical(held) => Some(f64::from(u8::from(held))),
        _ => None,
    }
}

pub(super) fn is_true(cell: Option<&WorkbookCell>) -> bool {
    matches!(cell.map(|cell| &cell.shown.value), Some(calc_skin::RawValue::Logical(true)))
}

/// Puts the block's value on the scope, or takes it off.
pub(super) fn probe(state: Studio, at: Key) -> Result<(), String> {
    let full = state.probes.with_untracked(|probes| probes.len() == CHANNELS && !probes.contains(&at));
    if full {
        return Err(format!("The scope has {CHANNELS} channels. Take one off first."));
    }
    state.probes.update(|probes| match probes.iter().position(|held| *held == at) {
        Some(index) => { probes.remove(index); }
        None => probes.push(at),
    });
    if state.probes.with_untracked(|probes| probes.contains(&at)) {
        state.scope.set(true);
    }
    Ok(())
}
