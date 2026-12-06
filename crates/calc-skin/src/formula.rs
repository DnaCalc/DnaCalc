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
    /// Every raw value of the pinned result, for Copy and Download of an array larger than its
    /// page (dc-zr6e1), answered by [`FormulaAnswer::Values`]. Refused above
    /// [`crate::clipboard::COPY_CELL_LIMIT`] cells.
    ArrayValues {
        calc: CalcGeneration,
    },
    Trace(Trial),
    /// Evaluates the trial once with each part recorded, and answers with the result and its
    /// steps from that one pass ([`FormulaAnswer::Traced`]; fxi1 pick 7). The result is pinned
    /// for paging and conditional formatting as [`FormulaQuery::Evaluate`] pins it.
    Traced(Trial),
    /// [`FormulaQuery::Traced`] with the built-in catalogue only, as [`FormulaQuery::Preview`]
    /// evaluates a linked example: a link that opens on its steps runs no registered function.
    TracedPreview(Trial),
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
    /// The answer and the steps of the one evaluation that gave it ([`FormulaQuery::Traced`]).
    Traced {
        result: Shown<TrialValue>,
        trace: Trace,
    },
    /// Every raw value of a pinned result, row by row ([`FormulaQuery::ArrayValues`]).
    Values(Vec<Vec<RawValue>>),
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
        format!("#f={}", encode_component(&self.0))
    }

    pub fn from_fragment(fragment: &str) -> Option<Self> {
        decode_component(fragment.strip_prefix("#f=")?.split('&').next()?).map(Self)
    }
}

/// Percent-encodes `text` for a link: the unreserved characters stay, every other UTF-8 byte is
/// `%XX`. [`FormulaLink::fragment`] and [`ExplorerLink::fragment`] share it.
fn encode_component(text: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => write!(out, "%{byte:02X}").expect("writing to a string"),
        }
    }
    out
}

/// Decodes `%XX` escapes as UTF-8. A `+` stays a plus sign (formula links have always carried
/// `+` literally); a broken escape or invalid UTF-8 gives `None`.
fn decode_component(encoded: &str) -> Option<String> {
    let mut bytes = encoded.bytes();
    let mut decoded = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            decoded.push(((high << 4) | low) as u8);
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).ok()
}

/// How the Formula Explorer calculates while the formula is edited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalcMode {
    /// After a short pause in typing (the default).
    #[default]
    Auto,
    /// Only on Enter or Calculate.
    OnEnter,
}

impl CalcMode {
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::OnEnter => "enter",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "auto" => Some(Self::Auto),
            "enter" => Some(Self::OnEnter),
            _ => None,
        }
    }
}

/// A Formula Explorer link (fxi1 pick 12): the formula and what travels with it after the `#`,
/// which a browser never sends to a server. Each key is optional; unknown keys are ignored, and a
/// setting at its default is left out of [`ExplorerLink::fragment`].
///
/// | key | meaning |
/// |---|---|
/// | `f` | the formula |
/// | `in.<name>` | a named input, its value an Excel constant (one key per input) |
/// | `fmt` | the number format code (default `General`) |
/// | `loc` | the locale (default `en-US`) |
/// | `d1904`, `legacy` | `1` for the 1904 date system, for the legacy formula form |
/// | `calc` | `auto` or `enter` |
/// | `hdr` | `1`: show row and column numbers around an array result (dc-zr6e1) |
/// | `view` | a view to open: `steps`, `look`, `display`, `inputs`, `functions` |
/// | `from` | where the link came from: `daily:<id>`, `handbook:<NAME>`, `start:<n>`, `plate:<id>` |
/// | `g` | the daily puzzle choice the reader made, by its index |
/// | `guess` | `1`: hold a daily puzzle's answer back until the reader guesses |
/// | `fn` | the function to show beside the formula |
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExplorerLink {
    pub formula: Option<String>,
    pub inputs: Vec<TestInput>,
    pub format: Option<String>,
    pub locale: Option<String>,
    pub date_1904: bool,
    pub legacy: bool,
    pub calc: Option<CalcMode>,
    /// Row and column numbers around an array result: a Display option, off by default.
    pub headers: bool,
    pub view: Option<String>,
    pub from: Option<String>,
    pub choice: Option<u32>,
    pub guess: bool,
    pub function: Option<String>,
}

impl ExplorerLink {
    /// Reads a fragment (`#f=...&...`, with or without the `#`). `None` when no key of the
    /// grammar is present, or when the formula's encoding is broken.
    pub fn parse(fragment: &str) -> Option<Self> {
        let fragment = fragment.strip_prefix('#').unwrap_or(fragment);
        let mut link = Self::default();
        let mut known = false;
        for pair in fragment.split('&').filter(|pair| !pair.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let flag = value == "1" || value.eq_ignore_ascii_case("true");
            match key {
                "f" => link.formula = Some(decode_component(value)?),
                "fmt" => link.format = decode_component(value),
                "loc" => link.locale = decode_component(value),
                "d1904" => link.date_1904 = flag,
                "legacy" => link.legacy = flag,
                "calc" => link.calc = decode_component(value).and_then(|v| CalcMode::from_key(&v)),
                "hdr" => link.headers = flag,
                "view" => link.view = decode_component(value),
                "from" => link.from = decode_component(value),
                "g" => link.choice = value.parse().ok(),
                "guess" => link.guess = flag,
                "fn" => link.function = decode_component(value),
                _ => match key.strip_prefix("in.") {
                    Some(name) => match (decode_component(name), decode_component(value)) {
                        (Some(name), Some(constant)) if !name.is_empty() => {
                            link.inputs.push(TestInput { name, constant });
                        }
                        _ => continue,
                    },
                    None => continue,
                },
            }
            known = true;
        }
        known.then_some(link)
    }

    /// The fragment, `#` included, with the keys in the table's order and defaults left out.
    pub fn fragment(&self) -> String {
        let mut parts = Vec::new();
        if let Some(formula) = &self.formula {
            parts.push(format!("f={}", encode_component(formula)));
        }
        for input in &self.inputs {
            parts.push(format!(
                "in.{}={}",
                encode_component(&input.name),
                encode_component(&input.constant)
            ));
        }
        let mut text = |key: &str, value: &Option<String>, default: &str| {
            if let Some(value) = value.as_deref().filter(|value| *value != default) {
                parts.push(format!("{key}={}", encode_component(value)));
            }
        };
        text("fmt", &self.format, "General");
        text("loc", &self.locale, "en-US");
        if self.date_1904 {
            parts.push("d1904=1".into());
        }
        if self.legacy {
            parts.push("legacy=1".into());
        }
        if let Some(calc) = self.calc {
            parts.push(format!("calc={}", calc.key()));
        }
        if self.headers {
            parts.push("hdr=1".into());
        }
        let text =|key: &str, value: &Option<String>| {
            value
                .as_ref()
                .map(|value| format!("{key}={}", encode_component(value)))
        };
        parts.extend(text("view", &self.view));
        parts.extend(text("from", &self.from));
        if let Some(choice) = self.choice {
            parts.push(format!("g={choice}"));
        }
        if self.guess {
            parts.push("guess=1".into());
        }
        parts.extend(text("fn", &self.function));
        format!("#{}", parts.join("&"))
    }

    /// The link of a trial: its formula, inputs and the settings that are not at their default.
    pub fn of_trial(trial: &Trial) -> Self {
        Self {
            formula: Some(trial.formula.clone()),
            inputs: trial
                .inputs
                .iter()
                .filter(|input| !input.name.trim().is_empty())
                .cloned()
                .collect(),
            format: Some(trial.number_format.clone()),
            locale: Some(trial.culture.clone()),
            date_1904: trial.date_1904,
            legacy: trial.legacy,
            ..Self::default()
        }
    }

    /// The trial the link opens: its formula with its inputs and settings, over the defaults.
    pub fn trial(&self) -> Trial {
        let mut trial = Trial {
            formula: self.formula.clone().unwrap_or_default(),
            inputs: self.inputs.clone(),
            date_1904: self.date_1904,
            legacy: self.legacy,
            ..Trial::default()
        };
        if let Some(format) = self.format.clone().filter(|f| !f.is_empty()) {
            trial.number_format = format;
        }
        if let Some(locale) = self.locale.clone().filter(|l| !l.is_empty()) {
            trial.culture = locale;
        }
        trial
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

    fn round_trip(link: ExplorerLink) {
        let fragment = link.fragment();
        assert_eq!(ExplorerLink::parse(&fragment).as_ref(), Some(&link), "{fragment}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_link_key_round_trips() {
        let formula = Some("=ROUND(PMT(rate/12, years*12, -loan), 2)".to_owned());
        let base = || ExplorerLink { formula: formula.clone(), ..ExplorerLink::default() };
        round_trip(base());
        round_trip(ExplorerLink {
            inputs: vec![
                TestInput { name: "rate".into(), constant: "6.5%".into() },
                TestInput { name: "grid".into(), constant: "{1,2;3,4}".into() },
                TestInput { name: "label".into(), constant: "\"a&b=c\"".into() },
            ],
            ..base()
        });
        round_trip(ExplorerLink { format: Some("#,##0.00;[Red]-0".into()), ..base() });
        round_trip(ExplorerLink { locale: Some("de-DE".into()), ..base() });
        round_trip(ExplorerLink { date_1904: true, ..base() });
        round_trip(ExplorerLink { legacy: true, ..base() });
        round_trip(ExplorerLink { calc: Some(CalcMode::OnEnter), ..base() });
        round_trip(ExplorerLink { calc: Some(CalcMode::Auto), ..base() });
        round_trip(ExplorerLink { headers: true, ..base() });
        round_trip(ExplorerLink { view: Some("steps".into()), ..base() });
        round_trip(ExplorerLink { from: Some("daily:newcomer-03".into()), ..base() });
        round_trip(ExplorerLink { from: Some("handbook:NORM.S.INV".into()), ..base() });
        round_trip(ExplorerLink { choice: Some(2), ..base() });
        round_trip(ExplorerLink { guess: true, ..base() });
        round_trip(ExplorerLink { function: Some("ROUND".into()), formula: None, ..base() });
        round_trip(ExplorerLink {
            inputs: vec![TestInput { name: "x".into(), constant: "1".into() }],
            format: Some("0.00".into()),
            locale: Some("fr-FR".into()),
            date_1904: true,
            legacy: true,
            calc: Some(CalcMode::OnEnter),
            headers: true,
            view: Some("look".into()),
            from: Some("daily:expert-01".into()),
            choice: Some(0),
            guess: true,
            function: Some("PMT".into()),
            ..base()
        });
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn links_keep_todays_formula_fragments_and_leave_defaults_out() {
        // Today's links: a literal plus sign stays a plus, Unicode is percent-encoded UTF-8.
        let old = ExplorerLink::parse("#f==1+2&from=daily:newcomer-03").unwrap();
        assert_eq!(old.formula.as_deref(), Some("=1+2"));
        assert_eq!(old.from.as_deref(), Some("daily:newcomer-03"));
        let unicode = ExplorerLink::parse("#f=%3DLEN(%22%F0%9F%98%83%22)").unwrap();
        assert_eq!(unicode.formula.as_deref(), Some("=LEN(\"😃\")"));
        assert_eq!(FormulaLink::from_fragment("#f==1+2"), Some(FormulaLink("=1+2".into())));
        assert_eq!(ExplorerLink::parse("#f=%FC"), None);
        assert_eq!(ExplorerLink::parse("#section-two"), None);
        assert_eq!(ExplorerLink::parse("#f=%3D1&future=7").unwrap().formula.as_deref(), Some("=1"));
        let trial = Trial { formula: "=1".into(), ..Trial::default() };
        assert_eq!(ExplorerLink::of_trial(&trial).fragment(), "#f=%3D1");
        let set = Trial { culture: "de-DE".into(), number_format: "0.0".into(), date_1904: true, ..trial };
        let link = ExplorerLink::of_trial(&set);
        assert_eq!(link.fragment(), "#f=%3D1&fmt=0.0&loc=de-DE&d1904=1");
        assert_eq!(ExplorerLink::parse(&link.fragment()).unwrap().trial(), set);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn array_headers_are_a_link_key_off_by_default() {
        let plain = ExplorerLink { formula: Some("=SEQUENCE(3,4)".into()), ..ExplorerLink::default() };
        assert!(!plain.headers);
        assert_eq!(plain.fragment(), "#f=%3DSEQUENCE%283%2C4%29");
        let headed = ExplorerLink { headers: true, ..plain.clone() };
        assert_eq!(headed.fragment(), "#f=%3DSEQUENCE%283%2C4%29&hdr=1");
        assert!(ExplorerLink::parse("#f=%3D1&hdr=1").unwrap().headers);
        assert!(ExplorerLink::parse("#f=%3D1&hdr=true").unwrap().headers);
        assert!(!ExplorerLink::parse("#f=%3D1&hdr=0").unwrap().headers);
        // The setting travels with the link, not with the trial the link opens.
        assert_eq!(headed.trial(), plain.trial());
    }
}
