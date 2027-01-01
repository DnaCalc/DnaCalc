//! Whether a formula can be worked out for values that no cell has, without calculating the workbook, and what prevents
//! it (fast-calc, docs/design/fast-calc/SPEC.md).

use super::{CompiledPlan, Instruction};
use calc_func::BeyondArguments;
use calc_func::value::GridArea;

/// Why fast-calc gives no value for a cell, or what a search should know about one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// A user function makes its formula volatile.
    Volatile,
    /// A user function reads these cells, which are not among its arguments.
    ReadsOtherCells(GridArea),
    /// A user function asks for the active sheet or uses the workbook in another way than through its arguments.
    AsksTheWorkbook,
    /// A user function gives its value later.
    Asynchronous,
    /// User functions aren't called at this moment, and the formula calls one.
    NotCalled,
    /// A user function asked not to be used while values are tried, for this reason.
    HeldBack(String),
    /// The value comes from outside: RTD, a web service, a file.
    LiveData,
    /// The cell belongs to a data table that the inputs change.
    DataTable,
    /// The cell is part of a circular reference.
    Circular,
    /// There is no value, for this reason: a function the engine doesn't have, for one.
    Unavailable(String),
    /// The cell has no value yet.
    NotCalculated,
    /// The cell can't hold the value that is tried: this kind of value.
    NotAnInput(&'static str),
    /// The cell has no slope, for this reason; its value is there.
    NoSlope(&'static str),
    /// Remark: a macro or an add-in function is called for each trial.
    UserFunction,
    /// Remark: with the values that the cells hold, a macro or an add-in function gives something else in a trial than its
    /// cell shows.
    UnlikeTheSheet,
    /// Remark: the formula reads another workbook, whose values stay.
    LinkedWorkbook,
    /// Remark: the formula draws random numbers, which stay the same for all trials.
    Random,
    /// Remark: the formula works out which cells it reads, so another trial may lead elsewhere.
    WorkedOutAddress,
    /// Remark: the workbook calculates with the precision that is displayed.
    PrecisionAsDisplayed,
}

impl Why {
    /// Whether it leaves fast-calc without a value. The others are remarks.
    pub fn prevents(&self) -> bool {
        !matches!(
            self,
            Self::UserFunction | Self::UnlikeTheSheet | Self::LinkedWorkbook | Self::Random | Self::WorkedOutAddress | Self::PrecisionAsDisplayed
        )
    }
}

impl Why {
    /// A short name that stays the same, for programs.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Volatile => "Volatile",
            Self::ReadsOtherCells(_) => "ReadsOtherCells",
            Self::AsksTheWorkbook => "AsksTheWorkbook",
            Self::Asynchronous => "Asynchronous",
            Self::NotCalled => "NotCalled",
            Self::HeldBack(_) => "HeldBack",
            Self::LiveData => "LiveData",
            Self::DataTable => "DataTable",
            Self::Circular => "Circular",
            Self::Unavailable(_) => "Unavailable",
            Self::NotCalculated => "NotCalculated",
            Self::NotAnInput(_) => "NotAnInput",
            Self::NoSlope(_) => "NoSlope",
            Self::UserFunction => "UserFunction",
            Self::UnlikeTheSheet => "UnlikeTheSheet",
            Self::LinkedWorkbook => "LinkedWorkbook",
            Self::Random => "Random",
            Self::WorkedOutAddress => "WorkedOutAddress",
            Self::PrecisionAsDisplayed => "PrecisionAsDisplayed",
        }
    }

    /// Whether it is what a macro, an add-in function or a source of live data does, which a copy of the workbook has
    /// not.
    pub fn is_of_a_user_function(&self) -> bool {
        matches!(
            self,
            Self::Volatile | Self::ReadsOtherCells(_) | Self::AsksTheWorkbook | Self::Asynchronous | Self::NotCalled | Self::HeldBack(_) | Self::LiveData | Self::UserFunction | Self::UnlikeTheSheet
        )
    }
}

impl From<BeyondArguments> for Why {
    fn from(what: BeyondArguments) -> Self {
        match what {
            BeyondArguments::Volatile => Self::Volatile,
            BeyondArguments::LiveData => Self::LiveData,
            BeyondArguments::Cells(area) => Self::ReadsOtherCells(area),
            BeyondArguments::Workbook => Self::AsksTheWorkbook,
            BeyondArguments::Later => Self::Asynchronous,
            BeyondArguments::NotCalled => Self::NotCalled,
            BeyondArguments::HeldBack(reason) => Self::HeldBack(reason.to_string()),
        }
    }
}

impl CompiledPlan {
    /// What the formula alone tells about fast-calc: what prevents it and what is worth a remark, each with the function
    /// it comes from. A user function shows the rest only when it runs.
    pub fn allows(&self, functions: Option<&crate::CallableTable>) -> Vec<(Option<String>, Why)> {
        let mut found: Vec<(Option<String>, Why)> = Vec::new();
        let mut add = |function: Option<&str>, why: Why| {
            let entry = (function.map(str::to_owned), why);
            if !found.contains(&entry) {
                found.push(entry);
            }
        };
        for instruction in self.blocks.iter().flatten() {
            match instruction {
                Instruction::UserCall { name, binding, .. } => {
                    let function = binding.as_ref().and_then(|binding| functions?.resolve(*binding));
                    let always = function.and_then(|function| function.always_beyond_arguments());
                    // A name that no function has gives #NAME?, in a calculation too.
                    // One that promises to use its arguments alone is like a built-in one.
                    if let Some(function) = function && (always.is_some() || !function.uses_only_arguments()) {
                        add(Some(name), always.map_or(Why::UserFunction, Why::from));
                    }
                }
                Instruction::Call { target, .. } | Instruction::LazyCall { target, .. } | Instruction::Function(target) => {
                    let name = target.0.spelling();
                    match name {
                        "RAND" | "RANDBETWEEN" | "RANDARRAY" => add(Some(name), Why::Random),
                        "OFFSET" | "INDIRECT" => add(Some(name), Why::WorkedOutAddress),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if self.reads_external_links() {
            add(None, Why::LinkedWorkbook);
        }
        found
    }

    /// Whether an evaluation may call one of `functions`: the formula names one, or runs criteria, which are formulas
    /// of their own.
    pub fn may_call(&self, functions: &crate::CallableTable) -> bool {
        self.has_user_calls() || !functions.is_empty() && self.runs_criteria()
    }
}
