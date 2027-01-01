//! Excel's information functions of the macro language (GET.CELL, GET.DOCUMENT, GET.WORKBOOK, GET.WORKSPACE and the
//! others), as `Excel12(xlfGetCell, ...)` answers them: one set of answers for an add-in's worksheet functions, its
//! commands, and formulas in defined names, on every platform (dc-9x1fr). Microsoft's macro function reference says
//! which items there are; the values of items marked "GetInfoSample.xls" were saved by Excel 16.0 in the workbook of
//! Excel-DNA's GetInfoFunctions sample. An item that this host cannot answer truly is a refusal that names its owner.
//!
//! Answers about the program and its files are those of Excel for Windows, which this host matches everywhere, except
//! for paths: a path is the workbook's own, with the separators it has.

use super::*;
use crate::HostState;
use calc_func::UserView;
use calc_value::CalcArray;
use calc_xll_values as xlf;

mod cell;
mod drawing;
mod in_names;
mod names;
mod pivot;
mod program;
mod sheet;
mod snapshot;

pub(crate) use in_names::add_macro_functions;
pub(crate) use program::ProgramView;
use program::WindowView;
pub(crate) use snapshot::Snapshot;

/// The owner of the C API's host reach, which every refusal here names.
const OWNER: &str = "dc-9x1fr";

/// Why an item has no value.
pub(crate) enum Missing {
    /// Excel's own answer is this error.
    Error(WorksheetErrorCode),
    /// The host does not know Excel's answer.
    NotModelled(String),
}

impl From<AutoError> for Missing {
    fn from(why: AutoError) -> Self {
        Missing::NotModelled(why.description())
    }
}

type Answer = Result<CalcValue, Missing>;

const NOT_AVAILABLE: Missing = Missing::Error(WorksheetErrorCode::NA);
const NO_SUCH_ITEM: Missing = Missing::Error(WorksheetErrorCode::Value);

fn unmodelled(what: impl std::fmt::Display) -> Missing {
    Missing::NotModelled(format!("{OWNER}: {what} is not modelled"))
}

fn text(value: &str) -> CalcValue {
    CalcValue::text(calc_value::ExcelText::from_interop_assignment(value))
}

fn number(value: impl Into<f64>) -> CalcValue {
    CalcValue::number(value.into())
}

/// A horizontal array; an empty one is #N/A, as Excel answers a list without entries.
fn across(values: impl IntoIterator<Item = CalcValue>) -> Answer {
    let row: Vec<_> = values.into_iter().collect();
    if row.is_empty() {
        return Err(NOT_AVAILABLE);
    }
    CalcArray::from_rows(vec![row]).map(CalcValue::array).ok_or(NOT_AVAILABLE)
}

/// A question of our own, which no add-in can ask: GET.FORMULA without the `@` that `Range.Formula` does not have either.
pub(crate) const ORDINARY_FORMULA: i32 = -xlf::XLF_GET_FORMULA;

/// What an information function is asked about and by whom.
pub(crate) struct Asking<'a> {
    pub(crate) host: &'a HostState,
    /// For a defined name, the sheet of the formula that uses it: Excel 16.0.20625 answers GET.DOCUMENT(1) with that
    /// sheet there, and with the active one in an add-in's function.
    pub(crate) home: Option<SheetId>,
    /// The sheet and cells a person has active.
    pub(crate) view: Option<UserView>,
    pub(crate) program: &'a ProgramView,
    /// The areas of arrays that `host` does not know, because it was taken from a calculation.
    pub(crate) spills: &'a [GridArea],
    /// The value a cell shows. In a formula this is the reader that records what the formula depends on.
    pub(crate) read: &'a mut dyn FnMut(CellKey) -> Result<CalcValue, String>,
}

/// The answer of the information function with the C API number `function`. `Err` has the status an add-in gets.
pub(crate) fn answer(asking: &mut Asking<'_>, function: i32, operands: &[CalcValue]) -> Result<CalcValue, (i32, String)> {
    let most = match function {
        xlf::XLF_GET_WORKSPACE | xlf::XLF_GET_FORMULA => 1,
        xlf::XLF_GET_OBJECT | xlf::XLF_FORMULA_CONVERT => 5,
        xlf::XLF_GET_LINK_INFO | xlf::XLF_GET_BAR => 4,
        xlf::XLF_GET_NOTE | xlf::XLF_GET_DEF | xlf::XLF_NAMES | xlf::XLF_GET_CHART_ITEM | xlf::XLF_GET_PIVOT_FIELD | xlf::XLF_GET_TOOL => 3,
        xlf::XLF_GET_PIVOT_ITEM => 4,
        _ => 2,
    };
    let least = match function {
        xlf::XLF_GET_NOTE | xlf::XLF_NAMES | xlf::XLF_DOCUMENTS | xlf::XLF_WINDOWS | xlf::XLF_LINKS | xlf::XLF_GET_BAR => 0,
        xlf::XLF_FORMULA_CONVERT => 2,
        _ => 1,
    };
    if !(least..=most).contains(&operands.len()) {
        return Err((xlf::INVALID_COUNT, format!("{OWNER}: this function takes {least} to {most} arguments")));
    }
    // The functions whose first argument is the number of an item answer an array of numbers with an array.
    let by_item = matches!(
        function,
        xlf::XLF_GET_CELL | xlf::XLF_GET_DOCUMENT | xlf::XLF_GET_WORKBOOK | xlf::XLF_GET_WORKSPACE | xlf::XLF_GET_WINDOW
            | xlf::XLF_GET_OBJECT | xlf::XLF_GET_PIVOT_TABLE | xlf::XLF_GET_PIVOT_FIELD | xlf::XLF_GET_PIVOT_ITEM
    );
    let answered = if by_item {
        let rest = &operands[1..];
        asking.value_of(&operands[0]).and_then(|which| match which.core_ref() {
            CoreRef::Array(items) => {
                let shape = items.shape();
                let mut rows = Vec::new();
                for row in 0..shape.rows {
                    let mut line = Vec::new();
                    for column in 0..shape.cols {
                        let item = items.get(row, column).cloned().unwrap_or_else(CalcValue::empty);
                        let own = match asking.item(function, &item, rest) {
                            Err(Missing::Error(code)) => CalcValue::error(code),
                            own => first_of(own?),
                        };
                        line.push(own);
                    }
                    rows.push(line);
                }
                CalcArray::from_rows(rows).map(CalcValue::array).ok_or(NO_SUCH_ITEM)
            }
            _ => asking.item(function, &which, rest),
        })
    } else {
        match function {
            xlf::XLF_TEXTREF => asking.text_ref(operands),
            xlf::XLF_GET_FORMULA => asking.get_formula(&operands[0]),
            ORDINARY_FORMULA => asking.get_ordinary_formula(&operands[0]),
            xlf::XLF_FORMULA_CONVERT => asking.formula_convert(operands),
            xlf::XLF_GET_NOTE => asking.get_note(operands),
            xlf::XLF_GET_NAME => asking.get_name(operands),
            xlf::XLF_GET_DEF => asking.get_def(operands),
            xlf::XLF_NAMES => asking.names(operands),
            xlf::XLF_LINKS => asking.links(operands),
            xlf::XLF_GET_LINK_INFO => asking.get_link_info(operands),
            xlf::XLF_DOCUMENTS => asking.documents(operands),
            xlf::XLF_WINDOWS => asking.windows(operands),
            xlf::XLF_GET_BAR | xlf::XLF_GET_TOOL | xlf::XLF_GET_TOOLBAR => Err(unmodelled("the menus and toolbars of Excel 95")),
            xlf::XLF_GET_CHART_ITEM => Err(unmodelled("GET.CHART.ITEM, the place of a chart's parts in points")),
            xlf::XLF_GET_MOVIE => Err(unmodelled("GET.MOVIE of a movie on a sheet")),
            _ => Err(unmodelled(format!("C API function {function}"))),
        }
    };
    match answered {
        Ok(value) => Ok(value),
        Err(Missing::Error(code)) => Ok(CalcValue::error(code)),
        Err(Missing::NotModelled(why)) => Err((xlf::FAILED, why)),
    }
}

/// One value of an answer that is a list: its first, as an array of items keeps one of each.
fn first_of(value: CalcValue) -> CalcValue {
    match value.core_ref() {
        CoreRef::Array(array) => array.get(0, 0).cloned().unwrap_or_else(CalcValue::empty),
        _ => value,
    }
}

impl Asking<'_> {
    fn item(&mut self, function: i32, which: &CalcValue, rest: &[CalcValue]) -> Answer {
        if let CoreRef::Error(code) = which.core_ref() {
            return Err(Missing::Error(code));
        }
        let item = whole(which).ok_or(NO_SUCH_ITEM)?;
        match function {
            xlf::XLF_GET_CELL => self.get_cell(item, rest.first()),
            xlf::XLF_GET_DOCUMENT => self.get_document(item, rest.first()),
            xlf::XLF_GET_WORKBOOK => self.get_workbook(item, rest.first()),
            xlf::XLF_GET_WORKSPACE => self.get_workspace(item),
            xlf::XLF_GET_WINDOW => self.get_window(item, rest.first()),
            xlf::XLF_GET_OBJECT => self.get_object(item, rest),
            xlf::XLF_GET_PIVOT_TABLE => self.get_pivot_table(item, rest.first()),
            xlf::XLF_GET_PIVOT_FIELD => self.get_pivot_field(item, rest),
            _ => self.get_pivot_item(item, rest),
        }
    }

    /// An operand's value: a reference is read, one cell as a value and more as an array.
    fn value_of(&mut self, operand: &CalcValue) -> Answer {
        let Some(reference) = operand.as_reference() else { return Ok(operand.clone()) };
        let [area] = reference.areas() else { return Err(NO_SUCH_ITEM) };
        if area.cell_count() > 1024 {
            return Err(NO_SUCH_ITEM);
        }
        let (first, last) = (area.first(), area.last());
        let mut rows = Vec::new();
        for row in first.row()..=last.row() {
            let mut line = Vec::new();
            for column in first.column()..=last.column() {
                let at = CellKey::new(area.sheet(), row, column).map_err(|_| NO_SUCH_ITEM)?;
                line.push((self.read)(at).map_err(Missing::NotModelled)?);
            }
            rows.push(line);
        }
        if let [line] = rows.as_mut_slice() && line.len() == 1 {
            return Ok(line.remove(0));
        }
        CalcArray::from_rows(rows).map(CalcValue::array).ok_or(NO_SUCH_ITEM)
    }

    /// A text operand. `None` when it is left out or empty.
    fn text_of(&mut self, operand: Option<&CalcValue>) -> Result<Option<String>, Missing> {
        let Some(operand) = operand.filter(|operand| !operand.is_missing() && !operand.is_empty()) else { return Ok(None) };
        let value = self.value_of(operand)?;
        Ok(match value.core_ref() {
            CoreRef::Text(text) => Some(text.to_string_lossy()).filter(|text| !text.is_empty()),
            CoreRef::Number(number) => Some(formula::edited_digits(number)),
            CoreRef::Error(code) => return Err(Missing::Error(code)),
            CoreRef::Empty => None,
            _ => return Err(NO_SUCH_ITEM),
        })
    }

    /// A number operand. `None` when it is left out.
    fn count_of(&mut self, operand: Option<&CalcValue>) -> Result<Option<i64>, Missing> {
        let Some(operand) = operand.filter(|operand| !operand.is_missing() && !operand.is_empty()) else { return Ok(None) };
        let value = self.value_of(operand)?;
        whole(&value).map(Some).ok_or(NO_SUCH_ITEM)
    }

    /// The rectangle of the cells a sheet uses.
    fn used(&self, sheet: SheetId) -> Option<GridArea> {
        let spills = self.spills.iter().filter(|area| area.sheet() == sheet).copied();
        self.host.used_extent(sheet).into_iter().chain(spills).reduce(|one, other| {
            let (top, left) = (one.first().row().min(other.first().row()), one.first().column().min(other.first().column()));
            let (bottom, right) = (one.last().row().max(other.last().row()), one.last().column().max(other.last().column()));
            let corner = |row, column| CellKey::new(sheet, row, column).expect("a corner of two areas is on their sheet");
            GridArea::new(corner(top, left), corner(bottom, right)).expect("both corners are on the sheet")
        })
    }

    /// The active cell.
    fn active_cell(&self) -> Result<CellKey, Missing> {
        self.view.as_ref().map(|view| view.selection).ok_or_else(|| unmodelled("the active cell of a workbook without a view"))
    }

    fn active_sheet(&self) -> Result<SheetId, Missing> {
        let first = || self.host.sheets().first().map(|sheet| sheet.id());
        self.view.as_ref().map(|view| view.active_sheet).or_else(first).ok_or(NOT_AVAILABLE)
    }

    /// The sheet that is meant when none is named.
    fn current_sheet(&self) -> Result<SheetId, Missing> {
        self.home.map_or_else(|| self.active_sheet(), Ok)
    }

    /// The first cell of a reference operand, which may also be the text of a reference; the active cell when it is left
    /// out.
    fn cell_of(&mut self, operand: Option<&CalcValue>) -> Result<CellKey, Missing> {
        let Some(operand) = operand.filter(|operand| !operand.is_missing()) else { return self.active_cell() };
        let area = match operand.as_reference() {
            Some(reference) => *reference.areas().first().ok_or(NO_SUCH_ITEM)?,
            None => self.area_named(operand.as_text().ok_or(NO_SUCH_ITEM)?.to_string_lossy().as_str())?,
        };
        if self.host.model().sheet_by_id(area.sheet()).is_none() {
            return Err(unmodelled("a cell of another workbook"));
        }
        Ok(area.first())
    }

    /// A reference's text without the name of this workbook in front of its sheet, which `[Book]Sheet!R1C1` has.
    fn in_this_book(&self, reference: &str) -> Result<String, Missing> {
        let Some((home, cells)) = reference.rsplit_once('!') else { return Ok(reference.to_owned()) };
        let home = home.trim_matches('\'').replace("''", "'");
        let Some((book, sheet)) = home.strip_prefix('[').and_then(|own| own.split_once(']')) else {
            // `!R1C1` is on the active sheet.
            return Ok(if home.is_empty() { cells.to_owned() } else { reference.to_owned() });
        };
        if !calc_value::workbook_names_equal(book, &self.book_text()) {
            return Err(if self.program.open_book(book) { unmodelled("a cell of another open workbook") } else { Missing::Error(WorksheetErrorCode::Ref) });
        }
        Ok(format!("{}!{cells}", calc_fml::reference::format_sheet_qualifier(sheet)))
    }

    /// The area that the text of a reference in the R1C1 form means, as the macro language takes it.
    fn area_named(&self, reference: &str) -> Result<GridArea, Missing> {
        let reference = &self.in_this_book(reference)?;
        let first = CellKey::new(self.current_sheet()?, 1, 1).map_err(|_| NO_SUCH_ITEM)?;
        let base = self.active_cell().ok().filter(|_| self.home.is_none()).unwrap_or(first);
        let body = calc_engine::convert_formula_notation(
            self.host.model(), reference, base, calc_fml::reference::ReferenceNotation::R1C1, calc_fml::reference::ReferenceNotation::A1,
        ).ok_or(NO_SUCH_ITEM)?;
        self.area_in_a1(&body)
    }

    fn area_in_a1(&self, reference: &str) -> Result<GridArea, Missing> {
        let reference = &self.in_this_book(reference)?;
        let base = CellKey::new(self.current_sheet()?, 1, 1).map_err(|_| NO_SUCH_ITEM)?;
        match self.host.resolve_reference_text(base, reference) {
            crate::ReferenceTarget::Area(area) => Ok(area),
            _ => Err(NO_SUCH_ITEM),
        }
    }

    /// TEXTREF: the reference that a text means, in the R1C1 form unless the second operand is TRUE.
    fn text_ref(&mut self, operands: &[CalcValue]) -> Answer {
        let reference = self.text_of(operands.first())?.ok_or(NO_SUCH_ITEM)?;
        let a1 = match operands.get(1).filter(|own| !own.is_missing()) {
            Some(style) => self.value_of(style)?.as_number().map_or(style.as_logical() == Some(true), |number| number != 0.),
            None => false,
        };
        let area = if a1 { self.area_in_a1(&reference)? } else { self.area_named(&reference)? };
        Ok(CalcValue::reference(ReferenceLike::from_areas(vec![area]).map_err(|_| NO_SUCH_ITEM)?))
    }

    fn sheet_text(&self, sheet: SheetId) -> Result<String, Missing> {
        self.host.model().sheet_by_id(sheet).map(|sheet| sheet.name().text().to_string_lossy()).ok_or(NOT_AVAILABLE)
    }

    /// The workbook's file name, or its name while it has none (`Book1`).
    fn book_text(&self) -> String {
        self.host.file.as_ref().map_or_else(|| self.program.book.clone(), |file| file.name.clone())
    }

    /// `[Book]Sheet`.
    fn sheet_in_book(&self, sheet: SheetId) -> Result<String, Missing> {
        Ok(format!("[{}]{}", self.book_text(), self.sheet_text(sheet)?))
    }

    /// `[Book]Sheet`, or the book's name alone where its one sheet bears the same name without the extension, as in
    /// the files of Excel 4.
    fn sheet_or_book(&self, sheet: SheetId) -> Result<String, Missing> {
        let (book, name) = (self.book_text(), self.sheet_text(sheet)?);
        let stem = book.rsplit_once('.').map_or(book.as_str(), |(stem, _)| stem);
        Ok(if self.host.sheets().len() == 1 && calc_value::workbook_names_equal(stem, &name) { book } else { format!("[{book}]{name}") })
    }

    /// The sheet that a name means: `Sheet1`, `[Book]Sheet1`, or the workbook's own name for its active sheet.
    /// Whether it named the workbook is the second value.
    fn sheet_of(&mut self, operand: Option<&CalcValue>) -> Result<(SheetId, bool), Missing> {
        let Some(name) = self.text_of(operand)? else { return Ok((self.current_sheet()?, false)) };
        let book = self.book_text();
        if calc_value::workbook_names_equal(&name, &book) {
            return Ok((self.active_sheet()?, true));
        }
        let sheet = match name.strip_prefix('[').and_then(|name| name.split_once(']')) {
            Some((named, _)) if !calc_value::workbook_names_equal(named, &book) => {
                return Err(if self.program.open_book(named) { unmodelled("a sheet of another open workbook") } else { NOT_AVAILABLE });
            }
            Some((_, "")) => return Ok((self.active_sheet()?, true)),
            Some((_, sheet)) => sheet,
            None => &name,
        };
        let sheets = self.host.sheets().iter();
        if let Some(found) = sheets.map(|sheet| (sheet.id(), sheet.name().text().to_string_lossy())).find(|(_, own)| calc_value::workbook_names_equal(own, sheet)) {
            return Ok((found.0, false));
        }
        Err(if self.program.open_book(&name) { unmodelled("another open workbook") } else { NOT_AVAILABLE })
    }

    /// Whether the operand names this workbook, or is left out. Another open one is a refusal, and no open one #N/A.
    fn this_book(&mut self, operand: Option<&CalcValue>) -> Result<(), Missing> {
        self.sheet_of(operand).map(|_| ())
    }

    fn position(&self, at: CellKey) -> String {
        if self.program.r1c1 {
            format!("R{}C{}", at.row(), at.column())
        } else {
            format!("${}${}", calc_fml::reference::column_letters(at.column()), at.row())
        }
    }
}

/// A whole number, as Excel takes the number of an item: cut to it, also from a text or a logical value.
fn whole(value: &CalcValue) -> Option<i64> {
    let number = match value.core_ref() {
        CoreRef::Number(number) => number,
        CoreRef::Logical(on) => f64::from(u8::from(on)),
        CoreRef::Text(text) => text.to_string_lossy().trim().parse().ok()?,
        _ => return None,
    };
    (number.is_finite() && number.abs() < 1e9).then_some(number.trunc() as i64)
}

/// The text of an area as the macro language's functions give it, `R1C1:R3C2`.
fn r1c1(area: GridArea) -> String {
    let corner = |at: CellKey| format!("R{}C{}", at.row(), at.column());
    if area.cell_count() == 1 { corner(area.first()) } else { format!("{}:{}", corner(area.first()), corner(area.last())) }
}

/// The text of an area in the A1 form, `$A$1:$C$3`.
fn a1(area: GridArea) -> String {
    let corner = |at: CellKey| format!("${}${}", calc_fml::reference::column_letters(at.column()), at.row());
    if area.cell_count() == 1 { corner(area.first()) } else { format!("{}:{}", corner(area.first()), corner(area.last())) }
}

/// Whether `name` fits `pattern`, where `*` stands for any characters and `?` for one.
fn fits(name: &str, pattern: Option<&str>) -> bool {
    let Some(pattern) = pattern else { return true };
    fn from(name: &[char], pattern: &[char]) -> bool {
        match pattern.split_first() {
            None => name.is_empty(),
            Some(('*', rest)) => (0..=name.len()).any(|skip| from(&name[skip..], rest)),
            Some(('?', rest)) => name.split_first().is_some_and(|(_, name)| from(name, rest)),
            Some((own, rest)) => name.split_first().is_some_and(|(first, name)| first == own && from(name, rest)),
        }
    }
    let folded = |text: &str| text.to_lowercase().chars().collect::<Vec<_>>();
    from(&folded(name), &folded(pattern))
}
