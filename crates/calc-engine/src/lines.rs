//! The lines one recalculation's exact lookups have searched, each with an index of what they
//! read (dc-69lqt), so that many lookups over one table read it once.
//!
//! The first search of a line reads it as if there were no index. From the second on, a search
//! asks the line's index, and only when its lookup value is not there reads on from where the
//! last one stopped, adding what it reads. So no search reads a cell the ordinary search would not
//! have read, and a single lookup over a range costs what it did.
//!
//! No index outlives the values it was made from: the authored cells and the published results
//! stand still while a recalculation lives (`step` gives up one whose revision or inputs moved), and
//! whatever changes a value the recalculation itself has handed out goes through [`Progress`]
//! (`schedule`, `stage`, `exclude`) or changes a spill's area (`forget_lines`), each of which drops
//! every line. All of them take the work by `&mut`, so no evaluation holds a line then.
//!
//! What a SUM of a whole range came to is kept here too, by the same rules (dc-flmmy): the total, and the
//! blank cells it met. A SUM whose read did anything but give values keeps nothing, and neither does one
//! that met an error. The next SUM of the range takes the total for its own.
//!
//! So are the cells of a range that SUMIFS, COUNTIF and the functions like them read, from the second read on:
//! a report asks the same few columns for each of its names.
//!
//! The lines go with the recalculation's work when it ends, and hold at most [`MOST_CELLS`] values.
//!
//! [`Progress`]: crate::read::Progress

use crate::contract::BlankRun;
use calc_fml::{ExactKey, Indexed, LineIndex};
use calc_value::{CalcValue, GridArea, NodeId};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// The most values the indexes of one recalculation hold together. A line that would go past it
/// is searched without one.
const MOST_CELLS: usize = 1 << 22;
/// The most lines a recalculation notes. Any other is searched without an index.
const MOST_LINES: usize = 1 << 16;
/// A line of at most this many cells is read as quickly as it is looked up.
const SHORT: u64 = 16;
/// The most runs of blank cells a kept sum has.
const MOST_BLANKS: usize = 32;

/// A line, and the formula whose own searches it serves alone, when what that formula reads there
/// may differ from what another reads.
type Place = (GridArea, Option<NodeId>);

/// See the module documentation.
#[derive(Debug, Default)]
pub(crate) struct Lines {
    /// `None` for a line searched once.
    lines: Mutex<HashMap<Place, Option<Arc<Mutex<Line>>>>>,
    held: AtomicUsize,
    sums: Mutex<HashMap<GridArea, calc_fml::reference::AreaSum>>,
    cells: Mutex<HashMap<GridArea, Cells>>,
}

/// What a whole range's reads by conditional functions left.
#[derive(Debug)]
enum Cells {
    ReadOnce,
    Kept(calc_fml::reference::AreaCells),
    /// Too much to keep: each reads the range itself.
    TooMuch,
}

impl Lines {
    pub(crate) fn sum(&self, area: GridArea) -> Option<calc_fml::reference::AreaSum> {
        if area.cell_count() <= SHORT {
            return None;
        }
        self.sums.lock().expect("no sum panics").get(&area).cloned()
    }

    pub(crate) fn keep_sum(&self, area: GridArea, sum: calc_fml::reference::AreaSum) {
        // Each reader of a sum records its blank runs, which must cost less than the cells do.
        if area.cell_count() <= SHORT || sum.blanks.len() > MOST_BLANKS {
            return;
        }
        let mut sums = self.sums.lock().expect("no sum panics");
        if sums.len() < MOST_LINES {
            sums.insert(area, sum);
        }
    }

    pub(crate) fn cells(&self, area: GridArea) -> Option<calc_fml::reference::AreaCells> {
        if area.cell_count() <= SHORT {
            return None;
        }
        match self.cells.lock().expect("no read panics").get(&area) {
            Some(Cells::Kept(read)) => Some(read.clone()),
            _ => None,
        }
    }

    /// Notes a read of `area`, and whether it was read before and is not kept.
    pub(crate) fn wants_cells(&self, area: GridArea) -> bool {
        if area.cell_count() <= SHORT {
            return false;
        }
        let mut cells = self.cells.lock().expect("no read panics");
        match cells.get(&area) {
            Some(read) => matches!(read, Cells::ReadOnce),
            None => {
                if cells.len() < MOST_LINES {
                    cells.insert(area, Cells::ReadOnce);
                }
                false
            }
        }
    }

    pub(crate) fn keep_cells(&self, area: GridArea, read: calc_fml::reference::AreaCells) {
        let mut cells = self.cells.lock().expect("no read panics");
        // Another thread may have kept it meanwhile.
        if matches!(cells.get(&area), Some(Cells::Kept(_))) {
            return;
        }
        let few = read.blanks.len() <= MOST_BLANKS && self.admit(read.cells.cells().len());
        cells.insert(
            area,
            if few {
                Cells::Kept(read)
            } else {
                Cells::TooMuch
            },
        );
    }

    /// The line `area`, from its second search on.
    pub(crate) fn searched(
        &self,
        area: GridArea,
        reader: Option<NodeId>,
    ) -> Option<Arc<Mutex<Line>>> {
        if area.cell_count() <= SHORT {
            return None;
        }
        let mut lines = self.lines.lock().expect("no search panics");
        let room = lines.len() < MOST_LINES;
        match lines.entry((area, reader)) {
            Entry::Occupied(mut line) => {
                Some(line.get_mut().get_or_insert_with(Arc::default).clone())
            }
            Entry::Vacant(first) => {
                if room {
                    first.insert(None);
                }
                None
            }
        }
    }

    /// Whether `more` values may be added, which they then count as.
    pub(crate) fn admit(&self, more: usize) -> bool {
        let counted = |held: usize| held.checked_add(more).filter(|held| *held <= MOST_CELLS);
        self.held
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, counted)
            .is_ok()
    }

    /// Drops every line: a value one of them was made from may have changed.
    pub(crate) fn forget(&mut self) {
        self.lines.get_mut().expect("no search panics").clear();
        self.cells.get_mut().expect("no read panics").clear();
        *self.held.get_mut() = 0;
        self.sums.get_mut().expect("no sum panics").clear();
    }
}

/// One line as far as its searches have read it, from its first cell.
#[derive(Debug, Default)]
pub(crate) struct Line {
    index: LineIndex,
    /// Where each run the reader reported ends: a search has read every cell of a run it met.
    ends: Vec<u64>,
    blanks: Vec<BlankRun>,
    /// The line holds something an index cannot answer for.
    closed: bool,
}

impl Line {
    /// How many cells of the line, from its first, have been read.
    pub(crate) fn covered(&self) -> u64 {
        self.ends.last().copied().unwrap_or(0)
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed
    }

    pub(crate) fn close(&mut self) {
        *self = Line {
            closed: true,
            ..Line::default()
        };
    }

    /// Adds a run of values and says where the search for `key` from the start ends in it. The
    /// whole run is added, as the reader hands it out whole.
    pub(crate) fn values(&mut self, values: &[CalcValue], key: &ExactKey<'_>) -> Indexed {
        let from = self.covered();
        let mut found = Indexed::Absent;
        for (at, value) in (from..).zip(values) {
            match self.index.push(at, value, key) {
                Indexed::Undecided => return Indexed::Undecided,
                Indexed::At(at) if found == Indexed::Absent => found = Indexed::At(at),
                _ => {}
            }
        }
        self.ends.push(from + values.len() as u64);
        found
    }

    pub(crate) fn blank(&mut self, len: u64) {
        let offset = self.covered();
        self.blanks.push(BlankRun { offset, len });
        self.ends.push(offset + len);
    }

    pub(crate) fn find(&self, key: &ExactKey<'_>) -> Indexed {
        self.index.find(key)
    }

    /// How many cells a search that ended at `at` has read, and the blank runs among them, as the
    /// reader reports them to a search that reads the line itself.
    pub(crate) fn read_to(&self, at: Option<u64>) -> (u64, &[BlankRun]) {
        let read = match at {
            Some(at) => self.ends[self.ends.partition_point(|&end| end <= at)],
            None => self.covered(),
        };
        let blanks = self.blanks.partition_point(|run| run.offset < read);
        (read, &self.blanks[..blanks])
    }
}
