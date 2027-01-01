//! Worksheet cells and selected view, geometry and rule metadata, read in document order.
//! Other elements remain in the package for the save path to preserve.

use super::error::{CellError, LoadError};
use super::metadata::{CellMeta, Metadata, ValueMeta};
use super::strings::{decode, string_item};
use super::{
    Events, FORMULA_MAX_UTF16_CODE_UNITS, FormulaRecord, MAIN_NAMESPACE, SharedFormula, address,
    read_xml, shift,
};
use crate::opc::Package;
use crate::xml::{XmlElement, XmlEvent};
use calc_doc_model::value::{
    CellKey, ExcelText, GridArea, MAX_COLUMNS, MAX_ROWS, SheetId, WorksheetErrorCode,
};
use calc_doc_model::{
    ArrayFormula, ArrayKind, CachedValue, CellInput, CellText, FileCached, FiniteNumber,
    FormulaBlock, FormulaBlockId, FormulaForm, FormulaTemplateSource, FormulaText,
    SemanticTemplateKey, SourcePart, TemplatePlacement, UnloadedCell,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// How many formula templates of one sheet are kept while it is read.
const KEPT_TEMPLATES: usize = 4096;

/// What every sheet's cells are read against: the workbook's shared strings, the number of its
/// cell formats, and its cell and value metadata.
pub(super) struct Context<'a> {
    pub(super) shared_strings: &'a [ExcelText],
    pub(super) cell_formats: u32,
    pub(super) date1904: bool,
    pub(super) metadata: &'a Metadata,
}

/// One sheet's cells as read: the inputs for the model and the records kept beside it.
pub(super) struct SheetLoad {
    pub(super) pivots: super::pivot::SheetPivots,
    pub(super) page_setup: calc_doc_model::PageSetup,
    pub(super) tab_color: Option<calc_doc_model::StyleColor>,
    pub(super) conditional_sources: Vec<calc_doc_model::ConditionalRuleSource>,
    pub(super) review: super::SheetReview,
    pub(super) protected: bool,
    /// `sheetPr transitionEvaluation`: the sheet's Lotus evaluation option (dc-4oy5).
    pub(super) lotus_evaluation: bool,
    /// `sheetPr transitionEntry`: formulas are entered as in Lotus 1-2-3.
    pub(super) lotus_entry: bool,
    pub(super) consolidation: Option<super::Consolidation>,
    /// The `codeName` of the part's first `sheetPr` when that comes before `sheetData`, as the
    /// worksheet reader read it; `None` for a sheet whose part it did not read (dc-pun36).
    pub(super) code_name: Option<Option<String>>,
    pub(super) protection: Option<super::FileProtection>,
    pub(super) edit_ranges: Vec<super::EditRange>,
    pub(super) merged_areas: Vec<GridArea>,
    pub(super) ignored_number_text: Vec<GridArea>,
    pub(super) part: Arc<SourcePart>,
    pub(super) inputs: Vec<(CellKey, CellInput)>,
    pub(super) styles: BTreeMap<(u32, u32), u32>,
    pub(super) last_row: u32,
    pub(super) row_styles: BTreeMap<u32, u32>,
    pub(super) column_styles: Vec<(u32, u32, u32)>,
    pub(super) formulas: BTreeMap<(u32, u32), FormulaRecord>,
    /// The formula cells every calculation calculates, as the file says (`ca`).
    pub(super) always: BTreeSet<(u32, u32)>,
    /// The sheet's array formulas.
    pub(super) arrays: Vec<ArrayFormula>,
    /// The sheet's what-if data tables (L3, dc-m3u).
    pub(super) data_tables: Vec<calc_doc_model::DataTable>,
    /// The cells the model holds no input for, with why.
    pub(super) unloaded: Vec<(CellKey, UnloadedCell)>,
    /// What the file cached for cells the model holds no input for: the cells an array formula
    /// fills beside its anchor, and unloaded cells.
    pub(super) value_caches: BTreeMap<(u32, u32), FileCached>,
    /// The rows `<row hidden="1">` marks hidden, in order.
    pub(super) hidden_rows: Vec<u32>,
    /// The sheet's `<autoFilter ref>` range, (top, left, bottom, right).
    pub(super) auto_filter: Option<(u32, u32, u32, u32)>,
    pub(super) filter: Option<calc_doc_model::AutoFilter>,
    pub(super) filter_manual: Option<std::collections::BTreeSet<u32>>,
    /// The rows' and columns' sizes and hidden flags (dc-09v).
    pub(super) geometry: super::geometry::SheetGeometry,
    /// The first window's top left and active cells (dc-uar).
    pub(super) view: super::geometry::SheetView,
    /// The sheet's conditional formats (dc-6yw).
    pub(super) conditional_formats: Vec<super::conditional::ConditionalFormat>,
    /// The sheet's data validations (dc-6yw).
    pub(super) validations: Vec<super::validation::Validation>,
    pub(super) scenarios: Option<calc_doc_model::WorksheetScenarios>,
    /// The cells of `cellWatches`.
    pub(super) watches: Vec<CellKey>,
    /// The sheet's sparkline groups (dc-zjsg.7).
    pub(super) sparklines: Vec<calc_doc_model::SparklineGroup>,
    pub(super) repairs: Vec<super::LoadRepair>,
    /// A text cell (`t="s"` or `t="inlineStr"`) carries an inline string, an extension list or a
    /// phonetic flag: the save reads the sheet again for its text sources (dc-pun36).
    pub(super) text_cell_markup: bool,
    /// A text cell carries a value, which may name a decorated shared string.
    pub(super) text_cell_values: bool,
}

/// An area some of whose cells are still to be read, whose cells are not inputs: what an array
/// formula fills beside its anchor, or a data table's results.
struct Filled {
    /// (top, left, bottom, right)
    area: (u32, u32, u32, u32),
    data_table: bool,
    dynamic_array: bool,
    rejection: Option<calc_fml::Rejection>,
}

/// The spelling of each worksheet error in a cell's `<v>`, matched exactly.
pub(crate) const ERRORS: [(&str, WorksheetErrorCode); 14] = [
    ("#NULL!", WorksheetErrorCode::Null),
    ("#DIV/0!", WorksheetErrorCode::Div0),
    ("#VALUE!", WorksheetErrorCode::Value),
    ("#REF!", WorksheetErrorCode::Ref),
    ("#NAME?", WorksheetErrorCode::Name),
    ("#NUM!", WorksheetErrorCode::Num),
    ("#N/A", WorksheetErrorCode::NA),
    ("#GETTING_DATA", WorksheetErrorCode::GettingData),
    ("#SPILL!", WorksheetErrorCode::Spill),
    ("#CALC!", WorksheetErrorCode::Calc),
    ("#FIELD!", WorksheetErrorCode::Field),
    ("#BLOCKED!", WorksheetErrorCode::Blocked),
    ("#CONNECT!", WorksheetErrorCode::Connect),
    ("#BUSY!", WorksheetErrorCode::Busy),
];

/// `text` without the XML whitespace around it, as an XML Schema number or boolean reads it.
pub(crate) fn collapsed(text: &str) -> &str {
    text.trim_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
}

/// A shared formula group's master, once read.
struct Group {
    master: (u32, u32),
    /// The master's formula text with its `_xHHHH_` escapes decoded, which its members' texts are
    /// moved from; `None` when it holds an unpaired surrogate, which no member's text is moved
    /// from.
    text: Option<String>,
    rejection: Option<calc_fml::Rejection>,
    /// (top, left, bottom, right)
    area: (u32, u32, u32, u32),
}

/// Validated once by the existing shared-reference occurrence mover.
#[derive(Debug)]
pub(crate) struct SharedSource {
    anchor: CellKey,
    source: ExcelText,
    moves: Option<shift::Moves>,
}
impl SharedSource {
    pub(crate) fn from_source(anchor: CellKey, source: ExcelText) -> Option<Self> {
        let spelling = String::from_utf16(source.utf16_code_units()).ok()?;
        let moves = shift::Moves::new(&spelling).ok()?;
        Some(Self {
            anchor,
            source,
            moves: Some(moves),
        })
    }
    pub(crate) fn try_render(&self, at: CellKey) -> Option<ExcelText> {
        if at.sheet() != self.anchor.sheet() {
            return None;
        }
        if at == self.anchor {
            return Some(self.source.clone());
        }
        let text = self
            .moves
            .as_ref()?
            .apply(
                i64::from(at.row()) - i64::from(self.anchor.row()),
                i64::from(at.column()) - i64::from(self.anchor.column()),
            )
            .ok()?;
        Some(ExcelText::from_utf16_code_units(
            text.encode_utf16().collect(),
        ))
    }
}
impl FormulaTemplateSource for SharedSource {
    fn anchor(&self) -> CellKey {
        self.anchor
    }
    fn source(&self) -> &ExcelText {
        &self.source
    }
    fn render(&self, at: CellKey) -> ExcelText {
        self.try_render(at)
            .expect("every admitted member was validated against the grid")
    }
}

/// A member of a shared formula group, waiting for every master of the sheet to be read.
struct Member {
    row: u32,
    column: u32,
    index: u32,
    cache: Option<CachedValue>,
}

/// A cell's `<f>` element.
struct Formula {
    kind: Option<String>,
    index: Option<String>,
    area: Option<String>,
    /// A data table's `dt2D`, `dtr`, `r1`, `r2`, `del1` and `del2`.
    data_table: [Option<String>; 6],
    text: String,
    calculate_always: bool,
}

struct Sheet<'a> {
    context: &'a Context<'a>,
    /// An Excel 4.0 macro sheet: its formula cells are unloaded (dc-xuw).
    macro_sheet: bool,
    id: SheetId,
    part: Arc<SourcePart>,
    load: SheetLoad,
    groups: BTreeMap<u32, Group>,
    members: Vec<Member>,
    /// The areas whose cells, beside the anchor, are filled rather than authored.
    filled: Vec<Filled>,
    /// The formula records and cell styles in cell order, as read; [`SheetLoad::formulas`] and
    /// [`SheetLoad::styles`] are built from them in one pass at the end (dc-dxm), rather than by
    /// inserting each cell into a map.
    formulas: Vec<((u32, u32), FormulaRecord)>,
    styles: Vec<((u32, u32), u32)>,
    /// The code units of the formula text checked last and its measured entry refusal (dc-car9m.1).
    checked: Option<(Vec<u16>, Option<calc_fml::Rejection>)>,
    /// The refusal of each formula template checked so far ([`calc_fml::reference::template_key`]).
    checked_templates: HashMap<String, Option<calc_fml::Rejection>>,
}

impl Sheet<'_> {
    /// Whether the cell at `row` and `column` lies in a filled area other than at its anchor,
    /// along with the formula declaration that owns the area.
    fn filled_at(&mut self, row: u32, column: u32) -> Option<&Filled> {
        self.filled.retain(|filled| filled.area.2 >= row);
        self.filled
            .iter()
            .find(|filled| {
                let (top, left, bottom, right) = filled.area;
                (top..=bottom).contains(&row)
                    && (left..=right).contains(&column)
                    && (row, column) != (top, left)
            })
    }

    /// A cell's cached value as its `<v>` and `vm` give it: a `vm` naming a rich error gives
    /// that error (the `<v>` holds only Excel's `#VALUE!` fallback); one naming any other rich
    /// value, or one that does not resolve, gives the inner `Err` with why, since the `<v>` is
    /// not the cell's value.
    fn cached(
        &self,
        kind: Option<&str>,
        text: &str,
        vm: Option<u32>,
    ) -> Result<Result<CachedValue, UnloadedCell>, CellError> {
        let Some(vm) = vm else {
            return self.value(kind, text).map(Ok);
        };
        Ok(match self.context.metadata.value(vm) {
            ValueMeta::Mdx => return self.value(kind, text).map(Ok),
            ValueMeta::Error(code) => Ok(CachedValue::Error(code)),
            ValueMeta::Image(image) => Ok(CachedValue::Image(image)),
            ValueMeta::UnknownErrorType { error_type } => Err(UnloadedCell::RichValue {
                structure: format!("_error with errorType {error_type}"),
            }),
            ValueMeta::OtherRichValue { structure } => Err(UnloadedCell::RichValue { structure }),
            ValueMeta::Unresolved { reason } => {
                Err(UnloadedCell::UnresolvedValueMetadata { reason })
            }
        })
    }
    /// A rich value the model does not represent: the cell is unloaded, and its fallback `<v>`
    /// is kept as what the file cached for it.
    fn unloaded_rich(
        &mut self,
        row: u32,
        column: u32,
        kind: Option<&str>,
        text: &str,
        why: UnloadedCell,
    ) {
        if let Ok(fallback) = self.value(kind, text) {
            let cache = FileCached::new(fallback, Arc::clone(&self.part));
            self.load.value_caches.insert((row, column), cache);
        }
        let key = self.key(row, column);
        self.load.unloaded.push((key, why));
    }

    fn key(&self, row: u32, column: u32) -> CellKey {
        CellKey::new(self.id, row, column).expect("a cell the loader checked lies inside the grid")
    }

    fn cell_error(&self, row: u32, column: u32, error: CellError) -> LoadError {
        LoadError::Cell {
            part: self.part.name().to_owned(),
            row,
            column,
            error,
        }
    }

    fn text(&self, units: Vec<u16>) -> Result<CellText, CellError> {
        let count = units.len();
        CellText::new(ExcelText::from_utf16_code_units(units))
            .ok_or(CellError::TextTooLong { units: count })
    }

    /// The value of `<v>` read as type `kind` (`n` when absent).
    fn value(&self, kind: Option<&str>, text: &str) -> Result<CachedValue, CellError> {
        match kind {
            None | Some("n") => {
                let number = collapsed(text);
                number
                    .parse::<f64>()
                    .ok()
                    .and_then(FiniteNumber::new)
                    .map(CachedValue::Number)
                    .ok_or_else(|| CellError::InvalidNumber {
                        text: text.to_owned(),
                    })
            }
            Some("s") => {
                let count = self.context.shared_strings.len();
                let index = collapsed(text)
                    .parse::<usize>()
                    .ok()
                    .filter(|&index| index < count)
                    .ok_or_else(|| CellError::SharedStringIndex {
                        text: text.to_owned(),
                        count,
                    })?;
                let units = self.context.shared_strings[index]
                    .utf16_code_units()
                    .to_vec();
                self.text(units).map(CachedValue::Text)
            }
            Some("str") => self.text(decode(text)).map(CachedValue::Text),
            Some("d") => super::iso_date::serial(text, self.context.date1904)
                .and_then(FiniteNumber::new)
                .map(CachedValue::Number)
                .ok_or(CellError::Malformed {
                    detail: "a date that is not an ISO 8601 date of the workbook's date system",
                }),
            Some("b") => match collapsed(text) {
                "0" | "false" => Ok(CachedValue::Logical(false)),
                "1" | "true" => Ok(CachedValue::Logical(true)),
                _ => Err(CellError::InvalidBoolean {
                    text: text.to_owned(),
                }),
            },
            Some("e") => ERRORS
                .iter()
                .find(|(spelling, _)| *spelling == collapsed(text))
                .map(|(_, code)| CachedValue::Error(*code))
                .ok_or_else(|| CellError::UnknownError {
                    text: text.to_owned(),
                }),
            Some(other) => Err(CellError::UnsupportedType {
                kind: other.to_owned(),
            }),
        }
    }

    /// The input of a formula whose `<f>` element holds `text`, checked against the length limit.
    /// ECMA-376 derives ST_Formula from ST_Xstring, so its `_xHHHH_` escapes are decoded first.
    fn formula_input(text: &str) -> Result<CellInput, CellError> {
        Self::formula_units(decode(text))
    }

    /// The input of a formula whose text is `units`, checked against the length limit.
    fn formula_units(units: Vec<u16>) -> Result<CellInput, CellError> {
        if units.len() > FORMULA_MAX_UTF16_CODE_UNITS {
            return Err(CellError::FormulaTooLong { units: units.len() });
        }
        // Asked before the text is made, because hardly a formula has one.
        let sign = |unit: u16| unit == u16::from(b'-') || unit == u16::from(b'+');
        let zero = |unit: u16| unit == u16::from(b'0') || unit == u16::from(b'.');
        let units = match units.windows(2).any(|pair| sign(pair[0]) && zero(pair[1])).then(|| String::from_utf16(&units)) {
            Some(Ok(text)) => calc_fml::eval::without_signed_zeros(&text)
                .map_or(units, |text| text.encode_utf16().collect()),
            _ => units,
        };
        let text = ExcelText::from_utf16_code_units(units);
        FormulaText::with_form(text, FormulaForm::Legacy)
            .map(CellInput::Formula)
            .map_err(|_| CellError::EmptyFormula)
    }

    /// A measured entry refusal for the spelling stored in the workbook. Parser diagnostics
    /// remain with the compiler.
    ///
    /// The refusal depends on the text alone, so a cell whose text is the one checked last takes
    /// that answer without a second parse (dc-car9m.1), and a cell whose text says the same at its place
    /// as an earlier one's, as in a column filled down, takes that one's. Parsing every such cell made a
    /// million-formula open spend half its time in glibc's allocator, which slows as the parse
    /// temporaries fragment a heap that grows with the sheet (sumifs ladder,
    /// `cargo xtask bench --growth`: open 14-fold per tenfold rung, 10-fold under jemalloc).
    fn rejection(&mut self, text: &FormulaText, row: u32, column: u32) -> Option<calc_fml::Rejection> {
        let units = text.text().utf16_code_units();
        if let Some((last, rule)) = &self.checked
            && last.as_slice() == units
        {
            return *rule;
        }
        let anchor = calc_fml::reference::FormulaAnchor::new(self.key(row, column));
        let template = calc_fml::reference::template_key(&text.text().to_string_lossy(), anchor);
        let known = template.as_ref().and_then(|template| self.checked_templates.get(template)).copied();
        let rule = known.unwrap_or_else(|| Self::checked_rejection(text));
        debug_assert_eq!(rule, Self::checked_rejection(text), "formulas of one template are taken alike");
        if known.is_none()
            && let Some(template) = template
            && self.checked_templates.len() < KEPT_TEMPLATES
        {
            self.checked_templates.insert(template, rule);
        }
        self.checked = Some((units.to_vec(), rule));
        rule
    }

    fn checked_rejection(text: &FormulaText) -> Option<calc_fml::Rejection> {
        let tree = calc_fml::parse_formula(&text.text().to_string_lossy());
        let rule = calc_fml::check_entry(&tree, true).err()?.rule;
        rule.is_measured().then_some(rule)
    }

    /// Excel removes a rejected formula, keeping a cached scalar as a constant.
    fn repair_rejected(
        &mut self,
        row: u32,
        column: u32,
        cache: Option<CachedValue>,
        rejection: calc_fml::Rejection,
    ) {
        let key = self.key(row, column);
        let constant = match &cache {
            Some(CachedValue::Number(value)) => Some(CellInput::Number(*value)),
            Some(CachedValue::Text(value)) => Some(CellInput::Text(value.clone())),
            Some(CachedValue::Logical(value)) => Some(CellInput::Logical(*value)),
            Some(CachedValue::Error(value)) => Some(CellInput::Error(*value)),
            Some(CachedValue::Image(_)) | None => None,
        };
        let rule = rejection.to_string();
        if constant.is_some() || cache.is_none() {
            self.load.repairs.push(super::LoadRepair::RejectedFormulaValue {
                at: key,
                rule: rule.clone(),
            });
        }
        if let Some(input) = constant {
            self.load.inputs.push((key, input));
            return;
        }
        if let Some(cached) = cache {
            let cached = FileCached::new(cached, Arc::clone(&self.part));
            self.load.value_caches.insert((row, column), cached);
            self.load.unloaded.push((
                key,
                calc_doc_model::UnloadedCell::RejectedFormula { rule, cached: true },
            ));
        }
    }

    fn record(
        &mut self,
        row: u32,
        column: u32,
        shared: Option<SharedFormula>,
        cache: Option<CachedValue>,
    ) {
        let cache = cache.map(|value| FileCached::new(value, Arc::clone(&self.part)));
        self.formulas
            .push(((row, column), FormulaRecord { shared, cache }));
    }

    fn shared(&self, index: u32, group: &Group) -> SharedFormula {
        let (top, left, bottom, right) = group.area;
        SharedFormula {
            index,
            master: self.key(group.master.0, group.master.1),
            area: GridArea::new(self.key(top, left), self.key(bottom, right))
                .expect("two corners on one sheet"),
        }
    }

    /// Reads one `<c>` whose start tag is `element`, after the cell at `previous` of row `row`.
    /// Returns the cell's column.
    fn cell(
        &mut self,
        events: &mut Events<'_>,
        element: &XmlElement,
        row: u32,
        previous: u32,
    ) -> Result<u32, LoadError> {
        let (cell_row, column) = match element.attribute("r") {
            Some(text) => address::cell(text).ok_or_else(|| LoadError::InvalidCellAddress {
                part: events.part().to_owned(),
                text: text.to_owned(),
            })?,
            None if previous < MAX_COLUMNS => (row, previous + 1),
            None => {
                return Err(LoadError::InvalidCellAddress {
                    part: events.part().to_owned(),
                    text: String::new(),
                });
            }
        };
        let part = events.part();
        let fail = |error| LoadError::Cell {
            part: part.to_owned(),
            row: cell_row,
            column,
            error,
        };
        if cell_row != row || column <= previous {
            return Err(fail(CellError::OutOfOrder));
        }
        let index = |name: &str| match element.attribute(name) {
            None => Ok(None),
            Some(text) => collapsed(text).parse::<u32>().map(Some).map_err(|_| {
                fail(CellError::Malformed {
                    detail: "a cell whose cm or vm is not a count",
                })
            }),
        };
        let (cm, vm) = (index("cm")?, index("vm")?);
        let style = match element.attribute("s") {
            None => 0,
            Some(text) => collapsed(text)
                .parse::<u32>()
                .ok()
                .filter(|&style| style == 0 || style < self.context.cell_formats)
                .ok_or_else(|| {
                    fail(CellError::StyleIndex {
                        text: text.to_owned(),
                        cell_formats: self.context.cell_formats,
                    })
                })?,
        };
        let kind = element.attribute("t").map(str::to_owned);
        if let Some(kind) = kind
            .as_deref()
            .filter(|kind| !matches!(*kind, "n" | "s" | "str" | "b" | "e" | "d" | "inlineStr"))
        {
            return Err(fail(CellError::UnsupportedType {
                kind: kind.to_owned(),
            }));
        }
        let (mut formula, mut value, mut inline) = (None, None, None);
        let mut extension = false;
        loop {
            let child = match events.next()? {
                Some(XmlEvent::Start(child)) => child,
                Some(XmlEvent::Text(text)) if text.trim().is_empty() => continue,
                Some(XmlEvent::Text(_)) => {
                    return Err(fail(CellError::Malformed {
                        detail: "a cell holds text outside its elements",
                    }));
                }
                Some(XmlEvent::End(_)) => break,
                None => return Err(events.invalid("the part ends inside a cell")),
            };
            let twice = |detail| fail(CellError::Malformed { detail });
            if child.name.is(MAIN_NAMESPACE, "f") {
                let text = events.text()?;
                let attribute = |local: &str| child.attribute(local).map(str::to_owned);
                let previous = formula.replace(Formula {
                    kind: attribute("t"),
                    index: attribute("si"),
                    area: attribute("ref"),
                    data_table: [
                        attribute("dt2D"),
                        attribute("dtr"),
                        attribute("r1"),
                        attribute("r2"),
                        attribute("del1"),
                        attribute("del2"),
                    ],
                    text,
                    calculate_always: matches!(child.attribute("ca"), Some("1" | "true")),
                });
                if previous.is_some() {
                    return Err(twice("a cell with two formulas"));
                }
            } else if child.name.is(MAIN_NAMESPACE, "v") {
                if value.replace(events.text()?).is_some() {
                    return Err(twice("a cell with two values"));
                }
            } else if child.name.is(MAIN_NAMESPACE, "is") {
                if inline.replace(string_item(events)?).is_some() {
                    return Err(twice("a cell with two inline strings"));
                }
            } else if child.name.is(MAIN_NAMESPACE, "extLst") {
                extension = true;
                events.skip()?;
            } else {
                return Err(twice("an element a cell does not hold"));
            }
        }
        if element.attribute("s").is_some() {
            self.styles.push(((row, column), style));
        }
        let kind = kind.as_deref();
        // What the save's text sources keep of a text cell (`save::sheet::text_sources`): its
        // phonetic flag, a run or phonetic element anywhere in it, or a value naming a decorated
        // shared string. A sheet with no such candidate is not read again for them (dc-pun36).
        if matches!(kind, Some("s" | "inlineStr")) {
            if inline.is_some() || extension || element.attribute("ph").is_some() {
                self.load.text_cell_markup = true;
            }
            if value.is_some() {
                self.load.text_cell_values = true;
            }
        }
        if self.macro_sheet && formula.is_some() {
            // A macro sheet's formula is not read: the cell is unloaded, with what the file
            // cached for it.
            if let Some(text) = &value
                && !(matches!(kind, None | Some("n")) && collapsed(text).is_empty())
                && let Ok(cached) = self.cached(kind, text, vm).map_err(fail)?
            {
                let cache = FileCached::new(cached, Arc::clone(&self.part));
                self.load.value_caches.insert((row, column), cache);
            }
            let key = self.key(row, column);
            self.load.unloaded.push((key, UnloadedCell::MacroSheet));
            return Ok(column);
        }
        if let Some(filled) = self.filled_at(row, column) {
            let (data_table, dynamic_array, rejection) =
                (filled.data_table, filled.dynamic_array, filled.rejection);
            // Excel's P04/P06 saved spills carry `<f ca="1"/>` on members.
            // Only a proven dynamic footprint can own this empty cache marker;
            // a real expression or another formula declaration still overlaps.
            // Excel writes the same marker on the members of a legacy multi-cell array formula, and
            // opens the file without a prompt (measured, tests/fixtures/reader_tolerance).
            let plain = |f: &Formula| {
                matches!(f.kind.as_deref(), None | Some("normal"))
                    && f.index.is_none()
                    && f.area.is_none()
                    && f.data_table.iter().all(Option::is_none)
            };
            let cache_marker = !data_table
                && formula
                    .as_ref()
                    .is_some_and(|f| f.calculate_always && f.text.is_empty() && plain(f));
            // A plain formula with text inside a legacy array's area is a defect Excel repairs by
            // dropping the formula; the cell then shows the array's result.
            let dropped = !data_table
                && !dynamic_array
                && formula
                    .as_ref()
                    .is_some_and(|f| !f.text.is_empty() && plain(f));
            if dropped && rejection.is_none() {
                self.load.repairs.push(super::LoadRepair::FormulaInsideArray {
                    sheet: self.id,
                    row,
                    column,
                });
            } else if formula.is_some() && !cache_marker && !dropped {
                return Err(fail(CellError::Malformed {
                    detail: "a formula inside the area an array formula or data table fills",
                }));
            }
            let cache = match (value, inline) {
                (_, Some(units)) => Some(Ok(CachedValue::Text(self.text(units).map_err(fail)?))),
                (Some(text), None)
                    if matches!(kind, None | Some("n")) && collapsed(&text).is_empty() =>
                {
                    None
                }
                (Some(text), None) => Some(self.cached(kind, &text, vm).map_err(fail)?),
                (None, None) => None,
            };
            let key = self.key(row, column);
            match (cache, rejection) {
                (Some(Ok(value)), Some(rule)) => {
                    self.repair_rejected(row, column, Some(value), rule);
                }
                (Some(Ok(value)), None) => {
                    let cache = FileCached::new(value, Arc::clone(&self.part));
                    self.load.value_caches.insert((row, column), cache);
                    if data_table {
                        self.load.unloaded.push((key, UnloadedCell::DataTable));
                    }
                }
                (Some(Err(why)), _) => self.load.unloaded.push((key, why)),
                (None, Some(rule)) if formula.is_some() => {
                    self.repair_rejected(row, column, None, rule);
                }
                (None, _) if data_table => self.load.unloaded.push((key, UnloadedCell::DataTable)),
                (None, _) => {}
            }
            return Ok(column);
        }
        if let Some(formula) = formula {
            if matches!(kind, Some("inlineStr")) || inline.is_some() {
                return Err(fail(CellError::Malformed {
                    detail: "a formula cell with an inline string",
                }));
            }
            let cache = match &value {
                // An empty `<v>` of a number-typed formula cell (`<v/>`, as some writers emit
                // for a formula they did not calculate) stores no result. An empty one of type
                // `str` is the empty text, and of any other type it is refused as before.
                Some(text) if matches!(kind, None | Some("n")) && collapsed(text).is_empty() => {
                    None
                }
                // A rich value other than an error is not a result the model holds, so the
                // formula then has no cache.
                Some(text) => self.cached(kind, text, vm).map_err(fail)?.ok(),
                None => None,
            };
            self.formula(row, column, formula, cache, cm)
                .map_err(fail)?;
            return Ok(column);
        }
        let input = match (kind, value, inline) {
            // Excel opens a bare inline string as a blank cell, retaining its earlier style.
            (Some("inlineStr"), None, None) => None,
            (Some("inlineStr"), None, Some(units)) => {
                Some(CellInput::Text(self.text(units).map_err(fail)?))
            }
            (Some("inlineStr"), _, _) => {
                return Err(fail(CellError::Malformed {
                    detail: "an inline string cell without exactly its is element",
                }));
            }
            (_, _, Some(_)) => {
                return Err(fail(CellError::Malformed {
                    detail: "an is element in a cell that is not an inline string",
                }));
            }
            // The type says how to read the value: without one the cell is blank (ClosedXML writes
            // `<c t="s"/>` for a cell it cleared).
            (_, None, None) => None,
            // So is one whose value is empty (`<v/>`), except that of `str`: the empty text.
            (kind, Some(text), None) if kind != Some("str") && collapsed(&text).is_empty() => None,
            // `t="str"` without a formula is a text constant, as many programs write one.
            (kind, Some(text), None) => match self.cached(kind, &text, vm).map_err(fail)? {
                Ok(CachedValue::Number(number)) => Some(CellInput::Number(opened(number))),
                Ok(CachedValue::Text(text)) => Some(CellInput::Text(text)),
                Ok(CachedValue::Logical(logical)) => Some(CellInput::Logical(logical)),
                Ok(CachedValue::Error(code)) => Some(CellInput::Error(code)),
                // A picture with no formula is no input the model holds.
                Ok(CachedValue::Image(_)) => {
                    self.unloaded_rich(
                        row,
                        column,
                        kind,
                        &text,
                        UnloadedCell::RichValue {
                            structure: "_webimage".to_owned(),
                        },
                    );
                    None
                }
                Err(why) => {
                    self.unloaded_rich(row, column, kind, &text, why);
                    None
                }
            },
        };
        if let Some(input) = input {
            let key = self.key(row, column);
            self.load.inputs.push((key, input));
        }
        Ok(column)
    }

    /// Records a formula cell: its input now, or, for a shared formula's member, once the
    /// sheet's masters are known.
    /// A data table's definition from its `<f t="dataTable">` attributes over `area`; `None`
    /// when they do not name its input cells (the table's cells are then not calculated).
    fn data_table(
        &self,
        formula: &Formula,
        area: (u32, u32, u32, u32),
    ) -> Option<calc_doc_model::DataTable> {
        let flag = |value: &Option<String>| matches!(value.as_deref(), Some("1" | "true"));
        let [two, row, r1, r2, del1, del2] = &formula.data_table;
        let deleted = [flag(del1), flag(del2)];
        let cell = |text: &Option<String>| {
            // A deleted input cell needs no address.
            let (row, column) = match text.as_deref() {
                Some(text) => address::cell(text.trim())?,
                None => deleted.contains(&true).then_some((1, 1))?,
            };
            Some(self.key(row, column))
        };
        let inputs = if flag(two) {
            calc_doc_model::DataTableInputs::Both {
                row: cell(r1)?,
                column: cell(r2)?,
            }
        } else if flag(row) {
            calc_doc_model::DataTableInputs::Row(cell(r1)?)
        } else {
            calc_doc_model::DataTableInputs::Column(cell(r1)?)
        };
        let (top, left, bottom, right) = area;
        let area = GridArea::new(self.key(top, left), self.key(bottom, right)).ok()?;
        Some(calc_doc_model::DataTable::new(area, inputs)?.with_deleted(deleted))
    }

    fn formula(
        &mut self,
        row: u32,
        column: u32,
        formula: Formula,
        cache: Option<CachedValue>,
        cm: Option<u32>,
    ) -> Result<(), CellError> {
        if formula.calculate_always {
            self.load.always.insert((row, column));
        }
        match formula.kind.as_deref() {
            Some(kind @ ("array" | "dataTable")) => {
                let detail = |detail| CellError::ArrayFormula { detail };
                let area = formula
                    .area
                    .as_deref()
                    .ok_or(detail("an array or data table formula without a ref"))?;
                let area = address::area(area).ok_or(detail("a ref that is not an area"))?;
                if (area.0, area.1) != (row, column) {
                    return Err(detail("a ref that does not start at the formula's cell"));
                }
                let (top, left, bottom, right) = area;
                let key = self.key(row, column);
                if kind == "dataTable" {
                    // L3 (dc-m3u): the table's definition, which the engine calculates; its
                    // cells stay unloaded inputs, whose bytes a save keeps.
                    if let Some(table) = self.data_table(&formula, area) {
                        self.load.data_tables.push(table);
                    }
                    self.load.unloaded.push((key, UnloadedCell::DataTable));
                    if let Some(cache) = cache {
                        let cache = FileCached::new(cache, Arc::clone(&self.part));
                        self.load.value_caches.insert((row, column), cache);
                    }
                    self.filled.push(Filled {
                        area,
                        data_table: true,
                        dynamic_array: false,
                        rejection: None,
                    });
                    return Ok(());
                }
                let kind = match cm.map(|cm| self.context.metadata.cell(cm)) {
                    None | Some(CellMeta::DynamicArray { dynamic: false, .. }) => ArrayKind::Legacy,
                    Some(CellMeta::DynamicArray {
                        dynamic: true,
                        collapsed,
                    }) => ArrayKind::Dynamic { collapsed },
                    Some(CellMeta::Other { .. } | CellMeta::Unresolved { .. }) => {
                        return Err(CellError::UnsupportedMetadata);
                    }
                };
                let CellInput::Formula(text) = Self::formula_input(&formula.text)? else {
                    unreachable!()
                };
                let singleton = (top, left) == (bottom, right);
                if (singleton || matches!(kind, ArrayKind::Legacy))
                    && let Some(rule) = self.rejection(&text, row, column)
                {
                    self.repair_rejected(row, column, cache, rule);
                    if !singleton {
                        self.filled.push(Filled {
                            area,
                            data_table: false,
                            dynamic_array: false,
                            rejection: Some(rule),
                        });
                    }
                    return Ok(());
                }
                let input = CellInput::Formula(
                    FormulaText::with_form(text.text().clone(), FormulaForm::Dynamic)
                        .expect("a validated nonempty array source"),
                );
                self.load.inputs.push((key, input));
                self.load.arrays.push(ArrayFormula::new(
                    GridArea::new(key, self.key(bottom, right)).expect("two corners on one sheet"),
                    kind,
                ));
                if (top, left) != (bottom, right) {
                    self.filled.push(Filled {
                        area,
                        data_table: false,
                        dynamic_array: matches!(kind, ArrayKind::Dynamic { .. }),
                        rejection: None,
                    });
                }
                self.record(row, column, None, cache);
                Ok(())
            }
            None | Some("normal") => {
                let input = Self::formula_input(&formula.text)?;
                if let CellInput::Formula(text) = &input
                    && let Some(rule) = self.rejection(text, row, column)
                {
                    self.repair_rejected(row, column, cache, rule);
                    return Ok(());
                }
                let key = self.key(row, column);
                self.load.inputs.push((key, input));
                self.record(row, column, None, cache);
                Ok(())
            }
            Some("shared") => {
                let detail = |detail| CellError::SharedFormula { detail };
                let index: u32 = formula
                    .index
                    .as_deref()
                    .and_then(|text| collapsed(text).parse().ok())
                    .ok_or(detail("a shared formula without an si that is a number"))?;
                if formula.area.is_none() {
                    // A dependent may carry text; its si/master define the formula.
                    self.members.push(Member {
                        row,
                        column,
                        index,
                        cache,
                    });
                    return Ok(());
                }
                let area = formula
                    .area
                    .as_deref()
                    .ok_or(detail("a shared formula's master without a ref"))?;
                let area = address::area(area).ok_or(detail("a ref that is not an area"))?;
                let (top, left, bottom, right) = area;
                if !(top..=bottom).contains(&row) || !(left..=right).contains(&column) {
                    return Err(detail("a master outside its ref"));
                }
                if self.groups.contains_key(&index) {
                    return Err(detail("two masters for one si"));
                }
                let units = decode(&formula.text);
                let text = String::from_utf16(&units).ok();
                let input = Self::formula_units(units)?;
                let rejection = match &input {
                    CellInput::Formula(text) => self.rejection(text, row, column),
                    _ => unreachable!(),
                };
                let group = Group {
                    master: (row, column),
                    text,
                    rejection,
                    area,
                };
                if let Some(rule) = rejection {
                    self.groups.insert(index, group);
                    self.repair_rejected(row, column, cache, rule);
                    return Ok(());
                }
                let key = self.key(row, column);
                self.load.inputs.push((key, input));
                let shared = self.shared(index, &group);
                self.groups.insert(index, group);
                self.record(row, column, Some(shared), cache);
                Ok(())
            }
            Some(kind) => Err(CellError::UnsupportedFormula {
                kind: kind.to_owned(),
            }),
        }
    }

    /// Validates member spellings, then retains one source and explicit actual membership.
    fn finish_members(&mut self) -> Result<(), LoadError> {
        let mut moves: BTreeMap<u32, Result<shift::Moves, &'static str>> = BTreeMap::new();
        let members = std::mem::take(&mut self.members);
        let mut positions: BTreeMap<u32, Vec<CellKey>> = BTreeMap::new();
        for member in &members {
            let (row, column) = (member.row, member.column);
            let error = |error| self.cell_error(row, column, error);
            let detail = |detail| error(CellError::SharedFormula { detail });
            let group = self
                .groups
                .get(&member.index)
                .ok_or_else(|| detail("a member whose si has no master"))?;
            let (top, left, bottom, right) = group.area;
            if !(top..=bottom).contains(&row) || !(left..=right).contains(&column) {
                return Err(detail("a member outside its group's ref"));
            }
            if group.rejection.is_some() {
                continue;
            }
            let group_moves = moves
                .entry(member.index)
                .or_insert_with(|| match &group.text {
                    Some(text) => shift::Moves::new(text).map_err(|refused| refused.0),
                    None => Err("a member of a group whose text holds an unpaired surrogate"),
                })
                .as_ref()
                .map_err(|refused| detail(refused))?;
            let text = group_moves
                .apply(
                    i64::from(row) - i64::from(group.master.0),
                    i64::from(column) - i64::from(group.master.1),
                )
                .map_err(|shift::PastGrid| error(CellError::SharedFormulaPastGrid))?;
            // Preserve all existing load refusals, including post-shift formula length. The
            // temporary validation spelling is discarded; members retain no expanded source.
            Self::formula_units(text.encode_utf16().collect()).map_err(error)?;
            positions
                .entry(member.index)
                .or_default()
                .push(self.key(row, column));
        }
        let masters: BTreeMap<CellKey, u32> = self
            .groups
            .iter()
            .filter(|(_, group)| group.rejection.is_none())
            .map(|(&index, group)| (self.key(group.master.0, group.master.1), index))
            .collect();
        let sources: BTreeMap<u32, ExcelText> = self
            .load
            .inputs
            .iter()
            .filter_map(|(at, input)| match (masters.get(at), input) {
                (Some(&index), CellInput::Formula(text)) => Some((index, text.text().clone())),
                _ => None,
            })
            .collect();
        let mut blocks = BTreeMap::new();
        for (&index, group) in &self.groups {
            if group.rejection.is_some() {
                continue;
            }
            let master = self.key(group.master.0, group.master.1);
            let source = sources[&index].clone();
            let key = group
                .text
                .as_ref()
                .and_then(|text| {
                    calc_fml::reference::template_key(
                        text,
                        calc_fml::reference::FormulaAnchor::new(master),
                    )
                })
                .map(|normalized_ir| SemanticTemplateKey {
                    normalized_ir: normalized_ir.into(),
                    placement: TemplatePlacement::Cell,
                    evaluation: FormulaForm::Legacy,
                });
            let source = Arc::new(SharedSource {
                anchor: master,
                source,
                moves: moves.remove(&index).and_then(Result::ok),
            });
            let area = self.shared(index, group).area;
            let cells = positions
                .remove(&index)
                .unwrap_or_default()
                .into_iter()
                .chain([master]);
            let block = FormulaBlock::new(
                FormulaBlockId {
                    sheet: master.sheet(),
                    local: index,
                },
                area,
                cells,
                key,
                FormulaForm::Legacy,
                source,
            )
            .expect("validated shared group and actual membership");
            blocks.insert(index, block);
        }
        for (at, input) in &mut self.load.inputs {
            if let Some(index) = masters.get(at) {
                *input = CellInput::Formula(
                    FormulaText::member(Arc::clone(&blocks[index]), *at)
                        .expect("the master is a member"),
                );
            }
        }
        for member in members {
            let group = &self.groups[&member.index];
            if let Some(rule) = group.rejection {
                self.repair_rejected(member.row, member.column, member.cache, rule);
                continue;
            }
            let at = self.key(member.row, member.column);
            let block = &blocks[&member.index];
            self.load.inputs.push((
                at,
                CellInput::Formula(
                    FormulaText::member(Arc::clone(block), at).expect("validated member"),
                ),
            ));
            let shared = self.shared(member.index, group);
            self.record(member.row, member.column, Some(shared), member.cache);
        }
        Ok(())
    }

    fn sheet_data(&mut self, events: &mut Events<'_>) -> Result<(), LoadError> {
        let mut previous_row = 0u32;
        loop {
            let row = match events.next()? {
                Some(XmlEvent::Start(row)) if row.name.is(MAIN_NAMESPACE, "row") => row,
                Some(XmlEvent::Start(_)) => {
                    return Err(events.invalid("an element other than row in sheetData"));
                }
                Some(XmlEvent::Text(text)) if text.trim().is_empty() => continue,
                Some(XmlEvent::Text(_)) => return Err(events.invalid("sheetData holds text")),
                Some(XmlEvent::End(_)) => return Ok(()),
                None => return Err(events.invalid("the part ends inside sheetData")),
            };
            let number = match row.attribute("r") {
                Some(text) => address::row_number(collapsed(text)).ok_or_else(|| {
                    LoadError::InvalidRowNumber {
                        part: events.part().to_owned(),
                        text: text.to_owned(),
                    }
                })?,
                None if previous_row < MAX_ROWS => previous_row + 1,
                None => {
                    return Err(LoadError::InvalidRowNumber {
                        part: events.part().to_owned(),
                        text: String::new(),
                    });
                }
            };
            if number <= previous_row {
                return Err(events.invalid("a row that is not after the row before it"));
            }
            previous_row = number;
            // A row whose cells all show a spill reaches as far as the spill, which the engine knows (Excel 16.0.20729,
            // engine case ms-dbedit-frommany).
            let (mut cells, mut spilled) = (0u32, 0u32);
            if super::manifest::is_true(row.attribute("hidden")) {
                self.load.hidden_rows.push(number);
            }
            self.load.geometry.read_row(number, &row);
            if matches!(row.attribute("customFormat"), Some("1" | "true"))
                && let Some(style) = row.attribute("s").and_then(|s| collapsed(s).parse().ok())
            {
                self.load.row_styles.insert(number, style);
            }
            let mut previous_column = 0u32;
            loop {
                match events.next()? {
                    Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "c") => {
                        previous_column = self.cell(events, &element, number, previous_column)?;
                        cells += 1;
                        spilled += u32::from(self.filled_at(number, previous_column).is_some_and(|filled| filled.dynamic_array));
                    }
                    Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "extLst") => {
                        events.skip()?;
                    }
                    Some(XmlEvent::Start(_)) => {
                        return Err(events.invalid("an element other than c in a row"));
                    }
                    Some(XmlEvent::Text(text)) if text.trim().is_empty() => {}
                    Some(XmlEvent::Text(_)) => return Err(events.invalid("a row holds text")),
                    Some(XmlEvent::End(_)) => break,
                    None => return Err(events.invalid("the part ends inside a row")),
                }
            }
            if cells == 0 || spilled < cells {
                self.load.last_row = number;
            }
        }
    }
}

/// Reads the cells of the worksheet part `part` for the sheet `id`.
/// The namespace of an Excel 4.0 macro sheet's document element (`xm:macrosheet`).
const MACRO_SHEET_NAMESPACE: &str = "http://schemas.microsoft.com/office/excel/2006/main";

/// The records of a chart sheet or dialog sheet: its part, as it was read, and nothing of its
/// cells.
/// What a `sheetProtection` allows and protects.
fn file_protection(element: &crate::xml::XmlElement) -> super::FileProtection {
    let on = |name: &str| matches!(element.attribute(name), Some("1" | "true"));
    let mut allow = [false; 11];
    for (slot, name) in allow.iter_mut().zip([
        "formatCells", "formatColumns", "formatRows", "insertColumns", "insertRows", "insertHyperlinks",
        "deleteColumns", "deleteRows", "sort", "autoFilter", "pivotTables",
    ]) {
        // Every one of these commands is locked unless its attribute says 0.
        *slot = matches!(element.attribute(name), Some("0" | "false"));
    }
    super::FileProtection {
        password: crate::PasswordHash::of(element),
        objects: on("objects"),
        scenarios: on("scenarios"),
        allow,
        no_select: [on("selectLockedCells"), on("selectUnlockedCells")],
    }
}

/// The protection of a chart sheet (ECMA-376 18.3.1.85's `CT_ChartsheetProtection`) and whether it keeps the chart from
/// being changed.
fn chart_sheet_protection(xml: &crate::xml::XmlPart) -> Result<Option<(super::FileProtection, bool)>, LoadError> {
    let mut events = Events::new(xml);
    let Some(XmlEvent::Start(root)) = events.next()? else { return Ok(None) };
    if !root.name.is(MAIN_NAMESPACE, "chartsheet") {
        return Ok(None);
    }
    while let Some(event) = events.next()? {
        if let XmlEvent::Start(element) = event {
            if element.name.is(MAIN_NAMESPACE, "sheetProtection") {
                let content = matches!(element.attribute("content"), Some("1" | "true"));
                return Ok(Some((file_protection(&element), content)));
            }
            events.skip()?;
        }
    }
    Ok(None)
}

pub(super) fn preserved_sheet(package: &Package, part: &str) -> Result<SheetLoad, LoadError> {
    let found = package.part(part).ok_or_else(|| LoadError::MissingPart {
        part: part.to_owned(),
    })?;
    let mut load = empty_load(Arc::new(SourcePart::new(
        found.name().to_owned(),
        found.crc32(),
        found.size(),
    )));
    // A chart sheet's zoom. Nothing else of the view is shown, and a part that does not read keeps the default.
    let Ok(xml) = super::read_xml(package, found.name()) else { return Ok(load) };
    if let Ok(view) = view_from_xml(&xml) {
        load.view = super::geometry::SheetView { zoom: view.zoom, zoom_to_fit: view.zoom_to_fit, ..Default::default() };
    }
    if let Ok(Some((protection, content))) = chart_sheet_protection(&xml) {
        load.protected = content;
        load.protection = Some(protection);
    }
    // How a chart sheet prints; a dialog sheet's stays in its part.
    if found.name().contains("/chartsheets/") && let Ok(setup) = super::page_setup::read(&xml) {
        load.page_setup = setup;
    }
    Ok(load)
}

/// The records of a sheet that has no part (`r:id=""`, or an `r:id` no relationship defines):
/// an empty sheet, as Excel opens it. `name` stands for the part it has not.
pub(super) fn partless_sheet(name: &str) -> SheetLoad {
    let mut loaded = empty_load(Arc::new(SourcePart::new(name.to_owned(), 0, 0)));
    // There is no sheet part that could contain a persisted VBA code name.
    loaded.code_name = Some(None);
    loaded
}

fn empty_load(source: Arc<SourcePart>) -> SheetLoad {
    SheetLoad {
        pivots: Default::default(),
        page_setup: Default::default(),
        tab_color: None,
        conditional_sources: Vec::new(),
        review: Default::default(),
        protected: false,
        lotus_evaluation: false,
            lotus_entry: false,
            consolidation: None,
        code_name: None,
        protection: None,
        merged_areas: Vec::new(),
        edit_ranges: Vec::new(),
        ignored_number_text: Vec::new(),
        part: source,
        inputs: Vec::new(),
        styles: BTreeMap::new(),
        last_row: 0,
        row_styles: BTreeMap::new(),
        column_styles: Vec::new(),
        formulas: BTreeMap::new(),
        arrays: Vec::new(),
        data_tables: Vec::new(),
        unloaded: Vec::new(),
        always: BTreeSet::new(),
        value_caches: BTreeMap::new(),
        hidden_rows: Vec::new(),
        auto_filter: None,
        filter: None,
        filter_manual: None,
        geometry: super::geometry::SheetGeometry::default(),
        view: super::geometry::SheetView::default(),
        conditional_formats: Vec::new(),
        validations: Vec::new(),
        scenarios: None,
        watches: Vec::new(),
        sparklines: Vec::new(),
        repairs: Vec::new(),
        text_cell_markup: false,
        text_cell_values: false,
    }
}

pub(super) fn load_sheet(
    package: &Package,
    context: &Context<'_>,
    id: SheetId,
    part: &str,
    macro_sheet: bool,
) -> Result<SheetLoad, LoadError> {
    let found = package.part(part).ok_or_else(|| LoadError::MissingPart {
        part: part.to_owned(),
    })?;
    let source = Arc::new(SourcePart::new(
        found.name().to_owned(),
        found.crc32(),
        found.size(),
    ));
    let xml = read_xml(package, part)?;
    let mut events = Events::new(&xml);
    if macro_sheet {
        // A macro sheet's document element is in Excel's own namespace; what it holds is in
        // SpreadsheetML's, as a worksheet's.
        events.root(
            MACRO_SHEET_NAMESPACE,
            "macrosheet",
            "the document element is not an Excel macro sheet",
        )?;
    } else {
        events.root(
            MAIN_NAMESPACE,
            "worksheet",
            "the document element is not a SpreadsheetML worksheet",
        )?;
    }
    let mut sheet = Sheet {
        context,
        macro_sheet,
        id,
        part: Arc::clone(&source),
        load: SheetLoad {
            pivots: Default::default(),
            page_setup: Default::default(),
            tab_color: None,
            conditional_sources: Vec::new(),
            review: super::review::read(package, part, id),
            protected: false,
            lotus_evaluation: false,
            lotus_entry: false,
            consolidation: None,
            code_name: Some(None),
            protection: None,
            merged_areas: Vec::new(),
            edit_ranges: Vec::new(),
            ignored_number_text: Vec::new(),
            part: source,
            inputs: Vec::new(),
            styles: BTreeMap::new(),
            last_row: 0,
            row_styles: BTreeMap::new(),
            column_styles: Vec::new(),
            formulas: BTreeMap::new(),
            arrays: Vec::new(),
            data_tables: Vec::new(),
            unloaded: Vec::new(),
            always: BTreeSet::new(),
            value_caches: BTreeMap::new(),
            hidden_rows: Vec::new(),
            auto_filter: None,
            filter: None,
            filter_manual: None,
            geometry: super::geometry::SheetGeometry::default(),
            view: super::geometry::SheetView::default(),
            conditional_formats: Vec::new(),
            validations: Vec::new(),
            scenarios: None,
        watches: Vec::new(),
            sparklines: Vec::new(),
            repairs: Vec::new(),
            text_cell_markup: false,
            text_cell_values: false,
        },
        groups: BTreeMap::new(),
        members: Vec::new(),
        filled: Vec::new(),
        formulas: Vec::new(),
        checked: None,
        checked_templates: HashMap::new(),
        styles: Vec::new(),
    };
    let mut sheet_data = false;
    let mut sheet_properties = false;
    let mut bars = BTreeMap::new();
    let mut extension_rules = Vec::new();
    loop {
        match events.next()? {
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "ignoredErrors") => {
                loop {
                    let rule = match events.next()? {
                        Some(XmlEvent::Start(rule)) => rule,
                        Some(XmlEvent::Text(_)) => continue,
                        Some(XmlEvent::End(_)) => break,
                        None => return Err(events.invalid("the part ends inside ignoredErrors")),
                    };
                    if rule.name.is(MAIN_NAMESPACE, "ignoredError")
                        && matches!(rule.attribute("numberStoredAsText"), Some("1" | "true"))
                    {
                        let reference = rule.attribute("sqref").unwrap_or_default();
                        sheet.load.ignored_number_text.extend(
                            super::conditional::areas(reference).into_iter().filter_map(
                                |(top, left, bottom, right)| {
                                    GridArea::new(
                                        CellKey::new(id, top, left).ok()?,
                                        CellKey::new(id, bottom, right).ok()?,
                                    )
                                    .ok()
                                },
                            ),
                        );
                    }
                    events.skip()?;
                }
            }
            Some(XmlEvent::Start(element))
                if element.name.is(MAIN_NAMESPACE, "sheetProtection") =>
            {
                sheet.load.protected = matches!(element.attribute("sheet"), Some("1" | "true"));
                sheet.load.protection = Some(file_protection(&element));
                events.skip()?;
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "protectedRanges") => loop {
                match events.next()? {
                    Some(XmlEvent::Start(range)) => {
                        if range.name.is(MAIN_NAMESPACE, "protectedRange") {
                            let areas = super::conditional::areas(range.attribute("sqref").unwrap_or_default());
                            sheet.load.edit_ranges.push(super::EditRange {
                                name: range.attribute("name").unwrap_or_default().to_owned(),
                                areas: areas.into_iter().filter_map(|(top, left, bottom, right)| {
                                    GridArea::new(CellKey::new(id, top, left).ok()?, CellKey::new(id, bottom, right).ok()?).ok()
                                }).collect(),
                                password: crate::PasswordHash::of(&range),
                                security: range.attribute("securityDescriptor").map(str::to_owned),
                            });
                        }
                        events.skip()?;
                    }
                    Some(XmlEvent::Text(_)) => {}
                    Some(XmlEvent::End(_)) => break,
                    None => return Err(events.invalid("the part ends inside protectedRanges")),
                }
            },
            Some(XmlEvent::Start(element))
                if element.name.is(MAIN_NAMESPACE, "conditionalFormatting") =>
            {
                let block = super::conditional::read_block(&mut events, &element)?;
                sheet.load.conditional_formats.push(block);
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "extLst") => {
                let (unread, conditional_extensions, ranges) = super::conditional::read_extensions(
                    &mut events,
                    &mut bars,
                    &mut extension_rules,
                    &mut sheet.load.validations,
                    &mut sheet.load.sparklines,
                )?;
                if conditional_extensions {
                    sheet.load.review.conditional_extension_areas =
                        if sheet.load.review.conditional_extensions {
                            sheet
                                .load
                                .review
                                .conditional_extension_areas
                                .take()
                                .zip(ranges)
                                .map(|(mut old, next)| {
                                    old.extend(next);
                                    old
                                })
                        } else {
                            ranges
                        };
                    sheet.load.review.conditional_extensions = true;
                }
                if unread > 0 {
                    sheet.load.review.unsupported.push(format!("{unread} extension-only conditional rules are preserved but cannot be displayed or edited (dc-971p)"));
                }
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "hyperlinks") => {
                sheet.load.review.links = super::review::links(&mut events, package, part, id)?;
            }
            Some(XmlEvent::Start(element))
                if element.name.is(MAIN_NAMESPACE, "dataValidations") =>
            {
                let read = super::validation::read_validations(&mut events)?;
                sheet.load.validations.extend(read);
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "dataConsolidate") => {
                // Excel writes the element, with nothing in it, for some sheets that were never consolidated.
                let set = ["function", "startLabels", "leftLabels", "topLabels", "link"];
                let on = |name: &str| element.attribute(name).is_some_and(|own| matches!(collapsed(own), "1" | "true"));
                let mut own = super::Consolidation {
                    function: element.attribute("function").unwrap_or("sum").to_owned(),
                    top_labels: on("topLabels"),
                    left_labels: on("leftLabels"),
                    start_labels: on("startLabels"),
                    links: on("link"),
                    areas: Vec::new(),
                };
                let mut kept = set.iter().any(|name| element.attribute(name).is_some());
                while let Some(event) = events.next()? {
                    match event {
                        XmlEvent::Start(list) if list.name.is(MAIN_NAMESPACE, "dataRefs") => kept = true,
                        XmlEvent::Start(area) => {
                            kept = true;
                            let given = |name: &str| area.attribute(name).map(str::to_owned);
                            let outside = area.attributes.iter().any(|own| !matches!(own.name.local.as_str(), "ref" | "sheet"));
                            own.areas.push(given("sheet").zip(given("ref")).filter(|_| !outside));
                            events.skip()?;
                        }
                        XmlEvent::End(name) if name.is(MAIN_NAMESPACE, "dataConsolidate") => break,
                        _ => {}
                    }
                }
                sheet.load.consolidation = kept.then_some(own);
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "pivotParts") => {
                super::pivot::read_parts(package, part, id, &mut events, &mut sheet.load.pivots)?;
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "scenarios") => {
                let read = super::scenario::read(&mut events, id)?;
                if let Some(previous) = &mut sheet.load.scenarios {
                    previous.unread += previous.entries.len() + read.entries.len() + read.unread;
                    previous.entries.clear();
                } else {
                    sheet.load.scenarios = Some(read);
                }
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "sheetData") => {
                if sheet_data {
                    return Err(events.invalid("a worksheet with two sheetData elements"));
                }
                sheet_data = true;
                sheet.sheet_data(&mut events)?;
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "autoFilter") => {
                sheet.load.auto_filter = element.attribute("ref").and_then(address::area);
                (sheet.load.filter, sheet.load.filter_manual) =
                    super::filter::read(&mut events, &element, id)?;
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "sheetViews") => {
                sheet.load.view = read_view(&mut events)?;
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "sheetPr") => {
                sheet.load.lotus_evaluation =
                    matches!(element.attribute("transitionEvaluation"), Some("1" | "true"));
                sheet.load.lotus_entry = matches!(element.attribute("transitionEntry"), Some("1" | "true"));
                // The code name VBA knows the sheet by, read where `vba_document_names` looks.
                if !sheet_properties && !sheet_data {
                    sheet.load.code_name = Some(element.attribute("codeName").map(str::to_owned));
                }
                sheet_properties = true;
                super::page_setup::read_section(
                    &mut events,
                    &element,
                    &mut sheet.load.page_setup,
                    &mut sheet.load.tab_color,
                    !macro_sheet,
                )?;
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "sheetFormatPr") => {
                sheet.load.geometry.read_format(&element);
                events.skip()?;
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "cellWatches") => loop {
                match events.next()? {
                    Some(XmlEvent::Start(child)) => {
                        let at = child.attribute("r").and_then(|text| address::cell(collapsed(text)));
                        if let Some(at) = at.and_then(|(row, column)| CellKey::new(id, row, column).ok())
                            && !sheet.load.watches.contains(&at)
                        {
                            sheet.load.watches.push(at);
                        }
                        events.skip()?;
                    }
                    Some(XmlEvent::Text(_)) => {}
                    Some(XmlEvent::End(_)) => break,
                    None => return Err(events.invalid("the part ends inside cellWatches")),
                }
            },
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "mergeCells") => {
                loop {
                    match events.next()? {
                        Some(XmlEvent::Start(child))
                            if child.name.is(MAIN_NAMESPACE, "mergeCell") =>
                        {
                            if let Some((top, left, bottom, right)) =
                                child.attribute("ref").and_then(address::area)
                            {
                                let area = GridArea::new(
                                    CellKey::new(id, top, left).unwrap(),
                                    CellKey::new(id, bottom, right).unwrap(),
                                )
                                .unwrap();
                                sheet.load.merged_areas.push(area);
                            }
                            events.skip()?;
                        }
                        Some(XmlEvent::Start(_)) => events.skip()?,
                        Some(XmlEvent::Text(_)) => {}
                        Some(XmlEvent::End(_)) => break,
                        None => return Err(events.invalid("the part ends inside mergeCells")),
                    }
                }
            }
            Some(XmlEvent::Start(element)) if element.name.is(MAIN_NAMESPACE, "cols") => loop {
                match events.next()? {
                    Some(XmlEvent::Start(col)) if col.name.is(MAIN_NAMESPACE, "col") => {
                        sheet.load.geometry.read_column(&col);
                        if let (Some(first), Some(last), Some(style)) = (
                            col.attribute("min")
                                .and_then(|s| collapsed(s).parse::<u32>().ok()),
                            col.attribute("max")
                                .and_then(|s| collapsed(s).parse::<u32>().ok()),
                            col.attribute("style")
                                .and_then(|s| collapsed(s).parse().ok()),
                        ) && first >= 1
                            && first <= last
                            && last <= MAX_COLUMNS
                        {
                            sheet.load.column_styles.push((first, last, style));
                        }
                        events.skip()?;
                    }
                    Some(XmlEvent::Start(_)) => events.skip()?,
                    Some(XmlEvent::Text(_)) => {}
                    Some(XmlEvent::End(_)) => break,
                    None => return Err(events.invalid("the part ends inside cols")),
                }
            },
            Some(XmlEvent::Start(element)) => super::page_setup::read_section(
                &mut events,
                &element,
                &mut sheet.load.page_setup,
                &mut sheet.load.tab_color,
                !macro_sheet,
            )?,
            Some(XmlEvent::Text(text)) if text.trim().is_empty() => {}
            Some(XmlEvent::Text(_)) => return Err(events.invalid("worksheet holds text")),
            Some(XmlEvent::End(_)) => break,
            None => return Err(events.invalid("the part ends inside worksheet")),
        }
    }
    events.end()?;
    if !sheet_data {
        return Err(events.invalid("a worksheet without sheetData"));
    }
    sheet.finish_members()?;
    // The cells were read in order, each once, so each map is built from a sorted list.
    sheet.load.formulas = std::mem::take(&mut sheet.formulas).into_iter().collect();
    sheet.load.styles = std::mem::take(&mut sheet.styles).into_iter().collect();
    let mut load = sheet.load;
    super::pivot::read_related(package, part, id, &mut load.pivots);
    super::outline::read(&xml, &mut load.geometry)?;
    if load.geometry.outline_unsupported {
        load.review.unsupported.push(
            "Imported outline metadata cannot be edited here (dc-971p); its source is retained"
                .into(),
        );
    }
    let unread = bars
        .keys()
        .filter(|id| {
            !load
                .conditional_formats
                .iter()
                .flat_map(|b| &b.rules)
                .any(|r| r.extension_id.as_ref() == Some(*id))
        })
        .count();
    if unread > 0 {
        load.review.unsupported.push(format!("{unread} extension-only data bars are preserved but cannot be displayed or edited (dc-971p)"));
    }
    load.conditional_formats =
        super::conditional::with_extensions(std::mem::take(&mut load.conditional_formats), &bars);
    load.conditional_formats.extend(extension_rules.iter().map(super::conditional::ExtensionRule::block));
    if !load.conditional_formats.is_empty() {
        load.conditional_sources =
            crate::save::conditional::sources(&xml, id).map_err(|_| LoadError::InvalidPart {
                part: part.to_owned(),
                detail: "conditional source could not be retained",
            })?;
    }
    if !load.validations.is_empty() {
        let sources =
            crate::save::validation::sources(&xml).map_err(|_| LoadError::InvalidPart {
                part: part.to_owned(),
                detail: "validation source could not be retained",
            })?;
        if sources.len() != load.validations.len() {
            return Err(LoadError::InvalidPart {
                part: part.to_owned(),
                detail: "validation source count differs",
            });
        }
        for (rule, source) in load.validations.iter_mut().zip(sources) {
            rule.source = Some(source);
        }
    }
    Ok(load)
}

/// The top left and active cells of the first `<sheetView>` of the `<sheetViews>` element whose
/// start tag was just read (dc-uar). The active cell is the `activeCell` of the `<selection>`
/// of the pane `<pane activePane>` names (the top left pane when it names none); a value that is
/// not a cell reference is passed over.
pub(crate) fn view_from_xml(
    xml: &crate::xml::XmlPart,
) -> Result<super::geometry::SheetView, LoadError> {
    let mut events = Events::new(xml);
    while let Some(event) = events.next()? {
        if let XmlEvent::Start(e) = event {
            if e.name.is(MAIN_NAMESPACE, "sheetViews") {
                return read_view(&mut events);
            }
        }
    }
    Ok(Default::default())
}

/// The one area an `sqref` states when it is larger than a cell and the active cell is at one of
/// its corners; anything else (several areas, a single cell) is not kept as a range.
pub(crate) fn selection_of(
    active: Option<(u32, u32)>,
    sqref: &str,
) -> Option<(u32, u32, u32, u32)> {
    let (r, c, b, d) = address::area(sqref.trim())?;
    let (row, column) = active?;
    ((r, c) != (b, d) && (row == r || row == b) && (column == c || column == d))
        .then_some((r, c, b, d))
}

/// A `<selection>`: its pane, `activeCell` and `sqref`.
type SelectionRecord = (String, Option<(u32, u32)>, Option<String>);

fn read_view(events: &mut Events<'_>) -> Result<super::geometry::SheetView, LoadError> {
    let mut view = super::geometry::SheetView::default();
    let mut first = true;
    loop {
        match events.next()? {
            Some(XmlEvent::Start(element))
                if first && element.name.is(MAIN_NAMESPACE, "sheetView") =>
            {
                first = false;
                view.mode = element
                    .attribute("view")
                    .and_then(super::geometry::SheetViewMode::from_xml);
                let zoom = |attribute| {
                    element.attribute(attribute)
                        .and_then(|s| s.trim().parse::<u16>().ok())
                        .filter(|n| (10..=400).contains(n))
                };
                for mode in super::geometry::SheetViewMode::ALL {
                    if let Some(percent) = zoom(mode.zoom_attribute()) {
                        view.zooms.set(mode, percent);
                    }
                }
                view.zoom = zoom("zoomScale").or(view.zooms.get(view.active_mode()));
                view.top_left = element.attribute("topLeftCell").and_then(address::cell);
                let xml_bool = |name: &str| {
                    element.attribute(name).and_then(|s| match collapsed(s) {
                        "1" | "true" => Some(true),
                        "0" | "false" => Some(false),
                        _ => None,
                    })
                };
                view.show_grid_lines = xml_bool("showGridLines");
                view.show_row_col_headers = xml_bool("showRowColHeaders");
                view.show_formulas = xml_bool("showFormulas");
                view.show_zeros = xml_bool("showZeros");
                view.right_to_left = xml_bool("rightToLeft");
                view.show_outline_symbols = xml_bool("showOutlineSymbols");
                view.grid_color = element.attribute("colorId").and_then(|own| own.trim().parse::<u8>().ok())
                    .filter(|own| *own < 64 && xml_bool("defaultGridColor") == Some(false));
                view.zoom_to_fit = xml_bool("zoomToFit") == Some(true);
                let mut active_pane = "topLeft".to_owned();
                let mut selections: Vec<SelectionRecord> = Vec::new();
                loop {
                    match events.next()? {
                        Some(XmlEvent::Start(child)) if child.name.is(MAIN_NAMESPACE, "pane") => {
                            view.pane_top_left =
                                child.attribute("topLeftCell").and_then(address::cell);
                            let position = |name| {
                                child
                                    .attribute(name)
                                    .unwrap_or("0")
                                    .trim()
                                    .parse::<f64>()
                                    .ok()
                                    .filter(|n| n.is_finite() && *n >= 0.)
                            };
                            let count = |name| pane_count(child.attribute(name).unwrap_or("0"));
                            let frozen =
                                matches!(child.attribute("state"), Some("frozen" | "frozenSplit"));
                            view.frozen = if frozen {
                                count("ySplit")
                                    .zip(count("xSplit"))
                                    .and_then(|(r, c)| calc_doc_model::FrozenPanes::new(r, c))
                            } else {
                                None
                            };
                            view.split_window = (!frozen || view.frozen.is_none())
                                && (count("xSplit") != Some(0) || count("ySplit") != Some(0));
                            if !frozen {
                                view.split = position("xSplit")
                                    .zip(position("ySplit"))
                                    .filter(|(x, y)| *x > 0. || *y > 0.)
                                    .map(|(x, y)| (x.to_bits(), y.to_bits()));
                            }
                            if let Some(pane) = child.attribute("activePane") {
                                active_pane = pane.trim().to_owned();
                            }
                            events.skip()?;
                        }
                        Some(XmlEvent::Start(child))
                            if child.name.is(MAIN_NAMESPACE, "selection") =>
                        {
                            let pane = child
                                .attribute("pane")
                                .unwrap_or("topLeft")
                                .trim()
                                .to_owned();
                            selections.push((
                                pane,
                                child.attribute("activeCell").and_then(address::cell),
                                child.attribute("sqref").map(str::to_owned),
                            ));
                            events.skip()?;
                        }
                        Some(XmlEvent::Start(_)) => events.skip()?,
                        Some(XmlEvent::Text(_)) => {}
                        Some(XmlEvent::End(_)) => break,
                        None => return Err(events.invalid("the part ends inside sheetView")),
                    }
                }
                view.active_pane = match active_pane.as_str() {
                    "topRight" => 1,
                    "bottomLeft" => 2,
                    "bottomRight" => 3,
                    _ => 0,
                };
                let chosen = selections.iter().find(|(pane, ..)| *pane == active_pane);
                view.active_cell = chosen.and_then(|(_, cell, _)| *cell);
                view.selection =
                    chosen.and_then(|(_, cell, sqref)| selection_of(*cell, sqref.as_deref()?));
            }
            Some(XmlEvent::Start(_)) => events.skip()?,
            Some(XmlEvent::Text(_)) => {}
            Some(XmlEvent::End(_)) => return Ok(view),
            None => return Err(events.invalid("the part ends inside sheetViews")),
        }
    }
}

// Frozen split attributes have XML Schema double syntax, while their values count bands.
fn pane_count(text: &str) -> Option<u32> {
    collapsed(text)
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0 && n.fract() == 0.0 && *n <= u32::MAX as f64)
        .map(|n| n as u32)
}

/// A numeric constant as Excel opens it: -0 and a subnormal as +0, every other number as written
/// (wh1, Excel 16.0.20625 on the Ryzen 7 4800H, 2026-12-06: the dc-vs2xl.1 handmade files read +0
/// for <v> of +-least and +-largest subnormal, -0 and -0.0; NUM.SUBNORMAL.CELL-WRITE).
fn opened(number: FiniteNumber) -> FiniteNumber {
    let value = number.get();
    if value == 0.0 || value.is_subnormal() {
        FiniteNumber::new(0.0).expect("zero is finite")
    } else {
        number
    }
}

#[cfg(test)]
mod pane_tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn frozen_counts_accept_integral_double_syntax_only() {
        for text in ["1", "1.0", "1E0", " 1.0 "] {
            assert_eq!(pane_count(text), Some(1), "{text}");
        }
        for text in ["-1", "0.5", "NaN", "INF", "inf", "4294967296", ""] {
            assert_eq!(pane_count(text), None, "{text}");
        }
        assert_eq!(pane_count("-0.0"), Some(0));
    }
}

#[cfg(test)]
mod origin_tests {
    use super::*;
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn shared_cell_callee_text_and_template_operands_move_together() {
        use calc_doc_model::value::{IdAllocator, SheetId};
        use calc_fml::reference::{FormulaAnchor, template_key};
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = ids.issue().unwrap();
        let master = CellKey::new(sheet, 1, 2).unwrap();
        let member = CellKey::new(sheet, 1, 3).unwrap();
        let text = "A1(2)+Module1.A1(2)+LOG10(100)";
        let source = SharedSource::from_source(
            master,
            ExcelText::from_utf16_code_units(text.encode_utf16().collect()),
        )
        .unwrap();
        let moved = source.try_render(member).unwrap().to_string_lossy();
        assert_eq!(moved, "B1(2)+Module1.A1(2)+LOG10(100)");
        assert_eq!(
            template_key(text, FormulaAnchor::new(master)),
            template_key(&moved, FormulaAnchor::new(member))
        );
        assert_ne!(
            template_key(text, FormulaAnchor::new(master)),
            template_key(text, FormulaAnchor::new(member))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn first_window_origins_and_fractional_twip_splits_remain_distinct() {
        let xml=crate::xml::XmlPart::new("views.xml".into(),br#"<sheetViews xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetView workbookViewId="0" topLeftCell="C5"><pane xSplit="2400.5" ySplit="1800" topLeftCell="H100" activePane="bottomRight" state="split"/><selection pane="topLeft" activeCell="C5"/><selection pane="bottomRight" activeCell="J101"/></sheetView></sheetViews>"#.to_vec(),Default::default());
        let mut events = Events::new(&xml);
        events.root(MAIN_NAMESPACE, "sheetViews", "views").unwrap();
        let view = read_view(&mut events).unwrap();
        assert_eq!(view.top_left, Some((5, 3)));
        assert_eq!(view.pane_top_left, Some((100, 8)));
        assert_eq!(view.active_cell, Some((101, 10)));
        assert_eq!(view.active_pane, 3);
        assert_eq!(view.frozen, None);
        assert!(view.split_window);
        assert_eq!(view.split, Some((2400.5f64.to_bits(), 1800f64.to_bits())));
    }
}
