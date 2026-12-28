//! When the cells of a workbook were last written, and the latest write in an area.
//!
//! A formula that reads a blank cell or a range asks for the latest write there each time it is calculated. A
//! filled column of a large table writes tens of thousands of single cells, so those are kept by column and row,
//! with the latest write of each 64 and each 4,096 rows beside them. Written areas of more cells are few and are
//! looked through one by one.

use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;

use calc_value::{CellKey, GridArea, SheetId};

/// The rows of one block of the next level are 2 to this power.
const SHIFT: u32 = 6;

/// The latest version of every written cell and area. A version is never lower than the one before.
#[derive(Clone, Debug, Default)]
pub(crate) struct Written {
    columns: BTreeMap<(SheetId, u32), Column>,
    areas: HashMap<GridArea, u64>,
}

/// The written rows of one column: each row, each block of 64 rows, each block of 4,096.
#[derive(Clone, Debug, Default)]
struct Column([BTreeMap<u32, u64>; 3]);

impl Column {
    fn note(&mut self, row: u32, version: u64) {
        for (level, held) in self.0.iter_mut().enumerate() {
            let held = held.entry(row >> (SHIFT * level as u32)).or_default();
            *held = version.max(*held);
        }
    }

    /// The latest version in `rows`: whole blocks where they fit, single rows at the ends.
    fn latest(&self, rows: RangeInclusive<u32>) -> u64 {
        let (mut first, mut end) = (*rows.start(), *rows.end() + 1);
        let mut latest = 0;
        for (level, held) in self.0.iter().enumerate() {
            let mut take = |from: u32, to: u32| {
                if from < to {
                    latest = held.range(from..to).map(|(_, version)| *version).fold(latest, u64::max);
                }
            };
            let (up, down) = (first.div_ceil(1 << SHIFT) << SHIFT, end >> SHIFT << SHIFT);
            if level + 1 == self.0.len() || up >= down {
                take(first, end);
                return latest;
            }
            take(first, up);
            take(down, end);
            (first, end) = (up >> SHIFT, down >> SHIFT);
        }
        latest
    }
}

impl Written {
    pub(crate) fn note(&mut self, area: GridArea, version: u64) {
        if area.cell_count() == 1 {
            let at: CellKey = area.first();
            self.columns.entry((at.sheet(), at.column())).or_default().note(at.row(), version);
        } else {
            let held = self.areas.entry(area).or_default();
            *held = version.max(*held);
        }
    }

    /// The latest version of a write that meets `area`; 0 when there is none.
    pub(crate) fn latest(&self, area: GridArea) -> u64 {
        let (first, last) = (area.first(), area.last());
        if first == last && self.areas.is_empty() {
            // One cell, as nearly every formula reads them.
            let column = self.columns.get(&(first.sheet(), first.column()));
            return column.and_then(|column| column.0[0].get(&first.row())).copied().unwrap_or(0);
        }
        let cells = self
            .columns
            .range((first.sheet(), first.column())..=(first.sheet(), last.column()))
            .map(|(_, column)| column.latest(first.row()..=last.row()));
        let areas = self
            .areas
            .iter()
            .filter(|(held, _)| crate::contract::meets(**held, area))
            .map(|(_, version)| *version);
        cells.chain(areas).max().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every answer is that of looking through all writes one by one.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_latest_write_in_an_area_is_that_of_all_writes() {
        let sheets = [SheetId::from_parts(1, 1), SheetId::from_parts(2, 1)];
        let mut seed = 7u64;
        let mut below = |limit: u32| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as u32 % limit
        };
        let mut area = |height: u32| {
            let sheet = sheets[below(2) as usize];
            // Rows near one another, near the edges of blocks, and at the end of the sheet.
            let top = 1 + [below(200), 4_000 + below(200), 1_048_575 - below(200)][below(3) as usize];
            let bottom = (top + below(height)).min(1_048_576);
            let left = 1 + below(6);
            let cell = |row, column| CellKey::new(sheet, row, column).unwrap();
            GridArea::new(cell(top, left), cell(bottom, if height == 1 { left } else { left + below(4) })).unwrap()
        };
        let (mut written, mut all) = (Written::default(), Vec::new());
        for version in 1..=600 {
            // The first hundred are cells only.
            let at = area(if version > 100 && version % 40 == 0 { 9 } else { 1 });
            written.note(at, version);
            all.push((at, version));
            for height in [1, 70, 5_000, 1_048_576] {
                let asked = area(height);
                let expected = all.iter().filter(|(held, _)| crate::contract::meets(*held, asked)).map(|(_, version)| *version).max();
                assert_eq!(written.latest(asked), expected.unwrap_or(0), "{asked:?}");
            }
        }
    }
}
