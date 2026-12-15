use calc_value::{CellKey, GridArea, SheetId};
use serde::{Deserialize, Serialize};

/// A cell: its sheet's slot and generation, its row and its column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Key(pub u32, pub u32, pub u32, pub u32);

impl Key {
    pub fn of(at: CellKey) -> Key {
        Key(
            at.sheet().slot(),
            at.sheet().generation(),
            at.row(),
            at.column(),
        )
    }

    pub fn cell(self) -> Option<CellKey> {
        CellKey::new(SheetId::from_parts(self.0, self.1), self.2, self.3).ok()
    }
}

/// A sheet: its slot and generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Sheet(pub u32, pub u32);

impl Sheet {
    pub fn of(sheet: SheetId) -> Sheet {
        Sheet(sheet.slot(), sheet.generation())
    }

    pub fn id(self) -> SheetId {
        SheetId::from_parts(self.0, self.1)
    }
}

/// An orthogonal movement on a worksheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// An area: its first and last cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Area(pub Key, pub Key);

impl Area {
    pub fn of(area: GridArea) -> Area {
        Area(Key::of(area.first()), Key::of(area.last()))
    }

    /// The selection corner opposite the active corner.
    pub fn opposite(self, anchor: Key) -> Key {
        let row = if anchor.2 == self.0.2 { self.1.2 } else { self.0.2 };
        let column = if anchor.3 == self.0.3 { self.1.3 } else { self.0.3 };
        Key(anchor.0, anchor.1, row, column)
    }

    pub fn area(self) -> Option<GridArea> {
        GridArea::new(self.0.cell()?, self.1.cell()?).ok()
    }
}

/// Enclose each merge touched by a selection, including those reached by an expansion.
/// A new pass is needed when the rectangle grows into an earlier merge in the list.
pub fn expand_for_merges(mut target: GridArea, merges: impl Iterator<Item = GridArea> + Clone) -> GridArea {
    loop {
        let expanded = merges.clone().fold(target, |current, merged| {
            if current.intersection(merged).is_none() {
                return current;
            }
            let first = CellKey::new(
                current.sheet(),
                current.first().row().min(merged.first().row()),
                current.first().column().min(merged.first().column()),
            ).expect("valid upper-left corner");
            let last = CellKey::new(
                current.sheet(),
                current.last().row().max(merged.last().row()),
                current.last().column().max(merged.last().column()),
            ).expect("valid lower-right corner");
            GridArea::new(first, last).expect("one worksheet")
        });
        if expanded == target {
            return target;
        }
        target = expanded;
    }
}
