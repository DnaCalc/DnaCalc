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
    /// The blocks of the workbook that have been on the canvas, by what they are called, and the highest count of steps
    /// by hand.
    pub known: RwSignal<Known>,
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
            known: RwSignal::default(),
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

/// What the view has seen of a workbook. A part of a large one shows neither its clock nor every block on the scope.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Known {
    pub workbook: Option<WorkbookId>,
    pub clock: Option<crate::time::Clock>,
    /// A name, or the text beside a cell. Of two blocks that are called alike neither is here.
    pub names: BTreeMap<Key, String>,
    /// Where the defined names of the workbook are.
    pub defined: BTreeMap<Key, String>,
    pub steps: f64,
}

/// Where the cells have gone that stood in `before`, when rows or columns came or went: for each worksheet on which
/// something moved, where a cell of it stands now. `None` for one that nobody can tell.
pub(super) fn moves(before: &BTreeMap<Key, String>, now: &BTreeMap<Key, String>) -> Option<impl Fn(Key) -> Option<Key>> {
    let places: BTreeMap<String, Key> = now.iter().map(|(at, name)| (name.to_lowercase(), *at)).collect();
    let pairs: BTreeMap<Key, Key> = before.iter().filter_map(|(at, name)| Some((*at, *places.get(&name.to_lowercase())?))).collect();
    let on = |at: &Key| Sheet(at.0, at.1);
    let moved: BTreeMap<(u32, u32), Vec<(Key, Key)>> = pairs.iter().filter(|(from, to)| from != to).fold(BTreeMap::new(), |mut sheets, (from, to)| {
        sheets.entry((from.0, from.1)).or_insert_with(Vec::new).push((*from, *to));
        sheets
    });
    (!moved.is_empty()).then_some(move |at: Key| {
        if let Some(to) = pairs.get(&at) {
            return Some(*to);
        }
        let Some(moved) = moved.get(&(at.0, at.1)) else { return Some(at) };
        let shift = |(from, to): &(Key, Key)| (on(to), i64::from(to.2) - i64::from(from.2), i64::from(to.3) - i64::from(from.3));
        let (sheet, rows, columns) = shift(&moved[0]);
        if moved.iter().any(|pair| shift(pair) != (sheet, rows, columns)) || (rows != 0) == (columns != 0) || sheet != on(&at) {
            return None;
        }
        // Everything below the inserted rows moved, and nothing above them.
        let along = |at: &Key| if rows != 0 { at.2 } else { at.3 };
        let stayed = pairs.iter().filter(|(from, to)| from == to && on(from) == on(&at)).map(|(from, _)| along(from)).max();
        let went = moved.iter().map(|(from, _)| along(from)).min();
        if went.is_some_and(|went| along(&at) >= went) {
            Some(Key(at.0, at.1, u32::try_from(i64::from(at.2) + rows).ok()?, u32::try_from(i64::from(at.3) + columns).ok()?))
        } else if stayed.is_some_and(|stayed| along(&at) <= stayed) {
            Some(at)
        } else {
            None
        }
    })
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

    /// What these blocks are called, each by another name: with the worksheet where the cell alone would not tell.
    pub fn called(self, session: Session, blocks: &[Key]) -> Vec<String> {
        self.known.with(|known| {
            let name = |at: &Key| known.defined.get(at).cloned();
            let sheets = blocks.iter().any(|at| (at.0, at.1) != (blocks[0].0, blocks[0].1));
            blocks.iter().map(|at| match name(at) {
                Some(own) if blocks.iter().filter(|at| name(at).as_ref() == Some(&own)).count() == 1 => own,
                _ if sheets => format!("{}!{}", sheet_name(session, Sheet(at.0, at.1)), a1(*at)),
                _ => a1(*at),
            }).collect()
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn what_was_recorded_goes_where_its_block_goes() {
        let at = |sheet, row, column| Key(sheet, 0, row, column);
        let names = |cells: &[(Key, &str)]| cells.iter().map(|(at, name)| (*at, (*name).to_owned())).collect::<BTreeMap<_, _>>();
        let before = names(&[(at(0, 2, 2), "Tap"), (at(0, 3, 2), "Leak"), (at(0, 4, 2), "Level"), (at(1, 2, 2), "Time.Tick")]);
        assert!(moves(&before, &before).is_none());
        // A row above Leak: what has no name goes along below it, and stays above it.
        let now = names(&[(at(0, 2, 2), "Tap"), (at(0, 4, 2), "Leak"), (at(0, 5, 2), "level"), (at(1, 2, 2), "Time.Tick")]);
        let to = moves(&before, &now).unwrap();
        assert_eq!([at(0, 2, 2), at(0, 3, 2), at(0, 4, 2), at(0, 9, 4), at(0, 1, 4), at(1, 7, 1)].map(to),
            [Some(at(0, 2, 2)), Some(at(0, 4, 2)), Some(at(0, 5, 2)), Some(at(0, 10, 4)), Some(at(0, 1, 4)), Some(at(1, 7, 1))]);
        // One block that was moved by itself says nothing of the others.
        let now = names(&[(at(0, 2, 2), "Tap"), (at(0, 9, 7), "Leak"), (at(0, 4, 2), "Level")]);
        let to = moves(&before, &now).unwrap();
        assert_eq!((to(at(0, 3, 2)), to(at(0, 6, 2))), (Some(at(0, 9, 7)), None));
    }
}
