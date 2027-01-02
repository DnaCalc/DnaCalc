//! The file form of a formula a user authored: the text an `<f>` element holds, and whether Excel
//! stores the formula as a dynamic array. Both rules are measured on Excel 16.0 build 20430
//! (`tests/fixtures/d1/`: `measure-prefixes.ps1`, `measure-array-positions.ps1` and
//! `measure-file-form.ps1`, whose outputs the d1_file_form tests compare with this module).
//!
//! Text:
//! - a function Excel added after its 2007 file format is written with `_xlfn.` before its name,
//!   and the worksheet-only dynamic-array functions FILTER and SORT with `_xlfn._xlws.`;
//! - a LET or LAMBDA parameter is written with `_xlpm.` (at its declaration, at each use in its
//!   scope, and before a call of a LET-bound function whose name is no built-in function's); an
//!   optional LAMBDA parameter `[y]` as `_xlop.y`;
//! - the spilled-range operator `A1#` is written `_xlfn.ANCHORARRAY(A1)`, and the implicit
//!   intersection operator `@x` is written `_xlfn.SINGLE(x)`. An ordinary formula leaves it out at
//!   its top and at an operator's operand where `x` may be several values and is not in brackets,
//!   since it intersects there by itself: `=@Rng` is stored as `Rng`, but `=@(Rng*1)`, whose
//!   operator makes it an array formula, as `_xlfn.SINGLE((Rng*1))`, and `=@A1`, `=@SUM(Rng)` and
//!   `=@(Rng)` as ordinary formulas with `_xlfn.SINGLE` (Excel 16.0.20625, 2026-12-23,
//!   `excel-array-form-review.tsv`);
//! - a function named where a LAMBDA value is taken (`GROUPBY(A1:A3,B1:B3,SUM)`, `=SUM` alone) is
//!   written `_xleta.` before its name and no other prefix (`_xleta.STDEV.S`, `_xleta.CONCAT`),
//!   and is no array (dc-h9u, Excel 16.0.20527 through COM on 2026-10-30, 11 formulas entered
//!   through `Range.Formula2` and saved);
//! - a name that already carries a file prefix (`_xlfn.`, `_xlpm.`) is left as written;
//! - a reference to another workbook named by its file name, with or without its folder
//!   (`[Book2.xlsx]Sheet1!A1`, `'C:\Data\[Book2.xlsx]Sheet1'!A1`), is written by the number of
//!   the workbook's link to that file (`[1]Sheet1!A1`), as Excel 16.0.20527 stores a formula typed
//!   so (dc-ylr, 2026-10-30), when such a link exists ([`file_form_with_links`]); otherwise it is
//!   left as written.
//!
//! Dynamic array: Excel stores an entered formula as a dynamic-array formula when the formula
//! could give more than one value: when its value is a multi-cell reference or an array (a range,
//! a union or intersection, an array constant, a spilled range, a name that is not a constant), or
//! when such an operand meets an operator, a function argument that takes a single value (the
//! measured positions), or a function that returns an array whatever its arguments (SEQUENCE,
//! FILTER, INDIRECT, OFFSET with a height or width, ...; the measured base calls). INDEX with a
//! row or column number of 0 and a call of a LAMBDA are dynamic too. A function Excel does not
//! know is stored as a dynamic array (measured on unknown names).

use calc_doc_model::value::SheetId;
use calc_doc_model::{DefinedName, FormulaText, ModelRoot, NameScope};
pub use calc_fml::array_form::FileFormError;
use calc_fml::array_form::{Question, intersection_edits, walk};
use calc_fml::syntax::parse_formula;

/// A formula in file form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileForm {
    /// The text an `<f>` element holds.
    pub text: Vec<u16>,
    /// Whether Excel stores the formula as a dynamic-array formula.
    pub dynamic: bool,
}

/// The file form of `formula`, which a user authored: its text with the prefixes Excel writes,
/// and whether Excel stores it as a dynamic array. `names` are the workbook's defined names,
/// which tell a constant name from one that may hold several values; which sheet a name belongs to is not looked at, so a
/// formula of a workbook takes [`file_form_on_sheet`].
pub fn file_form(formula: &FormulaText, names: &[DefinedName]) -> Result<FileForm, FileFormError> {
    file_form_with_links(formula, names, &[])
}

/// [`file_form`] in a workbook with links to other workbooks, `links` giving each link's number
/// and the file name of the book it targets (dc-ylr): a reference naming such a book by file name
/// is written by the link's number.
pub fn file_form_with_links(
    formula: &FormulaText,
    names: &[DefinedName],
    links: &[(u32, String)],
) -> Result<FileForm, FileFormError> {
    file_form_with_lookup(
        formula,
        &|_, text| {
            names
                .iter()
                .find(|name| calc_doc_model::value::defined_names_equal(&name.name, text))
                .map(|name| name.formula.as_str())
        },
        links,
    )
}

fn names_from<'d>(model: &'d ModelRoot, sheet: SheetId) -> impl Fn(Option<&str>, &str) -> Option<&'d str> {
    move |qualifier, text| name_meant(model, Some(sheet), qualifier, text, |_, _| None)
}

/// The formula of the name that `text` means in a formula on `sheet`, `None` for a formula of the workbook: the sheet's own
/// before the workbook's. After a sheet's name (`Sheet2!Rate`) it is that sheet's own before the workbook's, after `[0]!` the workbook's first. The names of
/// another workbook are not known. `changed` answers first, for names that an edit under way makes, changes or, with
/// `Some(None)`, deletes.
pub fn name_meant<'d>(
    model: &'d ModelRoot,
    sheet: Option<SheetId>,
    qualifier: Option<&str>,
    text: &str,
    changed: impl Fn(NameScope, &str) -> Option<Option<&'d str>>,
) -> Option<&'d str> {
    let own = match qualifier {
        None => sheet,
        // The workbook itself (`[0]!Rate`): its own name comes first.
        Some("[0]") => sheet,
        Some(name) if name.contains('[') => return None,
        Some(name) => model
            .sheets()
            .iter()
            .find(|entry| calc_doc_model::value::workbook_names_equal(&entry.name().text().to_string_lossy(), name))
            .map(|entry| entry.id()),
    };
    let held = |scope| changed(scope, text).unwrap_or_else(|| {
        model.definitions().name_table().lookup(scope, text).map(|node| node.definition().formula.as_str())
    });
    let workbook = || held(NameScope::Workbook);
    let first = if qualifier == Some("[0]") { workbook() } else { None };
    first.or_else(|| own.and_then(|sheet| held(NameScope::Sheet(sheet)))).or_else(workbook)
}

/// [`file_form`] of a formula on `sheet` of `model`, with the names it means there and the workbook's links.
pub fn file_form_on_sheet(formula: &FormulaText, model: &ModelRoot, sheet: SheetId) -> Result<FileForm, FileFormError> {
    file_form_with_lookup(formula, &names_from(model, sheet), &model.definitions().external_file_names())
}

/// [`file_form_on_sheet`] of a formula the model holds, for the save. One entered in this session took its file
/// form then, so a bare name in it that is a function's too (`Rate`, once the name is deleted) is that name and no
/// function's value (dc-v3ikr.10).
pub(super) fn held_file_form(
    formula: &FormulaText,
    model: &ModelRoot,
    sheet: SheetId,
) -> Result<FileForm, FileFormError> {
    let mut form = walked_file_form(
        formula,
        &names_from(model, sheet),
        &model.definitions().external_file_names(),
        if formula.is_form_explicit() { Question::Held } else { Question::Stored },
    )?;
    // Excel saves a range over every row as its columns (engine case other-copyedge-opened).
    let lines = String::from_utf16(&form.text).ok().and_then(|text| calc_fml::reference::whole_lines(&format!("={text}")));
    if let Some(lines) = lines {
        form.text = lines[1..].encode_utf16().collect();
    }
    Ok(form)
}

/// The same file-form walk with a caller's scoped name lookup. This lets authored
/// snapshots and pending batches use the canonical name table without flattening it.
/// The first callback argument is an explicit sheet qualifier, or `None` for the caller's scope.
pub fn file_form_with_lookup<'d>(
    formula: &FormulaText,
    name_formula: &dyn Fn(Option<&str>, &str) -> Option<&'d str>,
    links: &[(u32, String)],
) -> Result<FileForm, FileFormError> {
    walked_file_form(formula, name_formula, links, Question::Stored)
}

fn walked_file_form<'d>(
    formula: &FormulaText,
    name_formula: &dyn Fn(Option<&str>, &str) -> Option<&'d str>,
    links: &[(u32, String)],
    question: Question,
) -> Result<FileForm, FileFormError> {
    let links: Vec<(u32, String)> = links
        .iter()
        .map(|(number, name)| (*number, name.to_uppercase()))
        .collect();
    let units = formula.text().utf16_code_units();
    let text = String::from_utf16(units).map_err(|_| FileFormError::Unreadable)?;
    let source = format!("={text}");
    let tree = parse_formula(&source);
    if !tree.diagnostics().is_empty() {
        return Err(FileFormError::Unreadable);
    }
    let Some(expression) = tree.expression() else {
        return Err(FileFormError::Unreadable);
    };
    let walked = walk(expression, question, name_formula, &links)?;
    let dynamic = walked.inside || walked.several;
    // An ordinary formula intersects by itself where an implied `@` stands. An array formula does not,
    // so there it is written.
    let array = if formula.is_form_explicit() {
        formula.form() == calc_doc_model::FormulaForm::Dynamic
    } else {
        dynamic
    };
    let mut edits = walked.edits;
    for (at, end) in walked.implied {
        if array {
            edits.extend(intersection_edits(at, end));
        } else {
            edits.push((at.start, at.end(), String::new()));
        }
    }
    // Apply the edits to the source's UTF-16 code units, then drop the leading `=`.
    let source_units: Vec<u16> = source.encode_utf16().collect();
    edits.sort_by_key(|(start, end, _)| (*start, *end));
    let mut out = Vec::with_capacity(source_units.len() + 16);
    let mut at = 0;
    for (start, end, replacement) in edits {
        if start < at {
            continue;
        }
        out.extend_from_slice(&source_units[at..start]);
        out.extend(replacement.encode_utf16());
        at = end;
    }
    out.extend_from_slice(&source_units[at..]);
    out.remove(0);
    Ok(FileForm {
        text: out,
        dynamic,
    })
}
