//! The frozen grid's cell and geometry atoms over the shared bounded tile records.
use crate::projection::{Area, Cell, Geometry, Key};
use serde::{Deserialize, Serialize};
pub use calc_skin::tiles::{
    CELL_BYTES, MAX_PENDING_REQUESTS, MAX_PUBLICATION_BYTES, MAX_PUBLICATION_RECORDS,
    MAX_SUBSCRIPTIONS, MAX_TILE_BYTES, MAX_TILE_CELLS, MAX_TILE_RECORDS, TileBarrier, TileStamp,
};

pub type TileBatch = calc_skin::tiles::TileBatch<Cell, GeometryFragment>;

const GEOMETRY_BASE_BYTES: usize = 1024;
const GEOMETRY_COVERAGE_BYTES: usize = 64;
const GEOMETRY_AXIS_BYTES: usize = 128;
const GEOMETRY_MERGE_BYTES: usize = 128;

/// The sheet's geometry starts with its full snapshot header. Large lists can continue in
/// later fragments in the same publication, before the first cells. The complete header
/// retains the wire representation used when there is no continuation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum GeometryFragment {
    Sheet(Geometry),
    Continued { continuation: GeometryContinuation },
}

/// List entries that extend an earlier geometry header for the same sheet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeometryContinuation {
    rows: Vec<(u32, Option<f64>, bool)>,
    columns: Vec<(u32, u32, Option<f64>, bool)>,
    coverage: Vec<Area>,
    merges: Vec<Area>,
}

impl GeometryContinuation {
    pub(crate) fn retained_bytes(&self) -> usize {
        geometry_list_bytes(self.rows.len(), self.columns.len(), self.coverage.len(), self.merges.len())
    }

    pub(crate) fn extend(&self, geometry: &mut Geometry) {
        geometry.rows.extend(&self.rows);
        geometry.columns.extend(&self.columns);
        geometry.coverage.extend(&self.coverage);
        geometry.merges.extend(&self.merges);
    }
}

impl GeometryFragment {
    pub fn retained_bytes(&self) -> usize {
        match self {
            Self::Sheet(geometry) => geometry_bytes(geometry),
            Self::Continued { continuation } => GEOMETRY_BASE_BYTES.saturating_add(continuation.retained_bytes()),
        }
    }

    /// Partition workbook-owned lists so each part fits in a fragment of the given payload budget.
    pub fn split(mut geometry: Geometry, budget: usize) -> Result<Vec<Self>, &'static str> {
        if geometry_bytes(&geometry) <= budget {
            return Ok(vec![Self::Sheet(geometry)]);
        }
        let error = "Sheet geometry exceeds the tile fragment budget";
        let payload = budget.checked_sub(GEOMETRY_BASE_BYTES)
            .filter(|&bytes| bytes >= GEOMETRY_AXIS_BYTES)
            .ok_or(error)?;
        let mut rows = std::mem::take(&mut geometry.rows).into_iter();
        let mut columns = std::mem::take(&mut geometry.columns).into_iter();
        let mut coverage = std::mem::take(&mut geometry.coverage).into_iter();
        let mut merges = std::mem::take(&mut geometry.merges).into_iter();
        if geometry_bytes(&geometry) > budget {
            return Err(error);
        }
        let mut parts = vec![Self::Sheet(geometry)];
        while rows.len() + columns.len() + coverage.len() + merges.len() > 0 {
            let mut left = payload;
            let continuation = GeometryContinuation {
                rows: take_geometry_entries(&mut rows, &mut left, GEOMETRY_AXIS_BYTES),
                columns: take_geometry_entries(&mut columns, &mut left, GEOMETRY_AXIS_BYTES),
                coverage: take_geometry_entries(&mut coverage, &mut left, GEOMETRY_COVERAGE_BYTES),
                merges: take_geometry_entries(&mut merges, &mut left, GEOMETRY_MERGE_BYTES),
            };
            parts.push(Self::Continued { continuation });
        }
        Ok(parts)
    }
}

fn take_geometry_entries<T>(entries: &mut std::vec::IntoIter<T>, left: &mut usize, bytes: usize) -> Vec<T> {
    let count = entries.len().min(*left / bytes);
    *left -= count * bytes;
    entries.by_ref().take(count).collect()
}

impl calc_skin::tiles::TileCell for Cell {
    fn key(&self) -> Key {
        self.at
    }

    fn set_key(&mut self, at: Key) {
        self.at = at;
    }

    fn retained_bytes(&self) -> usize {
        Cell::retained_bytes(self)
    }
}

impl calc_skin::tiles::TileGeometry for GeometryFragment {
    fn retained_bytes(&self) -> usize {
        self.retained_bytes()
    }
}

impl Cell {
    /// What the cell retains: its inline size plus the bytes of its strings. The wire form is
    /// bounded separately by the length of the encoded fragment, so no escaping factor is charged.
    pub fn retained_bytes(&self) -> usize {
        let mut strings = vec![
            self.text.as_str(),
            self.kind.as_str(),
            self.input.as_str(),
            self.why.as_str(),
        ];
        strings.extend(
            [
                self.color.as_deref(),
                self.owner.as_deref(),
                self.error_meaning.as_deref(),
                self.style.family.as_deref(),
                self.style.horizontal.as_deref(),
                self.style.vertical.as_deref(),
                self.style.unsupported.as_deref(),
            ]
            .into_iter()
            .flatten(),
        );
        if let Some(c) = &self.conditional {
            strings.extend(
                [
                    c.fill.as_deref(),
                    c.font_color.as_deref(),
                    c.bar.as_ref().map(|b| b.1.as_str()),
                    c.icon.as_ref().map(|i| i.0.as_str()),
                ]
                .into_iter()
                .flatten(),
            );
        }
        let mut brush_bytes = 0usize;
        if let Some(brush) = &self.style.brush {
            match brush {
                crate::projection::FillShown::Pattern {
                    name,
                    foreground,
                    background,
                } => strings.extend([name.as_str(), foreground.as_str(), background.as_str()]),
                crate::projection::FillShown::Gradient { kind, stops, .. } => {
                    strings.push(kind.as_str());
                    strings.extend(stops.iter().map(|(_, color)| color.as_str()));
                    brush_bytes = stops.len().saturating_mul(64);
                }
            }
        }
        for edge in self
            .style
            .borders
            .iter()
            .chain(self.style.diagonal.iter())
            .flatten()
        {
            strings.push(edge.style.as_str());
            strings.extend(edge.color.as_deref());
        }
        strings
            .into_iter()
            .fold(CELL_BYTES.saturating_add(brush_bytes), |n, s| {
                n.saturating_add(s.len())
            })
    }
}
fn geometry_list_bytes(rows: usize, columns: usize, coverage: usize, merges: usize) -> usize {
    rows.saturating_add(columns)
        .saturating_mul(GEOMETRY_AXIS_BYTES)
        .saturating_add(coverage.saturating_mul(GEOMETRY_COVERAGE_BYTES))
        .saturating_add(merges.saturating_mul(GEOMETRY_MERGE_BYTES))
}

pub fn geometry_bytes(g: &Geometry) -> usize {
    GEOMETRY_BASE_BYTES
        .saturating_add(geometry_list_bytes(g.rows.len(), g.columns.len(), g.coverage.len(), g.merges.len()))
        .saturating_add(
            g.edit_refusal
                .as_ref()
                .map_or(0, |s| s.len().saturating_mul(6)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_per_cell_charge_covers_the_inline_cell() {
        assert!(
            std::mem::size_of::<Cell>() <= CELL_BYTES,
            "Cell is now {} bytes",
            std::mem::size_of::<Cell>()
        );
    }
}
