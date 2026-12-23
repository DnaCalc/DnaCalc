//! Join binary fragments and control updates before publishing a workbook frame.

use calc_skin::grid::Area;
use calc_skin::tiles::{MAX_PUBLICATION_BYTES, MAX_TILE_CELLS, TileBatch, TileStamp, decode_tiles};
use calc_skin::{CellWindow, Frame, Refusal, Update, WatchId, WorkbookCell};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct TileFrames {
    publications: BTreeMap<WatchId, Received>,
}

struct Received {
    stamp: TileStamp,
    next: u32,
    sealed: bool,
    retained: usize,
    window: CellWindow,
}

/// A workbook frame with its cells. `lost` says that a window's cells did not all arrive with it: that watch keeps the
/// answer it had, everything else in the frame stands, and the host must send its windows again.
pub struct Finished {
    pub frame: Frame,
    pub transaction: Option<u64>,
    pub lost: bool,
}

impl TileFrames {
    pub fn fragment(&mut self, stamp: TileStamp, bytes: &[u8]) -> Result<(), Refusal> {
        let batch: TileBatch<WorkbookCell, Area> =
            decode_tiles(bytes).map_err(Refusal::Transport)?;
        if stamp != batch.stamp || !stamp.reset || !batch.removed.is_empty() {
            return Err(Refusal::Transport("Inconsistent tile window".into()));
        }
        let watch = WatchId(stamp.id);
        if let Some(held) = self.publications.get(&watch).filter(|held| held.stamp != stamp) {
            // Of two publications of one window only the later counts, whichever comes first.
            if (stamp.workbook, stamp.transaction) < (held.stamp.workbook, held.stamp.transaction) {
                return Ok(());
            }
            self.publications.remove(&watch);
        }
        let retained: usize = self.publications.values().map(|held| held.retained).sum();
        let added = batch.retained_bytes().saturating_add(bytes.len());
        if retained.saturating_add(added) > MAX_PUBLICATION_BYTES {
            self.publications.clear();
            return Err(Refusal::Transport(
                "Tile frame exceeds its byte limit".into(),
            ));
        }
        let stream = self
            .publications
            .entry(watch)
            .or_insert_with(|| Received {
                stamp,
                next: 0,
                sealed: false,
                retained: 0,
                window: CellWindow {
                    areas: Vec::new(),
                    cells: Vec::new(),
                },
            });
        if stream.sealed
            || stream.next != batch.fragment
            || (stream.next != 0 && !batch.geometry.is_empty())
        {
            self.publications.clear();
            return Err(Refusal::Transport(
                "Tile fragments are out of sequence".into(),
            ));
        }
        if stream.window.cells.len().saturating_add(batch.cells.len()) > MAX_TILE_CELLS {
            self.publications.clear();
            return Err(Refusal::Transport(
                "Tile frame exceeds its cell limit".into(),
            ));
        }
        stream.next += 1;
        stream.sealed = batch.final_fragment;
        stream.retained += added;
        stream
            .window
            .areas
            .extend(batch.geometry.into_iter().map(|(_, area)| area));
        stream.window.cells.extend(batch.cells);
        Ok(())
    }

    pub fn finish(&mut self, mut frame: Frame) -> Finished {
        // Whatever this frame does not name came too late for its own.
        let mut publications = std::mem::take(&mut self.publications);
        let stamp = frame.stamp;
        let mut transaction = None;
        let mut lost = false;
        frame.updates.retain_mut(|update| {
            let Update::Tiles { watch, coverage, barrier } = update else { return true };
            let received = publications.remove(watch).filter(|received| {
                received.sealed
                    && received.stamp.barrier() == *barrier
                    && received.stamp.workbook == stamp.workbook.0
                    && received.stamp.revision == stamp.model.0
                    && *transaction.get_or_insert(barrier.transaction) == barrier.transaction
            });
            let Some(body) = received.and_then(|received| serde_json::to_value(received.window).ok()) else {
                lost = true;
                return false;
            };
            *update = Update::Ready { watch: *watch, coverage: coverage.clone(), body };
            true
        });
        Finished { frame, transaction, lost }
    }
}
