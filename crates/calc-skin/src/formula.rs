//! Requests available to a formula view without a workbook port.

use crate::{
    CalcGeneration, ConditionalRule, FormulaOperation, NativeProvider, ProviderCatalog, Refusal,
    Shown, Stamp, TestOutcome, TestSuite,
    grid::{Key, Sheet},
    parts::Trace,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    pub formula: String,
    pub culture: String,
    pub number_format: String,
    pub now: Option<f64>,
    #[serde(default)]
    pub inputs: Vec<TestInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<CallerSnapshot>,
    /// An explicitly opened scratch worksheet for a formula-only session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scratch: Option<ScratchSheet>,
    /// Serial dates count from 1904 (the workbook's date system). A caller snapshot's own
    /// `date_1904` also selects it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub date_1904: bool,
    /// The formula is entered in the legacy (pre-dynamic-array) form: implicit intersection,
    /// one value, as an older Excel evaluates it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legacy: bool,
}

impl Default for Trial {
    fn default() -> Self {
        Self {
            formula: String::new(),
            culture: "en-US".into(),
            number_format: "General".into(),
            now: None,
            inputs: Vec::new(),
            caller: None,
            scratch: None,
            date_1904: false,
            legacy: false,
        }
    }
}

/// One worksheet with a single formula and a bounded grid of editable constants.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScratchSheet {
    /// The worksheet name used to bind sheet-qualified references.
    pub sheet: String,
    /// The A1 address of the single formula.
    pub formula_cell: String,
    /// Text entered in the scratch cells, in row-major order. Omitted entries are blank.
    pub cells: Vec<String>,
}

impl ScratchSheet {
    /// The number of rows in the scratch grid.
    pub const ROWS: u32 = 12;
    /// The number of columns in the scratch grid.
    pub const COLUMNS: u32 = 8;
}

impl Default for ScratchSheet {
    fn default() -> Self {
        Self { sheet: "Sheet1".into(), formula_cell: "H1".into(), cells: Vec::new() }
    }
}

/// A detached excerpt of a workbook at one calculation generation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CallerSnapshot {
    pub at: Key,
    pub stamp: Stamp,
    pub sheets: Vec<CallerSheet>,
    pub precedents: Vec<SnapshotCell>,
    pub date_1904: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallerSheet {
    pub sheet: Sheet,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SnapshotCell {
    pub at: Key,
    pub shown: Shown<RawValue>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArrayPosition {
    pub row: usize,
    pub column: usize,
}

pub const ARRAY_PAGE_ROWS: usize = 32;
pub const ARRAY_PAGE_COLUMNS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestInput {
    pub name: String,
    pub constant: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FormulaQuery {
    Evaluate(Trial),
    /// Evaluates a comparison formula or Gallery plate without replacing the pageable result.
    EvaluateUnpinned(Trial),
    /// Evaluates a linked example with the built-in catalogue only.
    Preview(Trial),
    Providers,
    ExportWorkbook(Trial),
    OpenWorkbook(Vec<u8>),
    RunSuite(TestSuite),
    ConditionalFormat {
        calc: CalcGeneration,
        position: ArrayPosition,
        rule: ConditionalRule,
    },
    ArrayWindow {
        calc: CalcGeneration,
        position: ArrayPosition,
    },
    Trace(Trial),
    /// Evaluates the trial and answers with the native add-in calls it made ([`crate::Stage`]).
    Stage(Trial),
    EvaluatePart {
        trial: Trial,
        start: usize,
        len: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FormulaAnswer {
    Evaluated(Shown<TrialValue>),
    Steps(Trace),
    Part(crate::parts::PartValue),
    Providers(ProviderCatalog),
    Stage(crate::Stage),
    ProviderCandidate(Option<NativeProvider>),
    File(Vec<u8>),
    Opened(Trial),
    NativeWorkbook(crate::NativeWorkbookAnswer),
    TestResults(Vec<TestOutcome>),
    Conditional {
        result: Shown<TrialValue>,
        notes: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TrialValue {
    Scalar(TrialCell),
    Array {
        rows: usize,
        columns: usize,
        position: ArrayPosition,
        cells: Vec<Vec<TrialCell>>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrialCell {
    pub raw: RawValue,
    pub formatted: String,
    #[serde(default)]
    pub conditional_match: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RawValue {
    Number { bits: u64 },
    Text(Vec<u16>),
    Logical(bool),
    Error(String),
    Blank,
    Other { kind: String, display: String },
}

impl RawValue {
    pub fn display(&self) -> String {
        match self {
            Self::Number { bits } => f64::from_bits(*bits).to_string(),
            Self::Text(units) => String::from_utf16_lossy(units),
            Self::Logical(true) => "TRUE".into(),
            Self::Logical(false) => "FALSE".into(),
            Self::Blank => String::new(),
            Self::Error(code) | Self::Other { display: code, .. } => code.clone(),
        }
    }
}

/// A local host can answer immediately. A bridged host can answer after the request returns.
pub type FormulaReply = Box<dyn FnOnce(Result<FormulaAnswer, Refusal>)>;

pub trait FormulaPort {
    fn ask(&self, query: FormulaQuery, complete: FormulaReply);

    fn operate(&self, operation: FormulaOperation, complete: FormulaReply);
}

/// A formula-only handoff. Caller data and previous results are absent from the URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormulaLink(pub String);

impl FormulaLink {
    pub fn fragment(&self) -> String {
        use std::fmt::Write;
        let mut fragment = "#f=".to_owned();
        for byte in self.0.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    fragment.push(char::from(byte));
                }
                _ => write!(fragment, "%{byte:02X}").expect("writing to a string"),
            }
        }
        fragment
    }

    pub fn from_fragment(fragment: &str) -> Option<Self> {
        let mut encoded = fragment.strip_prefix("#f=")?.split('&').next()?.bytes();
        let mut decoded = Vec::new();
        while let Some(byte) = encoded.next() {
            if byte == b'%' {
                let high = char::from(encoded.next()?).to_digit(16)?;
                let low = char::from(encoded.next()?).to_digit(16)?;
                decoded.push(((high << 4) | low) as u8);
            } else {
                decoded.push(byte);
            }
        }
        String::from_utf8(decoded).ok().map(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fragment_preserves_exact_formula_text() {
        let link = FormulaLink("=LET(x, \"😃+&%\",\n x)".into());
        let fragment = link.fragment();
        assert!(fragment.starts_with("#f=%3DLET"));
        assert_eq!(FormulaLink::from_fragment(&fragment), Some(link));
        assert_eq!(FormulaLink::from_fragment("#f=%FC"), None);
        assert_eq!(FormulaLink::from_fragment("#f=%x1"), None);
    }
}
