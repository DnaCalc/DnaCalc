use crate::{Refusal, Stamp, ViewId};
use serde::{Deserialize, Serialize};

pub use calc_macro_security::{MacroPolicy, MacroSecurity};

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
}

/// The operator's preflight for one named procedure in the current workbook.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroReview {
    pub mode: MacroSecurity,
    pub available_modes: Vec<MacroSecurity>,
    pub procedure: Option<String>,
    pub module_source: Option<String>,
    pub reach: Vec<String>,
    pub grants: Vec<String>,
    pub blocked: Option<String>,
    /// A single use on the carrier that reviewed it.
    pub approval: Option<u64>,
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
}
