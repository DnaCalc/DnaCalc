use crate::grid::{Area, Direction, Key, Sheet};
use calc_syntax::{AnchorId, DocId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ViewId(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NameScope {
    Workbook,
    Sheet(Sheet),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TablePart {
    All,
    Data,
    Headers,
    Totals,
    Columns { first: String, last: String },
}

/// An Excel workbook source or selection of worksheet objects.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SourceRef {
    Cells { sheet: Sheet, areas: Vec<Area> },
    Spill { anchor: Key },
    Name { scope: NameScope, name: String },
    Table { name: String, part: TablePart },
    Object { sheet: Sheet, name: String },
    Sheet(Sheet),
    Workbook,
    /// An ordered selection of distinct objects on one worksheet.
    Objects { sheet: Sheet, names: Vec<String> },
}

impl SourceRef {
    pub fn object_names(&self) -> Option<(Sheet, &[String])> {
        match self {
            Self::Object { sheet, name } => Some((*sheet, std::slice::from_ref(name))),
            Self::Objects { sheet, names } => Some((*sheet, names)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ViewItemRef {
    pub view: ViewId,
    pub doc: DocId,
    pub item: String,
}

/// Worksheet boundaries relative to the active cell or visible panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SheetBoundary {
    RowStart,
    SheetStart,
    UsedEnd,
    RowEnd,
}

/// The keys that move the active cell by one. On a protected sheet that limits selecting, the host decides where
/// they lead ([`Target::LimitedKey`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LimitedKey {
    Left,
    Right,
    Up,
    Down,
    Tab,
    BackTab,
    Enter,
    BackEnter,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target {
    Source(SourceRef),
    Anchor(AnchorId),
    Item(ViewItemRef),
    /// Navigate along the current selection through occupied runs or across blank gaps.
    DataEdge { direction: Direction, extend: bool },
    Boundary(SheetBoundary),
    /// Extend the selection from its active cell to a worksheet boundary; the active cell stays.
    ExtendToBoundary(SheetBoundary),
    /// Leave object mode and reveal the window's underlying selection, including its active cell.
    ReturnToCells,
    /// A worksheet, with the cells it last had selected or was saved with. Sent from contract 1.6 on.
    Sheet(Sheet),
    /// Where this key leads on a protected sheet whose locked or unlocked cells cannot be selected. Sent from
    /// contract 1.20 on.
    LimitedKey(LimitedKey),
    /// A place a person typed in the Name Box: selected also where the sheet's protection limits selecting, as in
    /// Excel. Sent from contract 1.41 on.
    Typed(SourceRef),
}

/// Both identities must resolve to the same source before a binding can write.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bound {
    pub anchor: AnchorId,
    pub address: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub seq: u64,
    pub target: SourceRef,
    pub active: Option<Key>,
    pub grouped: Vec<Sheet>,
    pub item: Option<ViewItemRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectionCause {
    ClientEcho { client_seq: u64 },
    Macro { procedure: String },
    Agent { agent: String },
    History,
    Open,
}
