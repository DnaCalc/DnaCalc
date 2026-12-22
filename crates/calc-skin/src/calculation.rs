//! What a page's results are calculated from (APP_AS_CALCULATION.md step 1, dc-vaqcu).

use crate::SourceRef;
use crate::grid::Area;
use serde::{Deserialize, Serialize};

/// The calculation between a page's inputs and its outputs. Every list covers what the outputs
/// depend on and stops at an input, so what only feeds an input is not in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalculationScope {
    /// The inputs, in the order they were asked about.
    pub inputs: Vec<ScopePort>,
    /// The outputs, in the order they were asked about.
    pub outputs: Vec<ScopePort>,
    /// How many formulas are calculated on the way.
    pub formulas: u64,
    /// Cells the outputs read that hold a value and are not inputs, such as a rate table.
    pub fixed: Vec<Area>,
    /// Ranges the outputs read that hold nothing.
    pub empty: Vec<Area>,
    pub needs: Vec<CalculationNeed>,
    /// What prevents the page's calculation standing alone.
    pub obstacles: Vec<CalculationObstacle>,
}

/// One bound input or output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopePort {
    /// Where it is now; `None` when its cells are gone or moved without being confirmed.
    pub source: Option<SourceRef>,
    /// An input: some output depends on it. An output: it depends on some input.
    pub linked: bool,
}

/// Something the host has to provide for the calculation, with the formulas that ask for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalculationNeed {
    pub kind: CalculationNeedKind,
    /// The function or the workbook, as the formula names it. Empty when a link names no file.
    pub name: String,
    /// The add-in or file that provides the function here, when one does.
    pub origin: Option<String>,
    /// False for a function that nothing provides here, which gives #NAME?.
    pub available: bool,
    pub cells: Vec<Area>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CalculationNeedKind {
    Clock,
    RandomNumbers,
    AddIn,
    MacroFunction,
    /// A function that nothing registered provides.
    UnknownFunction,
    OtherWorkbook,
    LiveData,
    Network,
    Files,
    /// Facts of the computer: its folders, its system, its Office version.
    Computer,
    DataConnection,
    OnlineService,
    NativeCode,
}

/// Why the calculation cannot be taken out of its workbook as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalculationObstacle {
    pub kind: CalculationObstacleKind,
    pub cells: Vec<Area>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CalculationObstacleKind {
    /// These formulas depend on each other in a circle. Each circle is reported on its own.
    Circle,
    /// Formulas whose references are worked out from an input (INDIRECT, OFFSET), so another
    /// value of the input may read other cells than those listed.
    ChosenByInput,
    /// Formulas the workbook has not bound yet: what they read is not known.
    NotBound,
    /// Cells of a what-if data table, which calculates its formula again for other inputs.
    WhatIfTable,
}
