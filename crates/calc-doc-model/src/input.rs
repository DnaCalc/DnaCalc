//! Authored cell input: what a person or a file put into a cell, never what a calculation
//! produced. No variant holds a calculated or cached value; a formula's cached result belongs to
//! the provenance-aware value views, not to its input.

use crate::{FormulaBlock, FormulaForm, FormulaSaveMode};
use calc_value::CellKey;
use calc_value::{EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText, WorksheetErrorCode};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};

/// A finite binary64 number. Equality and hashing compare the bits, so `-0.0` and `0.0` are
/// different inputs, and a subnormal keeps its bits.
#[derive(Clone, Copy, Debug)]
pub struct FiniteNumber(f64);

impl FiniteNumber {
    /// `value`, or `None` when it is NaN or an infinity.
    pub const fn new(value: f64) -> Option<Self> {
        if value.is_finite() {
            Some(FiniteNumber(value))
        } else {
            None
        }
    }

    /// The number with these bits, or `None` when they encode NaN or an infinity.
    pub const fn from_bits(bits: u64) -> Option<Self> {
        Self::new(f64::from_bits(bits))
    }

    pub const fn get(self) -> f64 {
        self.0
    }

    pub const fn to_bits(self) -> u64 {
        self.0.to_bits()
    }
}

impl PartialEq for FiniteNumber {
    fn eq(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl Eq for FiniteNumber {}

impl Hash for FiniteNumber {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.to_bits().hash(state);
    }
}

/// Text authored into a cell: at most [`EXCEL_TEXT_MAX_UTF16_CODE_UNITS`] UTF-16 code units,
/// kept exactly, an unpaired surrogate included. Empty text is admitted.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CellText(ExcelText);

impl CellText {
    /// `text`, or `None` when it is longer than [`EXCEL_TEXT_MAX_UTF16_CODE_UNITS`] code units.
    pub fn new(text: ExcelText) -> Option<Self> {
        (text.len_utf16_code_units() <= EXCEL_TEXT_MAX_UTF16_CODE_UNITS).then_some(CellText(text))
    }

    pub fn text(&self) -> &ExcelText {
        &self.0
    }
}

/// Why [`FormulaText::new`] refused a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormulaTextError {
    Empty,
}

impl fmt::Display for FormulaTextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormulaTextError::Empty => f.write_str("the formula text is empty"),
        }
    }
}

impl std::error::Error for FormulaTextError {}

/// The source text of a formula as authored: what follows the `=` that marks a formula entry,
/// as an xlsx `<f>` element holds it, kept inline or as a member of a shared source. It holds no
/// cached value and no parse result.
///
/// Only one rule is checked here: the text is not empty. Whether a text is valid Excel formula
/// syntax, a text that itself begins with `=` included, is for CalcFml's parser to decide. No
/// length limit is applied here either; Excel's formula-length limit belongs to the parser or the
/// loader.
#[derive(Clone, Debug)]
pub struct FormulaText {
    storage: FormulaStorage,
    form: FormulaForm,
    explicit_form: bool,
    /// The sheet names the formula's qualifiers spelled that the workbook did not hold when the
    /// formula was entered (dc-s2nf4). Excel reads such a qualifier as another workbook's sheet,
    /// so the reference stays #REF! when a sheet of that name is added later, and deleting such a
    /// sheet leaves the text as typed; entering the formula again binds it. The text shows no mark.
    unbound_sheets: Option<Arc<[String]>>,
    /// The names before which an ordinary formula shows an `@`, or shows none, whatever they stand for now: a name got
    /// another definition since the formula was entered, and Excel leaves the text as it was (Excel 16.0.20729,
    /// engine cases nametext-narrowed and nametext-plain-widened).
    settled_names: Option<Arc<[(String, bool)]>>,
}

#[derive(Clone, Debug)]
enum FormulaStorage {
    Inline(ExcelText),
    Member {
        block: Arc<FormulaBlock>,
        at: CellKey,
        text: Arc<OnceLock<ExcelText>>,
    },
}

impl FormulaText {
    pub fn new(text: ExcelText) -> Result<Self, FormulaTextError> {
        let mut formula = Self::with_form(text, FormulaForm::Legacy)?;
        formula.explicit_form = false;
        Ok(formula)
    }

    pub fn with_form(text: ExcelText, form: FormulaForm) -> Result<Self, FormulaTextError> {
        if text.utf16_code_units().is_empty() {
            return Err(FormulaTextError::Empty);
        }
        Ok(Self {
            storage: FormulaStorage::Inline(text),
            form,
            explicit_form: true,
            unbound_sheets: None,
            settled_names: None,
        })
    }

    /// This formula with the text `text`, as a rewrite of its references leaves it (a copy, a
    /// fill, a structural edit): the same form, and the same qualifiers unbound.
    pub fn rewritten(&self, text: ExcelText) -> Result<Self, FormulaTextError> {
        let mut formula = Self::with_form(text, self.form)?;
        formula.explicit_form = self.explicit_form;
        formula.unbound_sheets = self.unbound_sheets.clone();
        formula.settled_names = self.settled_names.clone();
        Ok(formula)
    }

    /// The sheet names this formula's qualifiers spelled that the workbook did not hold when it
    /// was entered; empty for most formulas.
    pub fn unbound_sheets(&self) -> &[String] {
        self.unbound_sheets.as_deref().unwrap_or(&[])
    }

    /// This formula with `names` added to its unbound sheet names (see [`Self::unbound_sheets`]).
    pub fn with_unbound_sheets(mut self, names: impl IntoIterator<Item = String>) -> Self {
        let mut all: Vec<String> = self.unbound_sheets().to_vec();
        for name in names {
            if !all.iter().any(|held| held.to_lowercase() == name.to_lowercase()) {
                all.push(name);
            }
        }
        self.unbound_sheets = (!all.is_empty()).then(|| all.into());
        self
    }

    /// Whether the formula goes on showing an `@` before `name` where it takes one value, or none; `None` when the
    /// name's definition decides.
    pub fn settled_name(&self, name: &str) -> Option<bool> {
        let settled = self.settled_names.as_deref()?.iter();
        settled.into_iter().find(|(held, _)| crate::value::defined_names_equal(held, name)).map(|(_, shows)| *shows)
    }

    /// Whether a name's definition changed what the formula would show since it was entered.
    pub fn has_settled_names(&self) -> bool {
        self.settled_names.is_some()
    }

    /// This formula, which goes on showing an `@` before `name`, or none ([`Self::settled_name`]).
    pub fn with_settled_name(mut self, name: &str, shows: bool) -> Self {
        let mut all: Vec<(String, bool)> = self.settled_names.as_deref().unwrap_or(&[]).to_vec();
        all.retain(|(held, _)| !crate::value::defined_names_equal(held, name));
        all.push((name.to_owned(), shows));
        self.settled_names = Some(all.into());
        self
    }

    pub fn member(block: Arc<FormulaBlock>, at: CellKey) -> Option<Self> {
        block.contains(at).then(|| Self {
            form: block.form(),
            explicit_form: true,
            storage: FormulaStorage::Member {
                block,
                at,
                text: Arc::new(OnceLock::new()),
            },
            unbound_sheets: None,
            settled_names: None,
        })
    }
    /// Whether an ingress selected a dialect. `new` retains the legacy API's context-free
    /// spelling; the host can infer its entry form. `with_form` and loaded sources are explicit.
    pub fn is_form_explicit(&self) -> bool {
        self.explicit_form
    }
    pub fn form(&self) -> FormulaForm {
        self.form
    }
    pub fn block(&self) -> Option<&Arc<FormulaBlock>> {
        match &self.storage {
            FormulaStorage::Member { block, .. } => Some(block),
            _ => None,
        }
    }
    pub fn member_at(&self) -> Option<CellKey> {
        match self.storage {
            FormulaStorage::Member { at, .. } => Some(at),
            _ => None,
        }
    }
    pub fn save_mode(&self) -> FormulaSaveMode {
        self.block()
            .map_or(FormulaSaveMode::Individual, |block| block.save_mode())
    }
    /// Whether per-member text has been requested. Engine binding reads the shared source.
    pub fn materialized(&self) -> bool {
        match &self.storage {
            FormulaStorage::Inline(_) => true,
            FormulaStorage::Member { text, .. } => text.get().is_some(),
        }
    }
    pub fn text(&self) -> &ExcelText {
        match &self.storage {
            FormulaStorage::Inline(text) => text,
            FormulaStorage::Member { block, at, text } => {
                text.get_or_init(|| block.source().render(*at))
            }
        }
    }
    /// Render a spelling without retaining a per-member expansion. Storage comparisons
    /// and writers use this; `text` retains an expansion when an editor requests it.
    pub fn rendered(&self) -> ExcelText {
        match &self.storage {
            FormulaStorage::Inline(text) => text.clone(),
            FormulaStorage::Member { block, at, text } => text
                .get()
                .cloned()
                .unwrap_or_else(|| block.source().render(*at)),
        }
    }
    pub fn detached(&self) -> Self {
        Self {
            storage: FormulaStorage::Inline(self.text().clone()),
            form: self.form,
            explicit_form: self.explicit_form,
            unbound_sheets: self.unbound_sheets.clone(),
            settled_names: self.settled_names.clone(),
        }
    }
    /// Page reuse must keep representation changes, even when authored text is equal.
    pub(crate) fn same_storage(&self, other: &Self) -> bool {
        if self.form != other.form
            || self.explicit_form != other.explicit_form
            || self.unbound_sheets() != other.unbound_sheets()
            || self.settled_names != other.settled_names
        {
            return false;
        }
        match (&self.storage, &other.storage) {
            (FormulaStorage::Inline(a), FormulaStorage::Inline(b)) => a == b,
            (
                FormulaStorage::Member {
                    block: a, at: aa, ..
                },
                FormulaStorage::Member {
                    block: b, at: ba, ..
                },
            ) => Arc::ptr_eq(a, b) && aa == ba,
            _ => false,
        }
    }
}

impl PartialEq for FormulaText {
    fn eq(&self, other: &Self) -> bool {
        // An unbound qualifier makes another formula of the same text (dc-s2nf4).
        self.form == other.form
            && self.unbound_sheets() == other.unbound_sheets()
            && self.settled_names == other.settled_names
            && (self.same_storage(other) || self.rendered() == other.rendered())
    }
}
impl Eq for FormulaText {}
impl Hash for FormulaText {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.form.hash(state);
        self.rendered().hash(state);
        self.unbound_sheets().hash(state);
        self.settled_names.hash(state);
    }
}

/// What a cell holds as authored input.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CellInput {
    Number(FiniteNumber),
    Text(CellText),
    Logical(bool),
    Error(WorksheetErrorCode),
    Formula(FormulaText),
}
