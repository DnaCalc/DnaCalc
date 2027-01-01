use crate::{Refusal, Stamp, ViewId};
use serde::{Deserialize, Serialize};

pub use calc_macro_security::{MacroPolicy, MacroSecurity};

/// The reason of the [`Refusal::Invalid`] that a press on an object with a macro gets while the file's macros are off. A
/// page that can let them run ([`FileMacros::offers_guarded`]) asks for that, and presses again.
pub const MACRO_IS_OFF: &str = "Its macro runs when the file's macros are on.";

/// Status of the project in this file. Only the native carrier supplies its origin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileMacros {
    pub policy: MacroPolicy,
    pub enabled: bool,
    pub blocked: Option<String>,
    pub error: Option<String>,
    /// Whether Windows compatibility is on for this workbook. `None` where there is no such choice: on Windows and on
    /// pages.
    #[serde(default)]
    pub windows_compatibility: Option<bool>,
    /// The levels the person can choose for this workbook ([`crate::Operation::SetWorkbookMacros`]), new in 1.79. Empty
    /// while the level is pinned, and on a page for a file that is known to be from the internet or the network. A page
    /// offers Off and Guarded, and forgets the choice with the workbook.
    #[serde(default)]
    pub levels: Vec<MacroSecurity>,
    /// The workbook has no macros. Its level says what its formulas may reach, which matters for a file from the
    /// internet or the network while the default is Unguarded.
    #[serde(default)]
    pub formulas_only: bool,
    /// What the person had chosen for this file before something other than DNA Calc changed it. The choice does not
    /// hold any more.
    #[serde(default)]
    pub changed: Option<MacroSecurity>,
    /// What the formulas of a workbook at Unguarded ask for outside it and do not get, because a Guarded macro changed
    /// the workbook: each a function and what it asks for. [`crate::Operation::SetWorkbookMacros`] with the workbook's
    /// own level as it is allows them.
    #[serde(default)]
    pub held_formulas: Vec<String>,
}

impl FileMacros {
    /// Nobody has decided about this file, and its macros do not run.
    pub fn undecided(&self) -> bool {
        self.policy.own().is_none() && !self.enabled
    }

    /// One word of the person starts the file's macros at Guarded.
    pub fn offers_guarded(&self) -> bool {
        self.undecided() && !self.formulas_only && self.levels.contains(&MacroSecurity::Guarded)
    }

    /// The level that the file's macros have now. The default of a page does not start a file.
    pub fn runs_at(&self) -> MacroSecurity {
        if self.undecided() && self.blocked.is_some() { MacroSecurity::Off } else { self.policy.level() }
    }
}

/// The operator's preflight for one named procedure in the current workbook.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroReview {
    pub mode: MacroSecurity,
    /// The levels the person can choose as the default.
    pub available_modes: Vec<MacroSecurity>,
    /// Where `mode` comes from, new in 1.79.
    #[serde(default)]
    pub policy: MacroPolicy,
    pub procedure: Option<String>,
    pub module_source: Option<String>,
    pub reach: Vec<String>,
    pub grants: Vec<String>,
    pub blocked: Option<String>,
    /// A single use on the carrier that reviewed it.
    pub approval: Option<u64>,
    /// Whether Unguarded macros and add-ins may read and change macro code. `None` where no macro can: in a page, say.
    /// New in 1.95.
    #[serde(default)]
    pub code_access: Option<bool>,
    /// The macros that Excel's Macro box lists, each with its module before it. New in 1.124.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroDenial {
    pub capability: String,
    pub subject: String,
}

/// Observed effects of the approved invocation, including denials handled by VBA itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroRun {
    pub stamp: Stamp,
    pub procedure: String,
    pub denials: Vec<MacroDenial>,
    pub error: Option<Refusal>,
    /// Every Excel member the macro asked for that DNA Calc does not have, each once, also when VBA caught the
    /// error and the macro went on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// The last request about an outside object (COM) that failed, also when VBA caught its error:
    /// where it stands, what was asked, who decided and what the COM server answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
}

/// Presentation requests emitted by a macro through the workbook carrier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewRequest {
    Switch { view: ViewId, sheet: Option<String> },
    ShowPanel { panel: String, shown: bool },
    /// The macro that a click started has ended, after a question, and leaves the click its own effect: edit the cell `at`, or
    /// open its menu. New in 1.91.
    FinishClick { at: crate::grid::Key, right: bool },
    /// Press these keys for the person (`SendKeys`), in this window only. New in 1.96.
    PressKeys { keys: Vec<PressedKey> },
    /// Code scrolled this window on `sheet`: its first scrolling cell is (`row`, `column`). `show_active`: a cell was
    /// selected after that, so the window goes on to the active cell where it is out of view. New in 1.107.
    ScrollTo { sheet: crate::grid::Sheet, row: u32, column: u32, show_active: bool },
    /// Run the ribbon's command with this Office identifier for the person (`CommandBars.ExecuteMso`), in this window
    /// only. New in 1.111.
    RunOfficeCommand { id: String },
}

/// A key by the browser's name for it, and what is held down with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PressedKey {
    pub key: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ctrl: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alt: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shift: bool,
}
