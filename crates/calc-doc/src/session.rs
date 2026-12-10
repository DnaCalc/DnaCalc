//! The constrained workbook a formula session is kept in: an ordinary .xlsx with one sheet, at most
//! one formula cell and constants in the other cells, read and written through this codec.
//!
//! A formula-session application (DNA OneCalc) keeps one Excel formula, the cell it is entered
//! in and the constants it reads. [`SessionFile`] is that content as plain data, and
//! [`read_session`] and [`write_session`] are its two directions, over the codec's own route
//! ([`open`], [`load`], [`prepare_edit`], [`prepare_save`] and [`write()`]): no second reader and
//! no second writer. A session saved here is a valid workbook Excel opens with the same formula
//! and constants, and a workbook Excel saved with that content reads back.
//!
//! What a session file holds:
//! - one sheet, named as the workbook names it;
//! - at most one formula cell: an ordinary formula, a dynamic-array formula (what Excel 365 writes
//!   when a formula can give several values) or a legacy array formula over its one cell
//!   (`{=...}`, entered with Ctrl+Shift+Enter). The text is the file's, with the prefixes Excel
//!   writes (`_xlfn.`); [`write_session`] adds them to a formula given as entered;
//! - constants: numbers, text, logicals and error values, one per cell;
//! - optionally one custom XML item of the application's own namespace for what the format has
//!   no place for (the application's options, its add-in list), kept opaque;
//! - optionally a look ([`SessionLook`], dc-0f1k.20): the cell format of the formula's cell and the
//!   cells its result fills, and conditional formats over the same cells, as ordinary Excel
//!   formats (`xf`, `cfRule` and `dxf`);
//! - optionally a VBA project ([`SessionVba`]): the file is then an .xlsm. The project part is an
//!   opaque blob here (theory 5a): CalcVBA reads what is inside it, and a save puts it back as the
//!   session holds it, with its relationship, its content type and the document code names its
//!   document modules bind by.
//!
//! A workbook outside that is refused with a typed [`SessionRefusal`] before anything is read
//! into a session: more sheets, formulas or array areas than the content allows, defined names,
//! tables, charts, pivot tables, validations, conditional formats over other ranges than the
//! result's or ones a session cannot hold, or merged cells.
//! Nothing is dropped silently except what carries no calculation: styles other than the formula
//! cell's, the document's properties and a cached result (a reopen calculates the formula again, so a file's cached result
//! is never read as a value).

pub use crate::session_look::{SessionDxf, SessionFormat, SessionLook, SessionRule};
use crate::session_look::{look_operations, read_dxf, read_format};
use crate::{
    CustomXmlItem, LoadedWorkbook, MemorySource, OpenPolicy, PackageRead, SavePolicy, load, open,
    prepare_edit, prepare_save, write,
};
use calc_doc_model::value::{
    CellKey, ExcelText, GridArea, IdAllocator, SheetId, WorksheetErrorCode,
};
use calc_doc_model::{
    ArrayFormula, ArrayKind, CachedValue, CellInput, CellText, FiniteNumber, FormulaForm,
    FormulaText, OpBatch, SheetName, WorkbookOp,
};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

/// How the session's formula is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionArray {
    /// An ordinary formula, written with no array marker: Excel 365 stores one that cannot give
    /// several values this way, and any other formula stored this way is a legacy formula (implicit
    /// intersection, [`plain_formula_needs_legacy`]).
    Plain,
    /// A dynamic-array formula.
    Dynamic,
    /// A legacy array formula over its one cell: `{=...}`.
    Legacy,
}

/// The session's one formula and where it is entered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionFormula {
    /// Row of the formula cell.
    pub row: u32,
    /// Column of the formula cell.
    pub column: u32,
    /// The text after the `=`. Read from a file, it is the file's spelling; given to
    /// [`write_session`], it is the entry spelling and gets the prefixes Excel writes.
    pub text: String,
    /// Array storage form selected for the formula.
    pub array: SessionArray,
}

/// Whether the plain formula `text` (the text after the `=`, as a file stores it) gives a different
/// result entered in the dynamic form than in the legacy form of an older Excel (implicit
/// intersection). Excel 365 stores a formula that cannot give several values as a plain formula
/// (`=SUM(A1:A3)`), where the two forms agree; one that can is stored as a dynamic-array formula.
/// A plain formula of the second kind in a file is a legacy formula, which the dynamic form would
/// read differently.
pub fn plain_formula_needs_legacy(text: &str) -> bool {
    let Ok(entered) = FormulaText::with_form(
        ExcelText::from_utf16_code_units(text.encode_utf16().collect()),
        FormulaForm::Dynamic,
    ) else {
        return false;
    };
    crate::file_form(&entered, &[]).is_ok_and(|form| form.dynamic)
}

/// A constant a cell holds.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionValue {
    /// Numeric worksheet value.
    Number(f64),
    /// Text worksheet value.
    Text(String),
    /// Logical worksheet value.
    Logical(bool),
    /// Worksheet error value.
    Error(WorksheetErrorCode),
}

/// One constant cell.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionConstant {
    /// Row of the stored cell.
    pub row: u32,
    /// Column of the stored cell.
    pub column: u32,
    /// Value associated with the stored cell.
    pub value: SessionValue,
}

/// The content of a session file.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionFile {
    /// The one sheet's name.
    pub sheet: String,
    /// Formula attached to the cell, if present.
    pub formula: Option<SessionFormula>,
    /// The constants, in row-major order.
    pub constants: Vec<SessionConstant>,
    /// What the application keeps in its own custom XML item, when the file holds one (on a read)
    /// or when a save should write one.
    pub custom: Option<CustomXmlItem>,
    /// Whether the workbook counts serial dates from 1904 (`workbookPr date1904`) rather than 1900.
    pub date_1904: bool,
    /// The calculated result to store as the formula's cached result, which no reader takes as a
    /// value; only a number, text, logical or error. [`read_session`] leaves it `None`.
    pub cached: Option<SessionValue>,
    /// The workbook's VBA project, when it carries one (an .xlsm).
    pub vba: Option<SessionVba>,
    /// The cell format and conditional formats over the formula's cell and the cells its result
    /// spills into, as ordinary Excel formats (dc-0f1k.20).
    pub look: Option<SessionLook>,
}

/// A session's VBA project: the `vbaProject.bin` part as bytes, and the code names that bind the
/// project's document modules to the workbook and its sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionVba {
    /// Bytes of the session's VBA project.
    pub project: Vec<u8>,
    /// The workbook's code name (`workbookPr codeName`, `ThisWorkbook` in English Excel).
    pub workbook_code_name: Option<String>,
    /// The sheet's code name (`sheetPr codeName`, `Sheet1`).
    pub sheet_code_name: Option<String>,
}

/// Why a workbook is not a session file, or why a session could not be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionRefusal {
    /// The bytes are not a package this codec opens, or its workbook does not load.
    Unreadable {
        /// Reason the source session could not be read.
        detail: String,
    },
    /// The workbook has more or fewer than one sheet.
    Sheets {
        /// Number of sheets found in the source package.
        count: usize,
    },
    /// The workbook has more than one formula cell.
    Formulas {
        /// Number of formulas found in the session.
        count: usize,
    },
    /// The formula is an array formula over more than its one cell.
    ArrayArea {
        /// Height of the array region.
        rows: u32,
        /// Width of the array region.
        columns: u32,
    },
    /// A defined name, table, chart, pivot table, validation, conditional format or merged area:
    /// content this file does not hold.
    Content {
        /// Source content that cannot be represented in a session.
        what: &'static str,
    },
    /// The workbook's VBA project part could not be read.
    VbaProject {
        /// Reason the VBA project could not be included.
        detail: String,
    },
    /// A cell holds something a constant cannot be here, or text too long.
    Cell {
        /// Row of the affected formula.
        row: u32,
        /// Column of the affected formula.
        column: u32,
        /// Diagnostic for the affected formula.
        detail: String,
    },
    /// The session could not be written.
    Write {
        /// Reason session output could not be written.
        detail: String,
    },
}

impl fmt::Display for SessionRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable { detail } => {
                write!(f, "the file cannot be read as a workbook: {detail}")
            }
            Self::Sheets { count: 0 } => f.write_str("the workbook has no sheet"),
            Self::Sheets { count } => {
                write!(f, "the workbook has {count} sheets; a session has one")
            }
            Self::Formulas { count } => {
                write!(f, "the sheet has {count} formulas; a session has one")
            }
            Self::ArrayArea { rows, columns } => write!(
                f,
                "the formula is an array formula over {rows} x {columns} cells; a session's formula fills one cell"
            ),
            Self::Content { what } => {
                write!(f, "the workbook has {what}, which a session does not hold")
            }
            Self::VbaProject { detail } => write!(f, "the VBA project: {detail}"),
            Self::Cell {
                row,
                column,
                detail,
            } => {
                write!(f, "the cell at row {row}, column {column}: {detail}")
            }
            Self::Write { detail } => write!(f, "the session could not be written: {detail}"),
        }
    }
}

impl std::error::Error for SessionRefusal {}

fn unreadable(detail: impl fmt::Display) -> SessionRefusal {
    SessionRefusal::Unreadable {
        detail: detail.to_string(),
    }
}

fn open_bytes(bytes: Vec<u8>) -> Result<LoadedWorkbook, SessionRefusal> {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
    let document = open(source, &OpenPolicy::default()).map_err(unreadable)?;
    let mut ids: IdAllocator<SheetId> = IdAllocator::new();
    load(&document, &mut ids).map_err(unreadable)
}

fn text_of(text: &ExcelText) -> String {
    text.to_string_lossy()
}

/// Reads the session a workbook holds, refusing a workbook outside the constraints.
/// `namespace` names the application's custom XML item, which is returned when the file holds one.
pub fn read_session(bytes: Vec<u8>, namespace: &str) -> Result<SessionFile, SessionRefusal> {
    let loaded = open_bytes(bytes)?;
    let vba = read_vba(&loaded)?;
    let model = loaded.model();
    let sheets = model.sheets();
    let [entry] = sheets else {
        return Err(SessionRefusal::Sheets {
            count: sheets.len(),
        });
    };
    let sheet = entry.id();
    let definitions = model.definitions();
    if !definitions.names().is_empty() || loaded.defined_names_not_loaded() > 0 {
        return Err(SessionRefusal::Content {
            what: "defined names",
        });
    }
    if !definitions.tables().is_empty() {
        return Err(SessionRefusal::Content { what: "tables" });
    }
    if definitions.pivots().tables().next().is_some() {
        return Err(SessionRefusal::Content {
            what: "pivot tables",
        });
    }
    if let Some(loaded_sheet) = loaded.sheet(sheet) {
        if !loaded_sheet.merged_areas().is_empty() {
            return Err(SessionRefusal::Content {
                what: "merged cells",
            });
        }
        if !loaded_sheet.validations().is_empty() {
            return Err(SessionRefusal::Content {
                what: "data validation",
            });
        }
        if !loaded_sheet.charts().charts.is_empty() || loaded_sheet.charts().unread > 0 {
            return Err(SessionRefusal::Content { what: "charts" });
        }
    }
    let mut formula: Option<SessionFormula> = None;
    let mut formulas = 0usize;
    let mut filled: Vec<GridArea> = Vec::new();
    let mut constants = Vec::new();
    for (at, input) in model.sheet_cells(sheet).into_iter().flatten() {
        let (row, column) = (at.row(), at.column());
        let cell_refusal = |detail: &str| SessionRefusal::Cell {
            row,
            column,
            detail: detail.to_owned(),
        };
        match input {
            CellInput::Formula(text) => {
                formulas += 1;
                let array = match definitions.array(at) {
                    None => SessionArray::Plain,
                    Some(array) => {
                        let area = array.area();
                        let (rows, columns) = (
                            area.last().row() - area.first().row() + 1,
                            area.last().column() - area.first().column() + 1,
                        );
                        match array.kind() {
                            ArrayKind::Legacy if (rows, columns) != (1, 1) => {
                                return Err(SessionRefusal::ArrayArea { rows, columns });
                            }
                            ArrayKind::Legacy => SessionArray::Legacy,
                            ArrayKind::Dynamic { .. } => {
                                filled.push(area);
                                SessionArray::Dynamic
                            }
                        }
                    }
                };
                formula = Some(SessionFormula {
                    row,
                    column,
                    text: text_of(&text.rendered()),
                    array,
                });
            }
            CellInput::Number(number) => constants.push(SessionConstant {
                row,
                column,
                value: SessionValue::Number(number.get()),
            }),
            CellInput::Text(text) => constants.push(SessionConstant {
                row,
                column,
                value: SessionValue::Text(text_of(text.text())),
            }),
            CellInput::Logical(value) => constants.push(SessionConstant {
                row,
                column,
                value: SessionValue::Logical(*value),
            }),
            CellInput::Error(code) => constants.push(SessionConstant {
                row,
                column,
                value: SessionValue::Error(*code),
            }),
            #[allow(unreachable_patterns)]
            _ => return Err(cell_refusal("not a constant or a formula")),
        }
    }
    if formulas > 1 {
        return Err(SessionRefusal::Formulas { count: formulas });
    }
    // A dynamic array's spilled cells hold the result it last had, not constants.
    constants.retain(|constant| {
        !filled.iter().any(|area| {
            CellKey::new(area.sheet(), constant.row, constant.column)
                .is_ok_and(|cell| area.contains(cell))
        })
    });
    let look = read_look(&loaded, sheet, formula.as_ref(), &constants)?;
    let custom = match loaded
        .custom_xml(namespace)
        .map_err(unreadable)?
        .into_iter()
        .next()
    {
        Some((_, content)) => Some(CustomXmlItem {
            namespace: namespace.to_owned(),
            content,
        }),
        None => None,
    };
    Ok(SessionFile {
        sheet: text_of(entry.name().text()),
        formula,
        constants,
        custom,
        date_1904: loaded.date_system() == crate::DateSystem::Date1904,
        cached: None,
        vba,
        look,
    })
}

/// The look a session file holds: the formula cell's own format and the conditional formats, which
/// must all cover one range (the cells of the formula's result).
fn read_look(
    loaded: &LoadedWorkbook,
    sheet: SheetId,
    formula: Option<&SessionFormula>,
    constants: &[SessionConstant],
) -> Result<Option<SessionLook>, SessionRefusal> {
    let styles = loaded.model().definitions().styles().clone();
    let Some(loaded_sheet) = loaded.sheet(sheet) else {
        return Ok(None);
    };
    let mut look = SessionLook::default();
    let mut area: Option<(u32, u32, u32, u32)> = None;
    for block in loaded_sheet.conditional_formats() {
        if block.unread_container {
            return Err(SessionRefusal::Content {
                what: "conditional formats with extensions",
            });
        }
        let [one] = block.areas.as_slice() else {
            return Err(SessionRefusal::Content {
                what: "conditional formats over several ranges",
            });
        };
        if *area.get_or_insert(*one) != *one {
            return Err(SessionRefusal::Content {
                what: "conditional formats over different ranges",
            });
        }
        for rule in &block.rules {
            // A data bar Excel 2010 or later saved names its extension (`x14:id`), which the loader
            // counts as unread; the extension's lengths and gradient are applied to the bar.
            let extension_only =
                rule.kind == "dataBar" && rule.extension_id.is_some() && rule.data_bar.is_some();
            if rule.unread && !extension_only {
                return Err(SessionRefusal::Content {
                    what: "conditional formats this version does not read",
                });
            }
            let dxf = match rule.dxf {
                Some(index) => {
                    let Some(d) = styles.differential_formats.get(index as usize) else {
                        return Err(SessionRefusal::Content {
                            what: "a conditional format with a missing differential format",
                        });
                    };
                    if d.border.is_some() || d.alignment.is_some() || d.protection.is_some() {
                        return Err(SessionRefusal::Content {
                            what: "conditional formats with borders or alignment",
                        });
                    }
                    read_dxf(&styles, index)
                }
                None => None,
            };
            let mut rule = rule.clone();
            rule.dxf = None;
            look.rules.push(SessionRule { rule, dxf });
        }
    }
    look.rules.sort_by_key(|r| r.rule.priority);
    if let Some((top, left, bottom, right)) = area {
        (look.row, look.column, look.rows, look.columns) =
            (top, left, bottom - top + 1, right - left + 1);
    }
    // The format is the formula cell's own; a session without a formula keeps it on the first
    // formatted cell.
    let anchor = match formula {
        Some(formula) => Some((formula.row, formula.column)),
        // (a constant's cell format is not a look: the application's own cell is a blank one)
        None => loaded_sheet
            .styled_cells()
            .map(|(r, c, _)| (r, c))
            .filter(|&(r, c)| !constants.iter().any(|k| (k.row, k.column) == (r, c)))
            .min(),
    };
    if let Some((row, column)) = anchor {
        let style = loaded_sheet
            .explicit_styles()
            .find(|&(r, c, _)| (r, c) == (row, column))
            .map(|(_, _, s)| s)
            .unwrap_or_else(|| loaded_sheet.default_style(row, column));
        look.format = read_format(&styles, style);
        if look.format.is_some() && area.is_none() {
            // The cells the format covers: the anchor's own and the cells below and right of it that
            // carry the same format (a result that spilled).
            let (mut rows, mut columns) = (1u32, 1u32);
            let same = |r: u32, c: u32| {
                loaded_sheet
                    .explicit_styles()
                    .any(|(r2, c2, s)| (r2, c2, s) == (r, c, style))
            };
            while same(row + rows, column) {
                rows += 1;
            }
            while same(row, column + columns) {
                columns += 1;
            }
            (look.row, look.column, look.rows, look.columns) = (row, column, rows, columns);
        }
    }
    Ok((look.format.is_some() || !look.rules.is_empty()).then_some(look))
}

fn read_vba(loaded: &LoadedWorkbook) -> Result<Option<SessionVba>, SessionRefusal> {
    let refused = |error: crate::VbaReadError| SessionRefusal::VbaProject {
        detail: error.to_string(),
    };
    let Some(part) = loaded.vba_project(&Default::default()).map_err(refused)? else {
        return Ok(None);
    };
    let mut vba = SessionVba {
        project: part.bytes,
        workbook_code_name: None,
        sheet_code_name: None,
    };
    for (name, sheet) in loaded.vba_document_names().map_err(refused)? {
        match sheet {
            None => vba.workbook_code_name = Some(name),
            Some(_) => vba.sheet_code_name = Some(name),
        }
    }
    Ok(Some(vba))
}

/// The VBA project of an add-in or workbook file (an .xlam, .xlsm or .xlsb) that is not a
/// session: the project part as bytes and the workbook's code name, for an application that loads
/// the file's worksheet functions. Only the package is read (the workbook part's relationships
/// and its `workbookPr`), never the workbook's cells. `None` when the file has no project.
pub fn read_vba_file(bytes: Vec<u8>) -> Result<Option<SessionVba>, SessionRefusal> {
    let unreadable = |detail: String| SessionRefusal::Unreadable { detail };
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
    let document = open(source, &OpenPolicy::default()).map_err(|e| unreadable(e.to_string()))?;
    let package = document.package();
    let workbook = package
        .relationships_of(None)
        .into_iter()
        .flat_map(|r| r.items())
        .find(|r| r.kind == crate::load::OFFICE_DOCUMENT)
        .and_then(|r| r.resolved.clone())
        .ok_or_else(|| unreadable("the package names no workbook part".to_owned()))?;
    let refused = |error: crate::VbaReadError| SessionRefusal::VbaProject {
        detail: error.to_string(),
    };
    let Some(part) = crate::vba::read(package, &workbook, &Default::default()).map_err(refused)?
    else {
        return Ok(None);
    };
    let xml = package
        .read_xml(&workbook)
        .map_err(|e| refused(crate::VbaReadError::Part(e)))?;
    let mut reader = xml.reader();
    let mut workbook_code_name = None;
    while let Some(event) = reader
        .next_event()
        .map_err(|e| refused(crate::VbaReadError::CodeName(e.to_string())))?
    {
        if let crate::xml::XmlEvent::Start(element) = event
            && element.name.is(crate::load::MAIN_NAMESPACE, "workbookPr")
        {
            workbook_code_name = element.attribute("codeName").map(str::to_owned);
        }
    }
    Ok(Some(SessionVba {
        project: part.bytes,
        workbook_code_name,
        sheet_code_name: None,
    }))
}

fn cell_input(value: &SessionValue, row: u32, column: u32) -> Result<CellInput, SessionRefusal> {
    let refused = |detail: &str| SessionRefusal::Cell {
        row,
        column,
        detail: detail.to_owned(),
    };
    Ok(match value {
        SessionValue::Number(number) => CellInput::Number(
            FiniteNumber::new(*number).ok_or_else(|| refused("a number a cell cannot hold"))?,
        ),
        SessionValue::Text(text) => CellInput::Text(
            CellText::new(ExcelText::from_utf16_code_units(
                text.encode_utf16().collect(),
            ))
            .ok_or_else(|| refused("text longer than a cell holds"))?,
        ),
        SessionValue::Logical(value) => CellInput::Logical(*value),
        SessionValue::Error(code) => CellInput::Error(*code),
    })
}

/// The bytes of the workbook `session` is kept in.
pub fn write_session(session: &SessionFile) -> Result<Vec<u8>, SessionRefusal> {
    let write_refused = |detail: String| SessionRefusal::Write { detail };
    // The sheet name is checked as the model checks it before it goes into the new package.
    SheetName::new(ExcelText::from_utf16_code_units(
        session.sheet.encode_utf16().collect(),
    ))
    .map_err(|error| write_refused(format!("the sheet name: {error:?}")))?;
    let loaded = open_bytes(crate::blank::blank_package_with(
        &session.sheet,
        session.date_1904,
        session.vba.as_ref().map(|vba| crate::blank::Project {
            part: &vba.project,
            workbook_code_name: vba.workbook_code_name.as_deref(),
            sheet_code_name: vba.sheet_code_name.as_deref(),
            ribbon: Default::default(),
        }),
    ))?;
    let model = loaded.model();
    let sheet = model.sheets()[0].id();
    let cell = |row: u32, column: u32| {
        CellKey::new(sheet, row, column).map_err(|_| SessionRefusal::Cell {
            row,
            column,
            detail: "outside the sheet".to_owned(),
        })
    };
    let mut operations = Vec::new();
    for constant in &session.constants {
        operations.push(WorkbookOp::SetCell {
            at: cell(constant.row, constant.column)?,
            input: cell_input(&constant.value, constant.row, constant.column)?,
        });
    }
    let mut cached: BTreeMap<CellKey, CachedValue> = BTreeMap::new();
    if let Some(formula) = &session.formula {
        let at = cell(formula.row, formula.column)?;
        let entered = FormulaText::with_form(
            ExcelText::from_utf16_code_units(formula.text.encode_utf16().collect()),
            FormulaForm::Dynamic,
        )
        .map_err(|error| write_refused(error.to_string()))?;
        let form = crate::file_form(&entered, model.definitions().names())
            .map_err(|error| write_refused(format!("the formula has no file form: {error:?}")))?;
        let text = ExcelText::from_utf16_code_units(form.text);
        let kind = match formula.array {
            SessionArray::Legacy => Some(ArrayKind::Legacy),
            // A plain formula stays plain: a legacy formula, even when it could give several values.
            SessionArray::Plain => None,
            SessionArray::Dynamic if form.dynamic => Some(ArrayKind::Dynamic { collapsed: false }),
            SessionArray::Dynamic => None,
        };
        let input = CellInput::Formula(
            FormulaText::with_form(
                text,
                if kind.is_some_and(|kind| kind != ArrayKind::Legacy) {
                    FormulaForm::Dynamic
                } else {
                    FormulaForm::Legacy
                },
            )
            .map_err(|error| write_refused(error.to_string()))?,
        );
        operations.push(match kind {
            Some(kind) => WorkbookOp::SetArray {
                array: ArrayFormula::new(GridArea::cell(at), kind),
                input,
            },
            None => WorkbookOp::SetCell { at, input },
        });
        if let Some(value) = &session.cached {
            let value = match cell_input(value, formula.row, formula.column)? {
                CellInput::Number(number) => CachedValue::Number(number),
                CellInput::Text(text) => CachedValue::Text(text),
                CellInput::Logical(value) => CachedValue::Logical(value),
                CellInput::Error(code) => CachedValue::Error(code),
                CellInput::Formula(_) => unreachable!("a cached value is never a formula"),
            };
            cached.insert(at, value);
        }
    }
    if let Some(look) = &session.look {
        operations.extend(look_operations(look, model.definitions().styles(), sheet)?);
    }
    let edited = prepare_edit(
        model,
        &OpBatch {
            base: model.revision(),
            operations,
        },
    )
    .map_err(|error| write_refused(format!("{error:?}")))?
    .into_model();
    let mut snapshot = if cached.is_empty() {
        loaded.snapshot(&edited)
    } else {
        loaded.snapshot_with_values(&edited, cached)
    };
    if let Some(item) = &session.custom {
        snapshot = snapshot.with_custom_xml(vec![item.clone()]);
    }
    let plan = prepare_save(&snapshot, &SavePolicy::default())
        .map_err(|refusal| write_refused(refusal.to_string()))?;
    let mut out = Vec::new();
    write(plan, &mut out).map_err(|error| write_refused(error.to_string()))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ConditionalRule;

    const NAMESPACE: &str = "urn:example:session-options";

    fn custom(text: &str) -> Option<CustomXmlItem> {
        Some(CustomXmlItem {
            namespace: NAMESPACE.to_owned(),
            content: format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<options xmlns=\"{NAMESPACE}\">{text}</options>"
            )
            .into_bytes(),
        })
    }

    fn session() -> SessionFile {
        SessionFile {
            sheet: "Sheet1".to_owned(),
            formula: Some(SessionFormula {
                row: 1,
                column: 8,
                text: "SUM(A1:A3)+LEN(B1)".to_owned(),
                array: SessionArray::Plain,
            }),
            constants: vec![
                SessionConstant {
                    row: 1,
                    column: 1,
                    value: SessionValue::Number(1.5),
                },
                SessionConstant {
                    row: 1,
                    column: 2,
                    value: SessionValue::Text("é & < >".to_owned()),
                },
                SessionConstant {
                    row: 2,
                    column: 1,
                    value: SessionValue::Number(2.0),
                },
                SessionConstant {
                    row: 2,
                    column: 2,
                    value: SessionValue::Logical(true),
                },
                SessionConstant {
                    row: 3,
                    column: 2,
                    value: SessionValue::Error(WorksheetErrorCode::NA),
                },
            ],
            custom: custom("<locale>de-DE</locale>"),
            date_1904: false,
            cached: None,
            vba: None,
            look: None,
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_session_survives_its_own_file() {
        let original = session();
        let bytes = write_session(&original).expect("written");
        let read = read_session(bytes, NAMESPACE).expect("read back");
        assert_eq!(read, original);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_formula_form_and_entry_spelling_reach_the_file() {
        let mut original = session();
        original.formula = Some(SessionFormula {
            row: 4,
            column: 2,
            text: "SEQUENCE(2,2)".to_owned(),
            array: SessionArray::Dynamic,
        });
        let bytes = write_session(&original).expect("written");
        let read = read_session(bytes, NAMESPACE).expect("read back");
        let formula = read.formula.expect("a formula");
        assert_eq!(formula.text, "_xlfn.SEQUENCE(2,2)");
        assert_eq!(formula.array, SessionArray::Dynamic);
        assert_eq!((formula.row, formula.column), (4, 2));
        // The spilled area is not constants, and the other constants are all kept.
        assert_eq!(read.constants.len(), 5);

        original.formula = Some(SessionFormula {
            row: 1,
            column: 8,
            text: "A1:A2*2".to_owned(),
            array: SessionArray::Legacy,
        });
        let read = read_session(write_session(&original).unwrap(), NAMESPACE).unwrap();
        let formula = read.formula.unwrap();
        assert_eq!(
            (formula.text.as_str(), formula.array),
            ("A1:A2*2", SessionArray::Legacy)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_cached_result_is_written_and_never_read_as_a_value() {
        let mut original = session();
        original.cached = Some(SessionValue::Number(5.0));
        let bytes = write_session(&original).expect("written");
        let document = crate::open(
            Arc::new(MemorySource::new(bytes.clone())),
            &OpenPolicy::default(),
        )
        .expect("opens");
        let sheet = String::from_utf8(
            document
                .package()
                .read_part("xl/worksheets/sheet1.xml")
                .expect("the sheet part"),
        )
        .expect("UTF-8");
        assert!(
            sheet.contains("<f>SUM(A1:A3)+LEN(B1)</f><v>5</v>"),
            "{sheet}"
        );
        let read = read_session(bytes, NAMESPACE).expect("read back");
        assert_eq!(read.cached, None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_custom_item_is_replaced_not_duplicated_on_a_second_save() {
        let first = write_session(&session()).unwrap();
        let loaded = open_bytes(first).unwrap();
        assert_eq!(loaded.custom_xml(NAMESPACE).unwrap().len(), 1);
        let mut again = session();
        again.custom = custom("<locale>fr-FR</locale>");
        let read = read_session(write_session(&again).unwrap(), NAMESPACE).unwrap();
        assert!(
            String::from_utf8(read.custom.unwrap().content)
                .unwrap()
                .contains("fr-FR")
        );
        // A file without the item reads without one.
        let mut bare = session();
        bare.custom = None;
        assert!(
            read_session(write_session(&bare).unwrap(), NAMESPACE)
                .unwrap()
                .custom
                .is_none()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_workbook_outside_the_constraints_is_refused_with_its_reason() {
        // Not a package at all.
        assert!(matches!(
            read_session(b"not a zip".to_vec(), NAMESPACE),
            Err(SessionRefusal::Unreadable { .. })
        ));
        // An empty session is a valid file with one sheet and no cells.
        let empty = SessionFile {
            sheet: "Data".to_owned(),
            formula: None,
            constants: vec![],
            custom: None,
            date_1904: false,
            cached: None,
            vba: None,
            look: None,
        };
        assert_eq!(
            read_session(write_session(&empty).unwrap(), NAMESPACE).unwrap(),
            empty
        );
    }

    fn rule(kind: &str, priority: i64) -> ConditionalRule {
        ConditionalRule {
            unread: false,
            kind: kind.to_owned(),
            priority,
            stop_if_true: false,
            dxf: None,
            operator: None,
            formulas: Vec::new(),
            text: None,
            rank: None,
            percent: false,
            bottom: false,
            above_average: true,
            equal_average: false,
            std_dev: None,
            time_period: None,
            color_scale: None,
            data_bar: None,
            icon_set: None,
            extension_id: None,
        }
    }

    fn rgb(hex: &str) -> calc_doc_model::StyleColor {
        calc_doc_model::StyleColor {
            rgb: Some(format!("FF{hex}")),
            ..Default::default()
        }
    }

    fn threshold(kind: &str, value: Option<&str>) -> crate::Threshold {
        crate::Threshold {
            kind: kind.to_owned(),
            value: value.map(str::to_owned),
            gte: true,
        }
    }

    /// Native-only: reads the package parts it wrote.
    #[test]
    fn a_look_is_ordinary_cell_formats_and_conditional_formats_and_survives_the_file() {
        let mut original = session();
        let mut cell_is = rule("cellIs", 1);
        cell_is.operator = Some("greaterThan".to_owned());
        cell_is.formulas = vec!["10".to_owned()];
        cell_is.stop_if_true = true;
        let mut text = rule("containsText", 2);
        text.operator = Some("containsText".to_owned());
        text.text = Some("a \"b\" & c".to_owned());
        text.formulas = vec!["NOT(ISERROR(SEARCH(\"a \"\"b\"\" & c\",H1)))".to_owned()];
        let mut top = rule("top10", 3);
        top.rank = Some(3);
        top.bottom = true;
        let mut average = rule("aboveAverage", 4);
        average.above_average = false;
        average.equal_average = true;
        let mut scale = rule("colorScale", 5);
        scale.color_scale = Some(crate::ColorScale {
            thresholds: vec![
                threshold("min", None),
                threshold("percentile", Some("50")),
                threshold("max", None),
            ],
            colors: vec![rgb("F8696B"), rgb("FFEB84"), rgb("63BE7B")],
        });
        let mut bar = rule("dataBar", 6);
        bar.data_bar = Some(crate::DataBar {
            thresholds: vec![threshold("min", None), threshold("max", None)],
            color: rgb("638EC6"),
            min_length: 0,
            max_length: 100,
            gradient: true,
            show_value: true,
        });
        let mut icons = rule("iconSet", 7);
        icons.icon_set = Some(crate::IconSet {
            name: "3Arrows".to_owned(),
            thresholds: vec![
                threshold("percent", Some("0")),
                threshold("percent", Some("33")),
                threshold("percent", Some("67")),
            ],
            reverse: true,
            show_value: true,
        });
        let dxf = SessionDxf {
            fill: Some("#ffc7ce".to_owned()),
            font_color: Some("#9c0006".to_owned()),
            bold: true,
            italic: true,
            underline: true,
            strike: true,
            number_format: Some("0.00\"x\"".to_owned()),
        };
        original.look = Some(SessionLook {
            row: 1,
            column: 8,
            rows: 3,
            columns: 2,
            format: Some(SessionFormat {
                font_family: "Consolas".to_owned(),
                font_size: 14,
                bold: true,
                italic: true,
                underline: true,
                strike: true,
                text_color: "#336699".to_owned(),
                fill: "#ffee99".to_owned(),
                horizontal: "center".to_owned(),
                wrap: true,
                border_top: true,
                border_bottom: false,
                border_left: true,
                border_right: true,
                border_color: "#112233".to_owned(),
            }),
            rules: vec![
                SessionRule {
                    rule: cell_is,
                    dxf: Some(dxf.clone()),
                },
                SessionRule {
                    rule: text,
                    dxf: Some(SessionDxf {
                        bold: true,
                        ..SessionDxf::default()
                    }),
                },
                SessionRule {
                    rule: top,
                    dxf: Some(dxf),
                },
                SessionRule {
                    rule: average,
                    dxf: None,
                },
                SessionRule {
                    rule: scale,
                    dxf: None,
                },
                SessionRule {
                    rule: bar,
                    dxf: None,
                },
                SessionRule {
                    rule: icons,
                    dxf: None,
                },
            ],
        });
        let bytes = write_session(&original).expect("written");
        let read = read_session(bytes.clone(), NAMESPACE).expect("read back");
        assert_eq!(read, original);
        // Ordinary parts: the formats are cell formats (`s`) on the cells of the area, the rules
        // are `cfRule` elements over the same range, and no custom XML holds them.
        let document =
            crate::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default()).expect("opens");
        let sheet = String::from_utf8(
            document
                .package()
                .read_part("xl/worksheets/sheet1.xml")
                .unwrap(),
        )
        .unwrap();
        assert!(
            sheet.contains("<conditionalFormatting sqref=\"H1:I3\""),
            "{sheet}"
        );
        assert!(sheet.contains("type=\"cellIs\""), "{sheet}");
        for cell in ["H1", "I1", "H2", "I2", "H3", "I3"] {
            assert!(
                sheet.contains(&format!("<c r=\"{cell}\" s=\"1\"")),
                "{cell}: {sheet}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_data_bar_without_a_gradient_is_refused_with_its_reason_not_dropped() {
        let mut original = session();
        let mut bar = rule("dataBar", 1);
        bar.data_bar = Some(crate::DataBar {
            thresholds: vec![threshold("min", None), threshold("max", None)],
            color: rgb("638EC6"),
            min_length: 0,
            max_length: 100,
            gradient: false,
            show_value: true,
        });
        original.look = Some(SessionLook {
            row: 1,
            column: 8,
            rows: 1,
            columns: 1,
            format: None,
            rules: vec![SessionRule {
                rule: bar,
                dxf: None,
            }],
        });
        let refusal = write_session(&original).expect_err("refused");
        assert!(refusal.to_string().contains("gradient"), "{refusal}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_1904_date_system_is_the_workbooks_own_setting_and_survives_the_file() {
        let mut original = session();
        original.date_1904 = true;
        let bytes = write_session(&original).expect("written");
        let read = read_session(bytes, NAMESPACE).expect("read back");
        assert!(read.date_1904);
        assert_eq!(read, original);
        original.date_1904 = false;
        assert!(
            !read_session(write_session(&original).unwrap(), NAMESPACE)
                .unwrap()
                .date_1904
        );
    }
}
