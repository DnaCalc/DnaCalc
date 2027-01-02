//! Table commands author cells and table definitions in the same workbook transaction.
use crate::{CellEdit, CellInput, CellText, FormulaText, HostState};
use calc_doc_model::{AutoFilter, Table, TableStyle};
use calc_value::{CellKey, ExcelText, GridArea, fold_workbook_name};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug, PartialEq, Eq)]
/// An authored table change applied with its worksheet cell edits.
pub enum TableChange {
    /// Create a table over an existing range.
    Create {
        /// Worksheet range for the new table.
        area: GridArea,
        /// Name of the new table.
        name: String,
    },
    /// Create a table over `area` whose first row is a header row the caller inserts in the same
    /// transaction: its headers are Excel's blank-header names (Column1, Column2, ...).
    CreateInsertedHeaders {
        /// Worksheet range for the new table, header row included.
        area: GridArea,
        /// Name of the new table.
        name: String,
    },
    /// Change the extent of an existing table.
    Resize {
        /// Package part name identifying the existing table.
        part: String,
        /// New worksheet range for the table.
        area: GridArea,
    },
    /// Insert columns, shifting cells to their right within the table's rows.
    InsertColumn {
        /// Package part name identifying the existing table.
        part: String,
        /// The columns of cells spanning the table's rows.
        cells: GridArea,
    },
    /// Delete columns, shifting cells on their right leftward within the table's rows.
    DeleteColumn {
        /// Package part name identifying the existing table.
        part: String,
        /// The columns of cells spanning the table's rows.
        cells: GridArea,
    },
    /// Insert or delete data rows, shifting cells within the table's columns.
    ShiftRow {
        /// Package part name identifying the existing table.
        part: String,
        /// The worksheet rows across the table's columns.
        cells: GridArea,
        /// Insert the rows when true and delete them when false.
        insert: bool,
    },
    /// Change header, totals, and table style options.
    Options {
        /// Package part name identifying the existing table.
        part: String,
        /// Show the table header row.
        headers: bool,
        /// Show the table totals row.
        totals: bool,
        /// Table style name. An empty string clears the style name.
        style: String,
        /// Show banded rows.
        row_stripes: bool,
        /// Show banded columns.
        column_stripes: bool,
        /// Apply the style treatment for the first column.
        first_column: bool,
        /// Apply the style treatment for the last column.
        last_column: bool,
    },
    /// Set the calculation for one column in the totals row.
    Total {
        /// Package part name identifying the existing table.
        part: String,
        /// One-based worksheet column within the table.
        column: u32,
        /// Excel totals function keyword. An empty string clears the function.
        function: String,
    },
    /// Rename a table column.
    RenameColumn {
        /// Package part name identifying the existing table.
        part: String,
        /// One-based worksheet column within the table.
        column: u32,
        /// New header and structured-reference name for the column.
        name: String,
    },
    /// Set or clear the formula for a calculated column.
    CalculatedColumn {
        /// Package part name identifying the existing table.
        part: String,
        /// One-based worksheet column within the table.
        column: u32,
        /// Column formula with an optional leading equals sign. Use `None` to clear the definition.
        formula: Option<String>,
    },
    /// `ListObject.Name`: the table's new name, also in the formulas, names and rules that use the old one.
    Rename {
        /// Package part name identifying the existing table.
        part: String,
        /// New name of the existing table.
        name: String,
    },
    /// `ListObject.Comment`, `AlternativeText` and `Summary`: the texts about the table that no cell shows.
    Words {
        /// Package part name identifying the existing table.
        part: String,
        /// The comment of the table.
        comment: String,
        /// The title of its alternative text.
        title: String,
        /// The description of its alternative text.
        description: String,
    },
    /// Convert to Range, `ListObject.Unlist`: as [`TableChange::Unlist`], and the cells keep what the table's style
    /// gave them as formats of their own.
    Convert {
        /// Package part name identifying the existing table.
        part: String,
    },
    /// A `Value` put over a whole table range (dc-piw0.10 Q13): the table goes, the
    /// cells stay. Formulas, names and rules that use the table get its cells instead.
    Unlist {
        /// Package part name identifying the existing table.
        part: String,
    },
}
/// What Excel says when it refuses to insert or delete cells.
pub(crate) mod says {
    pub(crate) const MOVES_A_TABLE: &str = "This won't work because it would move cells in a table on your worksheet.";
    pub(crate) const FILTERED: &str = "Can't move cells in a filtered range or table.";
    pub(crate) const NO_DATA: &str = "The Header and Insert rows of a table with no data can't be deleted. Convert the table to a range if you want to delete these rows.";
    pub(crate) const TEARS_A_MERGE: &str = "We can't do that to a merged cell.";
    pub(crate) const OFF_THE_SHEET: &str = "Microsoft Excel can't insert new cells because it would push non-empty cells off the end of the worksheet. These non-empty cells might appear empty but have blank values, some formatting, or a formula. Delete enough rows or columns to make room for what you want to insert and then try again.";
    pub(crate) const PART_OF_A_PIVOT: &str = "We can't make this change for the selected cells because it will affect a PivotTable. Use the field list to change the report. If you are trying to insert or delete cells, move the PivotTable and try again.";

    /// A write, a clearing or an inserted row that meets only some cells of an array formula.
    pub(crate) const PART_OF_AN_ARRAY: &str = "You can't change part of an array.";

    /// A sort over merged cells (Microsoft's support page on sorting merged cells).
    pub(crate) const MERGED_SIZES: &str = "To do this, all the merged cells need to be the same size.";

    /// The sentence in `reason`, when Excel refuses with it too.
    pub(crate) fn found_in(reason: &str) -> Option<&'static str> {
        if reason.contains("would push cells that hold an input off the grid") {
            return Some(OFF_THE_SHEET);
        }
        if reason.contains("changes part of the array formula") {
            return Some(PART_OF_AN_ARRAY);
        }
        [MOVES_A_TABLE, FILTERED, NO_DATA, TEARS_A_MERGE, OFF_THE_SHEET, PART_OF_A_PIVOT, MERGED_SIZES].into_iter().find(|sentence| reason.contains(sentence))
    }
}

fn refusal(s: &str) -> String {
    format!("{s} (dc-971p); nothing changed")
}
pub(crate) fn cell_text(host: &HostState, at: CellKey) -> Result<String, String> {
    use crate::{ProjectedValue, ProjectionRequest};
    use calc_value::CoreRef;
    let page =
        crate::project(host, &ProjectionRequest { cells: vec![at] }).map_err(|e| e.to_string())?;
    let value = match page.cells().first().map(|c| c.value()) {
        Some(ProjectedValue::Empty) => return Ok(String::new()),
        // The value a file holds counts, as everywhere (dc-v3ikr.53).
        Some(value) => value.shown(),
        None => None,
    };
    let Some(value) = value.as_deref() else {
        return Err(refusal("Calculate header formulas before creating the table"));
    };
    if matches!(value.core_ref(), CoreRef::Number(_) | CoreRef::Text(_)) {
        let code = host
            .number_format(at)
            .ok_or_else(|| refusal("The header's number format is unavailable"))?;
        if let Some(profile) = host.options().locale.as_ref() {
            let system = if host.declared_date1904() {
                calc_func::locale::DateSystem::System1904
            } else {
                calc_func::locale::DateSystem::System1900
            };
            return calc_func::cell_text(profile, system, value, code)
                .map_err(|_| refusal("The header's number format cannot be rendered"));
        } else if !code.eq_ignore_ascii_case("General") {
            return Err(refusal("Formatted headers need the workbook's locale"));
        }
    }
    Ok(match value.core_ref() {
        CoreRef::Text(t) => t.to_string_lossy(),
        CoreRef::Number(n) => n.to_string(),
        CoreRef::Logical(b) => if b { "TRUE" } else { "FALSE" }.into(),
        CoreRef::Error(e) => e.excel_spelling().into(),
        CoreRef::Empty => String::new(),
        _ => return Err(refusal("Table headers need scalar values")),
    })
}
pub(crate) fn text(text: &str) -> CellInput {
    CellInput::Text(
        CellText::new(ExcelText::from_utf16_code_units(
            text.encode_utf16().collect(),
        ))
        .expect("bounded table text"),
    )
}
fn header_names(
    host: &HostState,
    area: GridArea,
    existing: &[Option<String>],
) -> Result<Vec<String>, String> {
    // Names are made in two passes, as Excel makes them (m7-names): headers with text first, a repeated
    // name taking the smallest number from 2 that is free; then each blank header, which is `Column` and
    // the smallest number from 1 that no other header has, in column order.
    // A column that has a name already, by its place in `area`, keeps it, unless a new column before it has that name
    // (Excel 16.0.20625, fixtures/tables/names.tsv).
    let mut used = BTreeSet::new();
    let mut names: Vec<Option<String>> = Vec::new();
    let held: BTreeSet<_> = existing.iter().flatten().map(|name| fold_workbook_name(name)).collect();
    if held.len() != existing.iter().flatten().count() {
        return Err(refusal("Existing table column names must be unique"));
    }
    for i in 0..area.column_count() {
        let name = if let Some(Some(name)) = existing.get(i as usize) {
            name.clone()
        } else {
            cell_text(
                host,
                CellKey::new(area.sheet(), area.first().row(), area.first().column() + i).unwrap(),
            )?
        };
        let name = name
            .chars()
            .scan(0, |n, c| {
                *n += c.len_utf16();
                (*n <= 255).then_some(c)
            })
            .collect::<String>();
        if name.trim().is_empty() {
            names.push(None);
            continue;
        }
        let original = name.clone();
        let mut name = name;
        let mut n = 2;
        while name != original && held.contains(&fold_workbook_name(&name)) || !used.insert(fold_workbook_name(&name)) {
            let suffix = n.to_string();
            let limit = 255 - suffix.len();
            let prefix = original
                .chars()
                .scan(0, |count, c| {
                    *count += c.len_utf16();
                    (*count <= limit).then_some(c)
                })
                .collect::<String>();
            name = format!("{prefix}{suffix}");
            n += 1;
        }
        names.push(Some(name));
    }
    let mut free = calc_doc_model::FreeColumnNames::new(names.iter().flatten());
    Ok(names.into_iter().map(|name| name.unwrap_or_else(|| free.take())).collect())
}
/// What tables do by themselves after an entry: Excel's AutoCorrect Options, AutoFormat As You Type. Both are on until
/// the person or a program turns them off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableTyping {
    /// Take in the rows and columns that are typed or pasted beside a table (`AutoCorrect.AutoExpandListRange`).
    pub grow: bool,
    /// Give a whole column the formula entered in one of its cells (`AutoCorrect.AutoFillFormulasInLists`).
    pub fill: bool,
}
impl Default for TableTyping {
    fn default() -> Self {
        Self { grow: true, fill: true }
    }
}

/// What `held`, one entry for each column of a table, gives the columns that stood at `places` in it; nothing for a
/// new column.
fn replaced<T, U>(places: &[Option<usize>], held: &[T], entry: impl Fn(&T) -> Option<U>) -> Vec<Option<U>> {
    places.iter().map(|place| held.get((*place)?).and_then(&entry)).collect()
}
fn quoted_column(name: &str) -> String {
    calc_fml::reference::quote_table_column(name)
}

fn formula_text(source: &str) -> Result<FormulaText, String> {
    FormulaText::with_form(
        ExcelText::from_utf16_code_units(source.encode_utf16().collect()),
        calc_doc_model::FormulaForm::Legacy,
    )
    .map_err(|_| refusal("Enter a column formula"))
}
fn column_index(table: &Table, column: u32) -> Result<usize, String> {
    column
        .checked_sub(table.area.first().column())
        .filter(|i| *i < table.area.column_count())
        .map(|i| i as usize)
        .ok_or_else(|| refusal("Choose a table column"))
}
/// The form of a calculated column's formulas, which the table's own text of the formula does not tell: that of the
/// first formula in the column's data cells.
fn column_form(host: &HostState, table: &Table, column: u32) -> calc_doc_model::FormulaForm {
    let rows = table.area.first().row() + table.header_rows..=table.area.last().row() - table.totals_rows;
    rows.filter_map(|row| CellKey::new(table.sheet, row, column).ok())
        .find_map(|at| match host.model().cell(at) {
            Some(CellInput::Formula(formula)) => Some(formula.form()),
            _ => None,
        })
        .unwrap_or(calc_doc_model::FormulaForm::Legacy)
}
fn calculated_input(
    host: &HostState,
    table: &Table,
    index: usize,
    row: u32,
) -> Result<CellInput, String> {
    ColumnRule::of(host, table, index)?.input(host, row)
}

/// The formula of a calculated column as it stands in the first data row. Finding it may read the whole column,
/// so whoever asks for many rows finds it once.
struct ColumnRule {
    first: CellKey,
    formula: FormulaText,
}

impl ColumnRule {
    fn of(host: &HostState, table: &Table, index: usize) -> Result<Self, String> {
        let source = table.column_formulas[index]
            .as_deref()
            .ok_or_else(|| refusal("This column has no formula rule"))?;
        let first = CellKey::new(
            table.sheet,
            table.area.first().row() + table.header_rows,
            table.area.first().column() + index as u32,
        )
        .unwrap();
        let formula = formula_text(source)?;
        let formula = FormulaText::with_form(formula.text().clone(), column_form(host, table, first.column()))
            .map_err(|_| refusal("Enter a column formula"))?;
        Ok(Self { first, formula })
    }

    /// What the column puts into its cell in `row`.
    fn input(&self, host: &HostState, row: u32) -> Result<CellInput, String> {
        let target = CellKey::new(self.first.sheet(), row, self.first.column()).unwrap();
        let formula = if self.first == target {
            self.formula.clone()
        } else {
            calc_engine::relocate_formula(host.model(), &self.formula, self.first, target)
                .ok_or_else(|| refusal("This calculated-column formula cannot be copied"))?
        };
        Ok(CellInput::Formula(formula))
    }
}
/// The cells that really go or come when `cells` are deleted from the table's data rows or inserted there: of all rows
/// the first stays, emptied. `None` where nothing moves.
pub(crate) fn shifted_rows(table: &Table, cells: GridArea, insert: bool) -> Option<GridArea> {
    let top = table.area.first().row() + table.header_rows;
    if insert || cells.first().row() != top || cells.last().row() != table.area.last().row() - table.totals_rows {
        return Some(cells);
    }
    let second = CellKey::new(table.sheet, top + 1, cells.first().column()).ok()?;
    (top < cells.last().row()).then(|| GridArea::new(second, cells.last()).unwrap())
}

/// The links of `row`, all of whose cells lose what they held, go; a note stays (Excel 16.0.20625, 25 December 2026).
fn links_leave(host: &HostState, edits: &mut Vec<CellEdit>, row: GridArea) {
    let sheet = row.sheet();
    let moved = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::ReviewLinks { sheet: on, links } if *on == sheet => Some(links.clone()),
        _ => None,
    });
    let mut links = moved.unwrap_or_else(|| host.sheet_review(sheet).links);
    let held = links.len();
    links.retain(|link| !(row.contains(link.area.first()) && row.contains(link.area.last())));
    if links.len() != held {
        edits.push(CellEdit::ReviewLinks { sheet, links });
    }
}

/// The edits that delete the data rows that the filter of the table `part` shows; the others stay hidden (Excel
/// 16.0.20625, 25 December 2026, table-rows.tsv). `None` when it hides none.
pub(crate) fn shown_rows_deleted(session: &crate::HostSession, part: &str) -> Option<Result<Vec<CellEdit>, String>> {
    let find = |host: &HostState| host.model().definitions().tables().iter().find(|table| table.part == part).cloned();
    let table = find(session.host())?;
    let filter = table.filter.clone().filter(|filter| !filter.columns.is_empty() && !filter.filtered_rows.is_empty())?;
    let data = table.area.first().row() + table.header_rows..=table.area.last().row() - table.totals_rows;
    // Runs of shown rows, the last first.
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for row in data.clone().filter(|row| !filter.filtered_rows.contains(row)) {
        match runs.last_mut() {
            Some((_, end)) if *end + 1 == row => *end = row,
            _ => runs.push((row, row)),
        }
    }
    let set_filter = |host: &HostState, change: &dyn Fn(&mut AutoFilter)| {
        let mut tables = host.model().definitions().tables().to_vec();
        if let Some(filter) = tables.iter_mut().find(|table| table.part == part).and_then(|table| table.filter.as_mut()) {
            change(filter);
        }
        CellEdit::Tables(tables)
    };
    let staged = |edits: &[CellEdit]| {
        let model = session.host().model().clone();
        let next = session.for_staged_edits(model).preview_edits(edits).map_err(|error| error.to_string())?;
        Ok::<_, String>(session.for_staged_edits(next))
    };
    let work = || {
        let mut edits = vec![set_filter(session.host(), &|filter| {
            filter.columns.clear();
            filter.filtered_rows.clear();
        })];
        for (first, last) in runs.iter().rev() {
            let now = staged(&edits)?;
            let cell = |row, column| CellKey::new(table.sheet, row, column).expect("a cell of the table");
            let cells = GridArea::new(cell(*first, table.area.first().column()), cell(*last, table.area.last().column())).expect("rows of the table");
            let change = TableChange::ShiftRow { part: part.to_owned(), cells, insert: false };
            let command = crate::WorkbookCommand::Table { revision: now.host().revision().get(), change };
            edits.extend(now.prepare_workbook_command(command).map_err(|error| error.to_string())?);
        }
        let now = staged(&edits)?;
        let left = filter.filtered_rows.len() as u32;
        edits.push(set_filter(now.host(), &|now| {
            now.columns.clone_from(&filter.columns);
            now.filtered_rows = (*data.start()..data.start() + left).collect();
        }));
        Ok(edits)
    };
    Some(work())
}

/// The first data row of `table` where `edit` deletes all its data rows, but not its header or total row.
fn lost_row(table: &Table, edit: calc_doc_model::AxisEdit) -> Option<u32> {
    let (top, bottom) = (table.area.first().row() + table.header_rows, table.area.last().row() - table.totals_rows);
    let deletes = edit.sheet() == table.sheet && edit.axis() == calc_doc_model::Axis::Rows && edit.change() == calc_doc_model::AxisChange::Delete;
    (deletes
        && table.header_rows + table.totals_rows > 0
        && edit.first() <= top
        && bottom <= edit.last()
        && (table.header_rows == 0 || edit.first() == top)
        && (table.totals_rows == 0 || edit.last() == bottom)).then_some(top)
}

/// `edits` that delete rows of a sheet and with them all data rows of tables: for each table one row stays, emptied
/// after the others are gone.
/// With the tables' parts. `None` where no table loses its rows.
pub(crate) fn keep_empty_rows(host: &HostState, edits: &[CellEdit]) -> Option<(Vec<CellEdit>, Vec<String>)> {
    let [CellEdit::Axis(edit)] = edits else { return None };
    let (stay, parts): (std::collections::BTreeSet<u32>, Vec<String>) = host.model().definitions().tables().iter()
        .filter_map(|table| Some((lost_row(table, *edit)?, table.part.clone()))).unzip();
    if stay.is_empty() {
        return None;
    }
    let mut kept = Vec::new();
    let mut last = edit.last();
    // From below, so that the rows above keep their numbers.
    for row in stay.iter().rev().copied().chain([edit.first() - 1]) {
        if row < last {
            kept.push(CellEdit::Axis(calc_doc_model::AxisEdit::new(edit.sheet(), edit.axis(), edit.change(), row + 1, last - row).ok()?));
        }
        last = row.saturating_sub(1);
    }
    // The rows that stay now follow one another from the first one deleted.
    for row in edit.first()..edit.first() + stay.len() as u32 {
        let end = |column| CellKey::new(edit.sheet(), row, column).ok();
        kept.push(CellEdit::Clear { area: GridArea::new(end(1)?, end(calc_value::MAX_COLUMNS)?).ok()? });
    }
    Some((kept, parts))
}

/// Whether what reads the tables of `parts` waits once [`keep_empty_rows`] has emptied their last rows. Excel was seen to
/// leave it waiting for a table of constants without a total row (16.0.20729, engine case list-rows-all-deleted), and to
/// calculate it for one that has a total row and formulas (16.0.20625, `table-changes`, "sheet rows 2 to 5 deleted").
pub(crate) fn emptied_row_waits(host: &HostState, parts: &[String], edit: calc_doc_model::AxisEdit) -> bool {
    let model = host.model();
    model.definitions().tables().iter().filter(|table| parts.contains(&table.part)).all(|table| {
        let (first, last) = (table.area.first().column(), table.area.last().column());
        let formula = |row, column| CellKey::new(table.sheet, row, column).is_ok_and(|at| crate::shown_formula(model, at).is_some());
        table.totals_rows == 0 && lost_row(table, edit).is_some_and(|row| !(first..=last).any(|column| formula(row, column)))
    })
}

/// The formulas that the calculated columns put into the row of a table without data rows once it is filled, except
/// where `entered` has something.
fn empty_row_filled(host: &HostState, table: &Table, entered: impl Fn(CellKey) -> bool) -> Result<Vec<CellEdit>, String> {
    let row = table.area.first().row() + table.header_rows;
    (0..table.columns.len()).filter(|index| table.column_formulas[*index].is_some())
        .map(|index| (index, CellKey::new(table.sheet, row, table.area.first().column() + index as u32).unwrap()))
        .filter(|(_, at)| !entered(*at))
        .map(|(index, at)| Ok(CellEdit::Set { at, input: calculated_input(host, table, index, row)? }))
        .collect()
}

/// The formulas, names, rules and charts that read all data rows of `table`, with its header or without, reach the
/// `count` rows that joined it at the end, or let go of those that left it when `count` is negative, and so do the column formulas of `grown` (Excel 16.0.20625, 25 December
/// 2026, table-follow.tsv: `SUM(B2:B5)` becomes `SUM(B2:B6)`, but not in `SUM(B3:B5)` or `SUM(B2:E5)`).
fn reach_joined_rows(host: &HostState, table: &Table, grown: &mut Table, count: i64, edits: &mut Vec<CellEdit>) {
    let cell = |row, column| CellKey::new(table.sheet, row, column).expect("a cell of the table");
    let data = GridArea::new(
        cell(table.area.first().row() + table.header_rows, table.area.first().column()),
        cell(table.area.last().row() - table.totals_rows, table.area.last().column()),
    );
    let Ok(data) = data else { return };
    let reach = |at, source: &str| calc_engine::reach_new_rows(host.model(), source, at, data, table.header_rows > 0, count);
    // Where the edits put a formula, the last of them says what it is.
    let mut written: BTreeMap<CellKey, FormulaText> = BTreeMap::new();
    for edit in edits.iter() {
        match edit {
            CellEdit::Set { at, input: CellInput::Formula(formula) } => {
                written.insert(*at, formula.clone());
            }
            CellEdit::Set { at, .. } => {
                written.remove(at);
            }
            _ => {}
        }
    }
    let model = host.model();
    let mut arrays = BTreeMap::new();
    let cleared = |at: CellKey| edits.iter().any(|edit| matches!(edit, CellEdit::Clear { area } if area.contains(at)));
    for sheet in model.sheets() {
        for (at, input) in model.sheet_cells(sheet.id()).into_iter().flatten() {
            if let CellInput::Formula(formula) = input
                && !written.contains_key(&at)
                && formula.text().to_string_lossy().contains(':')
                && !cleared(at)
            {
                // An array formula follows too (Excel 16.0.20729, engine case other-tablereach-legacy).
                if let Some(array) = model.definitions().array(at) {
                    arrays.insert(at, *array);
                }
                written.insert(at, formula.clone());
            }
        }
    }
    for (at, formula) in written {
        let next = reach(at, &formula.text().to_string_lossy());
        let next = next.and_then(|text| FormulaText::with_form(calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect()), formula.form()).ok());
        if let Some(formula) = next {
            edits.push(match arrays.get(&at) {
                Some(array) => CellEdit::SetArray { array: *array, formula },
                None => CellEdit::Set { at, input: CellInput::Formula(formula) },
            });
        }
    }
    for (index, source) in grown.column_formulas.iter_mut().enumerate() {
        let at = cell(data.first().row(), data.first().column() + index as u32);
        if let Some(next) = source.as_deref().and_then(|source| reach(at, source)) {
            *source = Some(next);
        }
    }
    reach_in_definitions(host, table.sheet, &reach, edits);
}

/// Puts what `reach` makes of them in place of the names, the rules and the ranges of charts.
fn reach_in_definitions(host: &HostState, on: crate::value::SheetId, reach: &dyn Fn(CellKey, &str) -> Option<String>, edits: &mut Vec<CellEdit>) {
    let definitions = host.model().definitions();
    let mut made = Vec::new();
    // Where the edits put a rule, a name or a chart already, the last of them says what it is.
    let held = |sheet| {
        let conditions = edits.iter().rev().find_map(|edit| match edit {
            CellEdit::ConditionalRules { sheet: own, rules } if *own == sheet => Some(rules.as_slice()),
            _ => None,
        });
        let validations = edits.iter().rev().find_map(|edit| match edit {
            CellEdit::Validations { sheet: own, rules } if *own == sheet => Some(rules.as_slice()),
            _ => None,
        });
        (conditions.unwrap_or(definitions.conditional_rules(sheet)).to_vec(), validations.unwrap_or(definitions.validations(sheet)).to_vec())
    };
    let follow = |at: Option<CellKey>, sources: &mut dyn Iterator<Item = &mut String>| {
        let mut changed = false;
        for source in sources {
            if let Some(next) = at.and_then(|at| reach(at, source)) {
                changed = true;
                *source = next;
            }
        }
        changed
    };
    for sheet in host.sheets().iter().map(|sheet| sheet.id()) {
        let (mut conditions, mut validations) = held(sheet);
        let mut changed = false;
        for rule in &mut conditions {
            changed |= follow(rule.origin(), &mut rule.formulas.iter_mut().chain(&mut rule.threshold_formulas));
        }
        if changed {
            made.push(CellEdit::ConditionalRules { sheet, rules: conditions });
        }
        let mut changed = false;
        for rule in &mut validations {
            let at = rule.areas.first().and_then(|&(row, column, _, _)| CellKey::new(sheet, row, column).ok());
            changed |= follow(at, &mut [&mut rule.formula1, &mut rule.formula2].into_iter().flatten());
        }
        if changed {
            made.push(CellEdit::Validations { sheet, rules: validations });
        }
    }
    // Their references name the worksheet.
    let origin = |sheet| CellKey::new(sheet, 1, 1).ok();
    for name in definitions.names() {
        let own = edits.iter().rev().find_map(|edit| match edit {
            CellEdit::SetName { name: own, scope, formula } if *scope == name.scope && calc_value::defined_names_equal(own, &name.name) => Some(formula.clone()),
            _ => None,
        });
        let Some(mut formula) = own.unwrap_or_else(|| Some(name.formula.clone())) else { continue };
        if follow(origin(on), &mut std::iter::once(&mut formula)) {
            made.push(CellEdit::SetName { name: name.name.clone(), scope: name.scope, formula: Some(formula) });
        }
    }
    for (sheet, held) in definitions.all_charts() {
        let own = edits.iter().rev().find_map(|edit| match edit {
            CellEdit::Charts { sheet: own, charts } if *own == sheet => Some(charts.as_slice()),
            _ => None,
        });
        let mut charts = own.unwrap_or(held).to_vec();
        let mut any = false;
        for chart in &mut charts {
            // The stored text of a chart from the file still means the cells before rows or columns of the sheet moved. One
            // that can't be written again stays as it is.
            let mut next = host.current_chart(sheet, chart).into_owned();
            if follow(origin(sheet), &mut next.formulas_mut())
                && host.loaded().check_chart_properties(sheet, &next).is_ok()
            {
                *chart = next;
                any = true;
            }
        }
        if any {
            made.push(CellEdit::Charts { sheet, charts });
        }
    }
    edits.append(&mut made);
}

/// Whether something stands in the row right under `table`.
fn row_below_filled(host: &HostState, table: &Table) -> bool {
    let (first, last) = (table.area.first(), table.area.last());
    let cell = |column| CellKey::new(table.sheet, last.row() + 1, column).ok();
    cell(first.column()).zip(cell(last.column())).and_then(|(from, to)| GridArea::new(from, to).ok())
        .is_some_and(|row| host.model().cells(row).into_iter().flatten().next().is_some())
}

/// Takes the tables under `old` along with its rows: `cells` are put in or taken out across its columns.
fn tables_below_follow(tables: &mut [Table], old: &Table, cells: GridArea, insert: bool) -> Result<(), String> {
    let width = old.area.first().column()..=old.area.last().column();
    for other in tables.iter_mut().filter(|other| other.part != old.part && other.sheet == old.sheet) {
        let (from, to) = (other.area.first(), other.area.last());
        if from.row() <= old.area.last().row() || !(from.column()..=to.column()).any(|column| width.contains(&column)) {
            continue;
        }
        if !width.contains(&from.column()) || !width.contains(&to.column()) {
            return Err(says::MOVES_A_TABLE.into());
        }
        if other.axis_opaque || other.filter.as_ref().is_some_and(|filter| filter.unsupported || !filter.columns.is_empty()) {
            return Err(refusal("Clear the filters of the table below before shifting rows"));
        }
        other.area = crate::shift::moved_rows(other.area, cells, insert)?;
        if let Some(filter) = &mut other.filter {
            filter.area = crate::shift::moved_rows(filter.area, cells, insert)?;
        }
    }
    Ok(())
}

/// The number format of the cell above the total `at`; none where that has no format of its own.
fn number_format_above(host: &HostState, at: CellKey) -> Option<&str> {
    let above = CellKey::new(at.sheet(), at.row() - 1, at.column()).ok().and_then(|above| host.number_format(above));
    above.filter(|code| !matches!(*code, "General" | "@"))
}

fn with_number_format(styles: &mut calc_doc_model::StyleTable, style: u32, code: &str) -> Result<u32, String> {
    let patch = crate::FormatPatch { number_format: Some(code.to_owned()), ..Default::default() };
    crate::format::patched_style(styles, style, &patch)
}

/// The total functions that count, which show a plain number whatever their column holds (Excel 16.0.20729.20116, 1 January
/// 2027, asked of Count; Count Numbers is taken to be the same).
fn counts(function: &str) -> bool {
    matches!(function, "count" | "countNums")
}

fn shows_as_column(function: &str) -> bool {
    !function.is_empty() && !counts(function)
}

/// A total that the cell `at` is given shows numbers as its column does, and a count goes back to General. A format of its
/// own stays, and one that `edits` give it.
fn total_takes_format(host: &HostState, edits: &mut Vec<CellEdit>, at: CellKey, function: &str) -> Result<(), String> {
    if edits.iter().any(|edit| matches!(edit, CellEdit::SetFormat { at: given, .. } if *given == at)) {
        return Ok(());
    }
    let shown = host.number_format(at).unwrap_or("General");
    let code = match number_format_above(host, at) {
        Some(code) if shown == "General" && shows_as_column(function) => code,
        Some(code) if shown == code && counts(function) => "General",
        _ => return Ok(()),
    };
    let held = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::Styles(styles) => Some(calc_doc_model::StyleTable::clone(styles)),
        _ => None,
    });
    let mut styles = held.unwrap_or_else(|| calc_doc_model::StyleTable::clone(host.styles()));
    let format = with_number_format(&mut styles, host.cell_style(at), code)?;
    edits.push(CellEdit::Styles(std::sync::Arc::new(styles)));
    edits.push(CellEdit::SetFormat { at, format: Some(format) });
    Ok(())
}

/// What a total row shows that was never there before: the sum of the last column, and a label in the first.
fn default_totals(table: &mut Table) {
    if table.totals_functions.iter().any(Option::is_some) || table.totals_labels.iter().any(Option::is_some) {
        return;
    }
    if let Some(last) = table.totals_functions.last_mut() {
        *last = Some("sum".into());
    }
    if table.columns.len() > 1 {
        table.totals_labels[0] = Some("Total".into());
    }
}

/// The row of the totals of `tables[own]` is put in below its data, or taken out: what stands below within the table's
/// columns gives way or moves up (Excel 16.0.20729, 1 January 2027). The formulas that the tables keep follow, in
/// `tables`, and the edits move the cells. Nothing has changed when the cells can't move.
fn total_row_shifts(host: &HostState, tables: &mut Vec<Table>, own: usize, old: &Table, insert: bool) -> Result<Vec<CellEdit>, String> {
    let (first, last) = (old.area.first(), old.area.last());
    let row = last.row() + u32::from(insert);
    let cell = |column| CellKey::new(old.sheet, row, column).map_err(|_| refusal("There is no row available for totals"));
    let cells = GridArea::new(cell(first.column())?, cell(last.column())?).map_err(|_| refusal("There is no row available for totals"))?;
    bounds(host, old.area, Some(&old.part))?;
    let mut next = tables.clone();
    // The formulas of the totals are the table's own while no row shows them.
    next[own].totals_rows = 0;
    column_formulas_follow(host, &mut next, own, cells, true, insert)?;
    next[own].totals_rows = old.totals_rows;
    tables_below_follow(&mut next, old, cells, insert)?;
    let mut edits = crate::shift::shift_table_cells(host, cells, old, true, insert)?;
    if insert {
        // A cell that gets a total shows numbers as its column does (Excel 16.0.20729.20116, 1 January 2027). They have no
        // rule of the data above and nothing else of its looks.
        let mut totals = old.clone();
        default_totals(&mut totals);
        let mut styles = edits.iter().find_map(|edit| match edit {
            CellEdit::Styles(styles) => Some(calc_doc_model::StyleTable::clone(styles)),
            _ => None,
        }).unwrap_or_else(|| calc_doc_model::StyleTable::clone(host.styles()));
        let mut formats = BTreeMap::new();
        for at in (first.column()..=last.column()).filter_map(|column| CellKey::new(old.sheet, row, column).ok()) {
            let function = totals.totals_functions[(at.column() - first.column()) as usize].as_deref();
            let code = function.filter(|function| shows_as_column(function)).and_then(|_| number_format_above(host, at));
            formats.insert(at, code.map_or(Ok(0), |code| with_number_format(&mut styles, 0, code))?);
        }
        let data_alone = |areas: Vec<GridArea>| -> Vec<GridArea> {
            areas.into_iter().flat_map(|area| {
                let ends = area.last().row() == row && area.intersection(cells).is_some();
                if ends { area.subtract(cells) } else { vec![area] }
            }).collect()
        };
        for edit in &mut edits {
            match edit {
                CellEdit::Styles(held) => *held = std::sync::Arc::new(styles.clone()),
                CellEdit::SetFormat { at, format } if cells.contains(*at) => *format = formats.get(at).copied(),
                CellEdit::Validations { sheet, rules } if *sheet == old.sheet => {
                    for rule in rules.iter_mut() {
                        rule.areas = crate::copy_metadata::tuples(&data_alone(crate::copy_metadata::areas(rule, old.sheet)));
                    }
                    rules.retain(|rule| !rule.areas.is_empty());
                }
                CellEdit::ConditionalRules { sheet, rules } if *sheet == old.sheet => {
                    for rule in rules.iter_mut() {
                        rule.areas = data_alone(std::mem::take(&mut rule.areas));
                    }
                    rules.retain(|rule| !rule.areas.is_empty());
                }
                _ => {}
            }
        }
    }
    *tables = next;
    Ok(edits)
}

/// Takes the shift into the calculated columns' formulas, which are written for the first data row: the first row that
/// stays carries the formula, and new rows follow it (Excel 16.0.20625, 25 December 2026, table-rows.tsv).
fn column_formulas_follow(host: &HostState, tables: &mut [Table], own: usize, cells: GridArea, down: bool, insert: bool) -> Result<(), String> {
    for (place, table) in tables.iter_mut().enumerate() {
        let (sheet, top, left) = (table.sheet, table.area.first().row() + table.header_rows, table.area.first().column());
        for (index, slot) in table.column_formulas.iter_mut().enumerate() {
            let Some(source) = slot else { continue };
            let first = CellKey::new(sheet, top, left + index as u32).unwrap();
            // A deleted first row leaves the formula to the row after it.
            let top_goes = place == own && down && !insert && cells.first().row() == top;
            let held = if top_goes { CellKey::new(sheet, cells.last().row() + 1, first.column()).unwrap_or(first) } else { first };
            let text = if held == first { source.clone() } else { relocated(host, source, first, held)? };
            let next = calc_engine::shift_formula(host.model(), &text, held, cells, down, insert, false).map_err(str::to_owned)?;
            if next.is_some() || held != first {
                let text = next.unwrap_or(text);
                // An inserted first row pushes the one that has the formula down.
                let now = if place == own && down && insert && cells.first().row() == top {
                    CellKey::new(sheet, top + cells.row_count(), first.column()).unwrap_or(first)
                } else {
                    first
                };
                *source = relocated(host, &text, now, first)?;
            }
        }
        // The cells of a total row that shows are shifted with the others.
        for (index, slot) in table.totals_formulas.iter_mut().enumerate().filter(|_| table.totals_rows == 0) {
            let Some(source) = slot else { continue };
            let under = CellKey::new(sheet, table.area.last().row(), left + index as u32).unwrap();
            if let Some(next) = calc_engine::shift_formula(host.model(), source, under, cells, down, insert, false).map_err(str::to_owned)? {
                *source = next.trim_start_matches('=').to_owned();
            }
        }
    }
    Ok(())
}
/// Lets what the tables keep of their own follow cells that move elsewhere on the worksheets: the formulas of their
/// calculated columns, which new rows get, and those of a total row that is switched off (Excel 16.0.20729, 1 January
/// 2027). `follow` gives the new text of a formula in a cell, or nothing where it stays; the tables in `moved` went
/// along with the cells and are right already.
pub(crate) fn kept_formulas_follow(
    host: &HostState,
    moved: &[GridArea],
    edits: &mut Vec<CellEdit>,
    mut follow: impl FnMut(CellKey, &FormulaText) -> Result<Option<String>, String>,
) -> Result<(), String> {
    let held = edits.iter().rposition(|edit| matches!(edit, CellEdit::Tables(_)));
    let mut tables = match held.map(|at| &edits[at]) {
        Some(CellEdit::Tables(tables)) => tables.clone(),
        _ => host.model().definitions().tables().to_vec(),
    };
    let mut any = false;
    for table in tables.iter_mut().filter(|table| !moved.iter().any(|area| area.contains(table.area.first()))) {
        let (first, sheet) = (table.area.first(), table.sheet);
        let (top, bottom, hidden) = (first.row() + table.header_rows, table.area.last().row(), table.totals_rows == 0);
        let columns = table.column_formulas.iter_mut().enumerate().map(|(index, slot)| (top, index, slot));
        let totals = table.totals_formulas.iter_mut().enumerate().filter(|_| hidden).map(|(index, slot)| (bottom, index, slot));
        for (row, index, slot) in columns.chain(totals) {
            let Some(source) = slot else { continue };
            let Ok(at) = CellKey::new(sheet, row, first.column() + index as u32) else { continue };
            if let Some(next) = follow(at, &formula_text(source.trim_start_matches('='))?)? {
                *source = next.trim_start_matches('=').to_owned();
                any = true;
            }
        }
    }
    if any {
        match held {
            Some(at) => edits[at] = CellEdit::Tables(tables),
            None => edits.push(CellEdit::Tables(tables)),
        }
    }
    Ok(())
}
fn relocated(host: &HostState, source: &str, from: CellKey, to: CellKey) -> Result<String, String> {
    let source = source.trim_start_matches('=');
    if from == to {
        return Ok(source.to_owned());
    }
    let moved = calc_engine::relocate_formula(host.model(), &formula_text(source)?, from, to);
    let moved = moved.ok_or_else(|| refusal("This calculated-column formula cannot be copied"))?;
    Ok(moved.text().to_string_lossy().trim_start_matches('=').to_owned())
}
/// Fills the calculated column `index` of `table` from the row `first` down, in the cells that `fills` takes.
fn column_writes(
    host: &HostState,
    table: &Table,
    index: usize,
    first: u32,
    fills: impl Fn(CellKey) -> bool,
    edits: &mut Vec<CellEdit>,
) -> Result<(), String> {
    let rule = ColumnRule::of(host, table, index)?;
    for row in first..=table.area.last().row() - table.totals_rows {
        let at =
            CellKey::new(table.sheet, row, table.area.first().column() + index as u32).unwrap();
        if !fills(at) {
            continue;
        }
        edits.push(CellEdit::Set {
            at,
            input: rule.input(host, row)?,
        });
    }
    Ok(())
}
fn renamed(
    host: &HostState,
    at: Option<CellKey>,
    source: &str,
    table: &str,
    columns: &[String],
    old: &str,
    new: &str,
) -> Result<String, String> {
    use calc_fml::reference::TableColumnContext as C;
    let context = at.map_or(C::Name, |at| {
        C::Cell(
            host.model()
                .definitions()
                .tables()
                .iter()
                .find(|t| t.area.contains(at))
                .map(|t| t.display_name.as_str()),
        )
    });
    calc_fml::reference::rename_table_column(source, table, columns, old, new, context, &|name| {
        host.sheets()
            .iter()
            .any(|s| calc_value::workbook_names_equal(&s.name().text().to_string_lossy(), name))
    })
    .map_err(refusal)
}
/// Puts `renamed` in place of the source of every formula, name, rule and calculated column of the workbook.
fn rename_references(
    host: &HostState,
    tables: &mut [Table],
    renamed: &dyn Fn(Option<CellKey>, &str) -> Result<String, String>,
    edits: &mut Vec<CellEdit>,
) -> Result<(), String> {
    for source in crate::chart::unheld_references(host).ok_or_else(|| refusal("An unread chart cannot be checked for this rename"))? {
        if renamed(None, &source)? != source {
            return Err(refusal("A chart uses this name in a place that isn't read"));
        }
    }
    for sheet in host.sheets() {
        if host
            .loaded()
            .sheet(sheet.id())
            .is_some_and(|s| s.conditional_formats().iter().any(|b| b.unread_container))
        {
            return Err(refusal(
                "A conditional-format extension cannot be checked for this rename",
            ));
        }
        let charts = host.loaded().sheet(sheet.id()).map(|s| s.charts());
        if let Some(charts) = charts {
            if charts.unread > 0 {
                return Err(refusal(
                    "An unread chart cannot be checked for this rename",
                ));
            }
        }
        for source in host.model().definitions().charts(sheet.id()).iter().flat_map(|chart| chart.formulas()) {
            if renamed(None, source)? != *source {
                return Err(refusal(
                    "A chart source uses this name; chart formula authoring is unavailable",
                ));
            }
        }
        for (at, input) in host.model().sheet_cells(sheet.id()).into_iter().flatten() {
            if let CellInput::Formula(formula) = input {
                let source =
                    String::from_utf16(formula.text().utf16_code_units()).map_err(|_| {
                        refusal("A formula's Unicode text cannot be checked for this rename")
                    })?;
                let next = renamed(Some(at), &source)?;
                if next != source {
                    let next = ExcelText::from_utf16_code_units(next.encode_utf16().collect());
                    let formula = if formula.is_form_explicit() {
                        FormulaText::with_form(next, formula.form())
                    } else {
                        FormulaText::new(next)
                    }
                    .map_err(|_| refusal("The renamed formula is empty"))?;
                    if let Some(array) = host
                        .model()
                        .definitions()
                        .arrays()
                        .find(|a| a.anchor() == at)
                    {
                        edits.push(CellEdit::SetArray {
                            array: *array,
                            formula,
                        });
                    } else {
                        edits.push(CellEdit::Set {
                            at,
                            input: CellInput::Formula(formula),
                        });
                    }
                }
            }
        }
        let mut rules = host
            .model()
            .definitions()
            .conditional_rules(sheet.id())
            .to_vec();
        let mut changed = false;
        for rule in &mut rules {
            let at = rule.origin();
            for source in rule.formulas.iter_mut().chain(&mut rule.threshold_formulas) {
                let next = renamed(at, source)?;
                if next != *source {
                    *source = next;
                    changed = true;
                }
            }
        }
        if changed {
            edits.push(CellEdit::ConditionalRules {
                sheet: sheet.id(),
                rules,
            });
        }
        let mut rules = host.model().definitions().validations(sheet.id()).to_vec();
        let mut changed = false;
        for rule in &mut rules {
            let at = rule
                .areas
                .first()
                .and_then(|&(r, c, _, _)| CellKey::new(sheet.id(), r, c).ok());
            for source in [&mut rule.formula1, &mut rule.formula2]
                .into_iter()
                .flatten()
            {
                let next = renamed(at, source)?;
                if next != *source {
                    *source = next;
                    changed = true;
                }
            }
        }
        if changed {
            edits.push(CellEdit::Validations {
                sheet: sheet.id(),
                rules,
            });
        }
    }
    for name in host.model().definitions().names() {
        let next = renamed(None, &name.formula)?;
        if next != name.formula {
            edits.push(CellEdit::SetName {
                name: name.name.clone(),
                scope: name.scope,
                formula: Some(next),
            });
        }
    }
    for t in tables {
        for index in 0..t.columns.len() {
            if let Some(source) = &t.column_formulas[index] {
                let at = CellKey::new(
                    t.sheet,
                    t.area.first().row() + t.header_rows,
                    t.area.first().column() + index as u32,
                )
                .unwrap();
                let next = renamed(Some(at), source)?;
                if next != *source {
                    if t.axis_opaque {
                        return Err(refusal(
                            "An imported calculated column has unsupported metadata",
                        ));
                    }
                    t.column_formulas[index] = Some(next);
                }
            }
            if let Some(source) = &t.totals_formulas[index] {
                let at = CellKey::new(t.sheet, t.area.last().row(), t.area.first().column() + index as u32).unwrap();
                let next = renamed(Some(at), source)?;
                if next != *source {
                    if t.axis_opaque {
                        return Err(refusal("An imported total formula has unsupported metadata"));
                    }
                    t.totals_formulas[index] = Some(next);
                }
            }
        }
    }
    Ok(())
}
/// Whether this layer can write the total of the column `index`: one of the listed functions, a formula of its own, a
/// text or nothing.
fn supported_total(table: &Table, index: usize) -> bool {
    match table.totals_functions[index].as_deref() {
        None | Some("average" | "countNums" | "count" | "max" | "min" | "stdDev" | "sum" | "var") => true,
        Some("custom") => table.totals_formulas[index].is_some(),
        Some(_) => false,
    }
}

/// Whether `cell` holds the total that `table` records for the column `index`. The cell can say more: a number, of
/// which the table keeps the text, and the current text of a formula of its own.
fn is_total(table: &Table, index: usize, cell: Option<&CellInput>) -> bool {
    match cell {
        Some(CellInput::Formula(_)) if table.totals_functions[index].as_deref() == Some("custom") => true,
        Some(CellInput::Number(_) | CellInput::Logical(_)) if table.totals_functions[index].is_none() => table.totals_labels[index].is_some(),
        _ => cell == total_input(table, index).as_ref(),
    }
}

fn total_input(table: &Table, index: usize) -> Option<CellInput> {
    if table.totals_functions.get(index).and_then(|f| f.as_deref()) == Some("custom") {
        return formula_text(table.totals_formulas.get(index)?.as_ref()?).ok().map(CellInput::Formula);
    }
    if let Some(function) = table.totals_functions.get(index).and_then(|f| f.as_deref()) {
        let code = match function {
            "average" => 101,
            "countNums" => 102,
            "count" => 103,
            "max" => 104,
            "min" => 105,
            "stdDev" => 107,
            "sum" => 109,
            "var" => 110,
            _ => return None,
        };
        let text = format!(
            "SUBTOTAL({code},{}[{}])",
            table.display_name,
            quoted_column(&table.columns[index])
        );
        Some(CellInput::Formula(
            FormulaText::new(ExcelText::from_utf16_code_units(
                text.encode_utf16().collect(),
            ))
            .expect("table total formula"),
        ))
    } else {
        table
            .totals_labels
            .get(index)
            .and_then(|s| s.as_deref())
            .filter(|s| s.encode_utf16().count() <= 32767)
            .map(text)
    }
}
fn total_writes(table: &Table, edits: &mut Vec<CellEdit>, only: Option<usize>) {
    if table.totals_rows > 0 {
        for index in 0..table.columns.len() {
            if only.is_some_and(|i| i != index) {
                continue;
            }
            let at = CellKey::new(
                table.sheet,
                table.area.last().row(),
                table.area.first().column() + index as u32,
            )
            .unwrap();
            edits.push(match total_input(table, index) {
                Some(input) => CellEdit::Set { at, input },
                None => CellEdit::Clear {
                    area: GridArea::cell(at),
                },
            });
        }
    }
}
/// What becomes of the worksheet's own filter when a table is made over cells of it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SheetFilter {
    /// It is elsewhere, or there is none.
    Stays,
    /// It is over exactly these cells: the table has it from now on, with its criteria and hidden rows.
    TakenOver,
    /// It is over fewer cells: it goes, and its rows come back.
    Goes,
}

/// What a new table over `area` does to the worksheet's own filter, or why it cannot be made there (Excel 16.0.20729,
/// 26 December 2026). With `new_header`, a row for the header comes in above the list.
pub(crate) fn sheet_filter(host: &HostState, area: GridArea, new_header: bool) -> Result<SheetFilter, String> {
    let Some(filter) = host.model().definitions().auto_filter(area.sheet()).filter(|filter| filter.area.intersection(area).is_some()) else {
        return Ok(SheetFilter::Stays);
    };
    // The rows that came in from below the range it was given do not count (calc-host-vba's fixture
    // ordinary-macros/tables.txt, table_over_more_than_the_filter).
    let given = filter.given_area();
    if !(area.contains(given.first()) && area.contains(given.last())) {
        return Err("This will change a filtered range on your worksheet. To complete this task, please remove AutoFilters.".into());
    }
    if filter.unsupported {
        return Err(refusal("The filter of this list has criteria that DNA Calc cannot read. Remove the filter first"));
    }
    Ok(if given == area && !new_header { SheetFilter::TakenOver } else { SheetFilter::Goes })
}

fn bounds(host: &HostState, area: GridArea, part: Option<&str>) -> Result<(), String> {
    bounds_under(host, area, part, crate::ProtectedEdit::Sheet, None)
}

/// [`bounds`], with what protection is asked about the edit. With `next`, the merged areas that the same change gives a
/// worksheet, the caller compares the tables with each other as they will be.
fn bounds_under(
    host: &HostState,
    area: GridArea,
    part: Option<&str>,
    edit: crate::ProtectedEdit<'_>,
    next: Option<&BTreeMap<crate::value::SheetId, &[GridArea]>>,
) -> Result<(), String> {
    if host.model().sheet_by_id(area.sheet()).is_none()
        || host.loaded().sheet(area.sheet()).is_some_and(|s| s.is_macro_sheet())
        || host.protection_refuses(area.sheet(), edit).unwrap_or(true)
    {
        return Err(refusal("Tables need an editable worksheet"));
    }
    if area.row_count() < 2 {
        return Err(refusal("Choose at least two rows for a table"));
    }
    if next.is_none() && host
        .model()
        .definitions()
        .tables()
        .iter()
        .any(|t| Some(t.part.as_str()) != part && t.area.intersection(area).is_some())
        || host
            .model()
            .definitions()
            .auto_filter(area.sheet())
            .is_some_and(|f| part.is_some() && f.area.intersection(area).is_some())
    {
        return Err(refusal("Table and AutoFilter ranges cannot overlap"));
    }
    let held = host.merged_areas(area.sheet());
    let merged = next.and_then(|next| next.get(&area.sheet()).copied()).unwrap_or(&held);
    if merged
        .iter()
        .any(|a| a.intersection(area).is_some())
        || host
            .model()
            .definitions()
            .arrays()
            // The cells a file holds of a dynamic array are a spill, which gives way to the table.
            .any(|a| a.kind() == calc_doc_model::ArrayKind::Legacy && a.area().intersection(area).is_some())
        || host
            .model()
            .definitions()
            .unloaded_cells()
            .any(|(at, _)| area.contains(at))
    {
        return Err(refusal(
            "Tables cannot contain merges, arrays or unread cell content",
        ));
    }
    Ok(())
}
/// Whether `table` already has `name` as its Name or DisplayName (any case).
pub(crate) fn table_has_name(table: &Table, name: &str) -> bool {
    fold_workbook_name(&table.name) == fold_workbook_name(name)
        || fold_workbook_name(&table.display_name) == fold_workbook_name(name)
}
/// The PivotTables that name `table` as their data, when it is called `name` from now on, or with `None` when it is a
/// table no more: they read its cells then. `None` where there are none.
pub(crate) fn pivots_follow(host: &HostState, table: &Table, name: Option<&str>) -> Result<Option<CellEdit>, String> {
    let mut pivots = (**host.model().definitions().pivots()).clone();
    let mut changed = false;
    for cache in pivots.caches.caches.values_mut() {
        if cache.source_type != "worksheet"
            || cache.source_part.is_some()
            || !cache.source_name.as_deref().is_some_and(|source| table_has_name(table, source))
        {
            continue;
        }
        let cache = std::sync::Arc::make_mut(cache);
        match name {
            Some(name) => cache.source_name = Some(name.to_owned()),
            None => {
                let sheet = host.model().sheet_by_id(table.sheet).ok_or_else(|| refusal("The worksheet is unavailable"))?;
                let records = crate::pivot::table_records(table)?;
                cache.source_name = None;
                cache.source_sheet = Some(sheet.name().text().to_string_lossy());
                cache.source_range = Some(format!("{}:{}", crate::chart::cell_a1(records.first()), crate::chart::cell_a1(records.last())));
            }
        }
        changed = true;
    }
    Ok(changed.then(|| CellEdit::Pivots(std::sync::Arc::new(pivots))))
}
/// What the copy `id` of the table `name` is called: `Table1` gives `Table13` and then `Table14` (Excel 16.0.20729). A name
/// that would be a cell's address gets a `_` before its number: `K` gives `K_3` and then `K_4`, and `K_` gives `K__3`
/// (16.0.20729, set 33 of 2 January 2027).
pub(crate) fn name_of_copy(host: &HostState, tables: &[Table], id: u32, name: &str) -> String {
    let plain = calc_doc_model::table_display_name(name, |_| false) == name;
    // `K_3` is no address, so the one underline that K_ has doesn't count.
    let address = |number: u32| {
        let name = format!("{}{number}", name.strip_suffix('_').unwrap_or(name));
        plain && calc_doc_model::table_display_name(&name, |_| false) != name
    };
    (id + 1..).map(|number| format!("{name}{}{number}", if address(number) { "_" } else { "" }))
        .find(|name| !tables.iter().any(|table| table_has_name(table, name)) && !crate::sheet_copy::names_hold(host, name))
        .expect("a free name")
}
/// A table that a copy makes of one that it holds whole.
#[derive(Clone)]
pub(crate) struct CopiedTable {
    /// The name that formulas know the copied one by.
    pub(crate) old: String,
    /// The first cells of the two under their headers, to place the formulas of the columns.
    from: CellKey,
    /// The table to be, whose formulas are still those of the copied one.
    pub(crate) table: Table,
}
impl CopiedTable {
    /// The table with its formulas placed by `placed`, from a cell of the copied table to the same one of this.
    pub(crate) fn placed(mut self, placed: &dyn Fn(CellKey, CellKey, &FormulaText) -> Option<FormulaText>) -> Option<Table> {
        let top = self.table.area.first().row() + self.table.header_rows;
        let bottom = self.table.area.last().row();
        for (totals, formulas) in [(false, &mut self.table.column_formulas), (true, &mut self.table.totals_formulas)] {
            for (index, source) in formulas.iter_mut().enumerate() {
                let Some(text) = source else { continue };
                let row = if totals { bottom } else { top };
                let from = CellKey::new(self.from.sheet(), self.from.row() + row - top, self.from.column() + index as u32).ok()?;
                let to = CellKey::new(self.table.sheet, row, self.table.area.first().column() + index as u32).ok()?;
                let formula = formula_text(text.trim_start_matches('=')).ok()?;
                *text = placed(from, to, &formula)?.text().to_string_lossy();
            }
        }
        Some(self.table)
    }
}
/// The tables that a copy of `shape` to `to` makes: one for each that it holds from the header to the last row, with its
/// style, its total row and its columns' formulas. Those copied in part stay cells (Excel 16.0.20729, 26 December 2026).
pub(crate) fn copied(host: &HostState, source: &calc_doc_model::ModelRoot, shape: &crate::copy::CopyShape, to: GridArea) -> Vec<CopiedTable> {
    let foreign = !source.same_lineage(host.model());
    let mut all = host.model().definitions().tables().to_vec();
    let mut copies = Vec::new();
    let from = shape.compact();
    let (height, width) = (from.row_count(), from.column_count());
    for old in source.definitions().tables() {
        // What the host does not read of a table stays with that table.
        if old.axis_opaque || old.filter.as_ref().is_some_and(|filter| filter.unsupported) {
            continue;
        }
        let Some(held) = shape.project(old.area).filter(|held| held.cell_count() == old.area.cell_count()) else { continue };
        for row in (to.first().row()..=to.last().row()).step_by(height as usize) {
            for column in (to.first().column()..=to.last().column()).step_by(width as usize) {
                let at = |cell: CellKey| CellKey::new(to.sheet(), row + cell.row() - from.first().row(), column + cell.column() - from.first().column());
                let (Ok(first), Ok(last)) = (at(held.first()), at(held.last())) else { continue };
                let Ok(area) = GridArea::new(first, last) else { continue };
                if all.iter().any(|table| table.area.intersection(area).is_some()) {
                    continue;
                }
                let id = host.next_table_id(&all);
                let free = |name: &str| !all.iter().any(|table| table_has_name(table, name)) && !crate::sheet_copy::names_hold(host, name);
                let named = |name: &str| if free(name) { name.to_owned() } else { name_of_copy(host, &all, id, name) };
                let reserved: Vec<_> = all.iter().map(|table| table.part.clone()).collect();
                let data_end = CellKey::new(area.sheet(), last.row() - old.totals_rows, last.column()).ok();
                let filtered = data_end.and_then(|last| GridArea::new(first, last).ok());
                let mut table = Table {
                    id,
                    name: named(&old.name),
                    display_name: named(&old.display_name),
                    part: host.loaded().available_part_name("tables/dnaTable", "xml", &reserved),
                    sheet: area.sheet(),
                    area,
                    filter: old.filter.as_ref().and(filtered).map(AutoFilter::new),
                    sorted: Vec::new(),
                    source: None,
                    ..old.clone()
                };
                if foreign {
                    table.column_formats = vec![None; table.columns.len()];
                    let known = |name: &String| name.starts_with("TableStyle") || host.styles().table_styles.iter().flat_map(|styles| &styles.custom).any(|style| style.name == *name);
                    table.style.name = table.style.name.filter(known);
                }
                all.push(table.clone());
                let from = CellKey::new(old.sheet, old.area.first().row() + old.header_rows, old.area.first().column());
                copies.extend(from.ok().map(|from| CopiedTable { old: old.display_name.clone(), from, table }));
            }
        }
    }
    copies
}
/// The tables that a cut takes from `from` to `to` in one workbook: each that it holds whole keeps its name, its style and
/// its total row (Excel 16.0.20729, 26 December 2026). On another worksheet it is a new part of the file.
pub(crate) fn cut(host: &HostState, from: GridArea, to: GridArea) -> Result<Vec<CopiedTable>, String> {
    let definitions = host.model().definitions();
    let mut all = definitions.tables().to_vec();
    let mut moved = Vec::new();
    for old in definitions.tables().iter().filter(|table| from.intersection(table.area) == Some(table.area)) {
        let elsewhere = to.sheet() != old.sheet;
        if old.axis_opaque || old.filter.as_ref().is_some_and(|filter| filter.unsupported) {
            return Err("This table has records of its file that DNA Calc doesn't read, so it can't be moved. Copy its cells instead.".to_owned());
        }
        if old.filter.as_ref().is_some_and(|filter| !filter.columns.is_empty()) {
            return Err("Clear the filter of this table before moving it.".to_owned());
        }
        if elsewhere && old.source.is_some() {
            return Err("A table that a query fills can't be moved to another worksheet yet.".to_owned());
        }
        if elsewhere && crate::slicers::slicers(host).any(|(_, _, slicer)| slicer.table == old.id) {
            return Err("Delete the slicers of this table before moving it to another worksheet.".to_owned());
        }
        let area = crate::copy_metadata::map_area(old.area, from, to.first(), false);
        let mut table = Table { sheet: area.sheet(), area, ..old.clone() };
        if old.filter.is_some() {
            let last = CellKey::new(area.sheet(), area.last().row() - old.totals_rows, area.last().column());
            let filtered = last.ok().and_then(|last| GridArea::new(area.first(), last).ok()).ok_or("The table's filter can't be moved")?;
            table.filter = Some(AutoFilter::new(filtered));
        }
        if elsewhere {
            table.id = host.next_table_id(&all);
            let reserved: Vec<_> = all.iter().map(|table| table.part.clone()).collect();
            table.part = host.loaded().available_part_name("tables/dnaTable", "xml", &reserved);
            all.push(table.clone());
        }
        let first = CellKey::new(old.sheet, old.area.first().row() + old.header_rows, old.area.first().column());
        moved.extend(first.ok().map(|from| CopiedTable { old: old.display_name.clone(), from, table }));
    }
    Ok(moved)
}
/// A new table over `area` in the style Excel gives one, with a header row and filter buttons.
pub(crate) fn created(host: &HostState, tables: &[Table], area: GridArea, name: String, columns: Vec<String>) -> Table {
    let display_name = derived_display_name(host, tables, None, &name);
    let reserved = tables.iter().map(|t| t.part.clone()).collect::<Vec<_>>();
    Table {
        id: host.next_table_id(tables),
        name,
        display_name,
        part: host.loaded().available_part_name("tables/dnaTable", "xml", &reserved),
        sheet: area.sheet(),
        area,
        header_rows: 1,
        totals_rows: 0,
        totals_functions: vec![None; columns.len()],
        totals_labels: vec![None; columns.len()],
        column_formulas: vec![None; columns.len()],
        column_formats: vec![None; columns.len()],
        column_ids: (1..=columns.len() as u32).collect(),
        words: Default::default(),
        last_column_id: columns.len() as u32,
        source: None,
        totals_formulas: vec![None; columns.len()],
        sorted: Vec::new(),
        insert_row: false,
        columns,
        style: TableStyle {
            // The workbook's own choice, when it has made one.
            name: match host.styles().table_styles.as_ref().and_then(|styles| styles.default_table_style.clone()) {
                Some(none) if none == "None" => None,
                own => Some(own.filter(|style| host.has_table_style(style)).unwrap_or_else(|| "TableStyleMedium2".into())),
            },
            row_stripes: true,
            ..Default::default()
        },
        filter: Some(AutoFilter::new(area)),
        opaque: false,
        axis_opaque: false,
    }
}
/// The defined name of a query's area takes the area that the query fills in its table, when that one has changed: the
/// person's own columns at the sides and the total row are none of it, and the name goes with the table (MS-OI29500
/// 2.1.826, Excel 16.0.20625, 25 December 2026, table-query.tsv).
fn query_ranges_follow(host: &HostState, tables: &[Table], edits: &mut Vec<CellEdit>) {
    let definitions = host.model().definitions();
    let gone = definitions.tables().iter().filter(|held| !tables.iter().any(|table| table.part == held.part)).map(|held| (held, true));
    for (table, gone) in tables.iter().map(|table| (table, false)).chain(gone) {
        let Some(calc_doc_model::TableSource::Query { range_name, bound }) = &table.source else { continue };
        if !gone && definitions.tables().iter().any(|held| held.part == table.part && held.area == table.area && held.totals_rows == table.totals_rows) {
            continue;
        }
        let scope = calc_doc_model::NameScope::Sheet(table.sheet);
        let Some(name) = definitions.names().iter().find(|name| name.scope == scope && calc_value::defined_names_equal(&name.name, range_name)) else { continue };
        let Some((sheet, _)) = name.formula.rsplit_once('!') else { continue };
        let corner = |at: CellKey| format!("${}${}", calc_fml::reference::column_letters(at.column()), at.row());
        let filled = |place: &usize| table.column_ids.get(*place).is_none_or(|id| bound.contains(id));
        let places = 0..table.columns.len();
        let left = places.clone().find(filled).unwrap_or(0) as u32;
        let right = places.rev().find(filled).unwrap_or(table.columns.len() - 1) as u32;
        let cell = |row, place| CellKey::new(table.sheet, row, table.area.first().column() + place).expect("a cell of the table");
        let (first, last) = (cell(table.area.first().row(), left), cell(table.area.last().row() - table.totals_rows, right));
        let formula = (!gone).then(|| format!("{sheet}!{}:{}", corner(first), corner(last)));
        edits.retain(|edit| !matches!(edit, CellEdit::SetName { name: other, scope: at, .. } if *other == name.name && *at == scope));
        edits.push(CellEdit::SetName { name: name.name.clone(), scope, formula });
    }
}
/// The lowest free name of the series Table1, Table2 and so on.
pub(crate) fn free_name(tables: &[Table]) -> String {
    (1..).map(|n| format!("Table{n}")).find(|name| !tables.iter().any(|table| table_has_name(table, name))).expect("a free name")
}
/// The displayName of a table called `name`: Excel's derivation, made unique among the other tables'
/// names and the workbook's defined names (dc-piw0.10 Q11: a table named like a defined name gets `_1`).
fn derived_display_name(
    host: &HostState,
    tables: &[Table],
    own: Option<&str>,
    name: &str,
) -> String {
    calc_doc_model::table_display_name(name, |candidate| {
        tables
            .iter()
            .any(|t| Some(t.part.as_str()) != own && table_has_name(t, candidate))
            || host
                .model()
                .definitions()
                .names()
                .iter()
                .any(|n| calc_value::defined_names_equal(&n.name, candidate))
    })
}
pub(crate) fn prepare(
    host: &HostState,
    revision: u64,
    change: TableChange,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err(refusal("The workbook changed; reopen the table controls"));
    }
    let mut tables = host.model().definitions().tables().to_vec();
    validate(host, &tables, &BTreeMap::new())?;
    let mut edits = Vec::new();
    let keeps_look = matches!(&change, TableChange::Convert { .. });
    match change {
        change @ (TableChange::Create { .. } | TableChange::CreateInsertedHeaders { .. }) => {
            let (area, name, inserted) = match change {
                TableChange::Create { area, name } => (area, name, false),
                TableChange::CreateInsertedHeaders { area, name } => (area, name, true),
                _ => unreachable!(),
            };
            // A header alone gets the row that a table without data shows (Excel 16.0.20625, 25 December 2026).
            let header_alone = !inserted && area.row_count() == 1;
            let area = if header_alone {
                let below = CellKey::new(area.sheet(), area.first().row() + 1, area.last().column()).map_err(|_| refusal("There is no room to add a row"))?;
                GridArea::new(area.first(), below).expect("one sheet")
            } else {
                area
            };
            bounds(host, area, None)?;
            let sheet_filter = sheet_filter(host, area, inserted)?;
            // Excel (dc-piw0.10 Q11): any non-empty name of at most 255 characters that no table has is
            // the table's Name, kept as written; the displayName is derived from it.
            if name.is_empty()
                || name.chars().count() > 255
                || tables.iter().any(|t| table_has_name(t, &name))
            {
                return Err(refusal("Choose a unique Excel table name"));
            }
            let columns = if inserted {
                (1..=area.column_count()).map(|n| format!("Column{n}")).collect()
            } else {
                header_names(host, area, &[])?
            };
            let mut table = created(host, &tables, area, name, columns);
            table.insert_row = header_alone;
            if sheet_filter == SheetFilter::TakenOver {
                table.filter = host.model().definitions().auto_filter(area.sheet()).cloned().map(|mut filter| {
                    filter.filtered_rows.retain(|row| *row <= area.last().row());
                    (filter.area, filter.taken_in) = (area, 0);
                    filter
                });
            }
            if sheet_filter != SheetFilter::Stays {
                edits.push(CellEdit::AutoFilter { sheet: area.sheet(), filter: None });
            }
            let mut styles = calc_doc_model::StyleTable::clone(host.styles());
            let (first, last) = (area.first().row() + 1, area.last().row());
            // A header row that comes in moves the data down from where it stands now.
            let up = u32::from(inserted);
            crate::table_formats::keep_all(host, &mut table, first - up, last - up, &mut styles)?;
            if styles != **host.styles() {
                edits.push(CellEdit::Styles(std::sync::Arc::new(styles)));
            }
            for (i, name) in table.columns.iter().enumerate() {
                edits.push(CellEdit::Set {
                    at: CellKey::new(
                        table.sheet,
                        area.first().row(),
                        area.first().column() + i as u32,
                    )
                    .unwrap(),
                    input: text(name),
                });
            }
            tables.push(table);
        }
        TableChange::Unlist { part } | TableChange::Convert { part } => {
            let index = tables
                .iter()
                .position(|t| t.part == part)
                .ok_or_else(|| refusal("The table no longer exists"))?;
            let old = tables[index].clone();
            edits.extend(pivots_follow(host, &old, None)?);
            if keeps_look {
                edits.extend(crate::table_formats::kept_look(host, &old)?);
            }
            let info = calc_fml::reference::TableInfo {
                name: old.display_name.clone(),
                sheet: old.sheet,
                area: old.area,
                header_rows: old.header_rows,
                totals_rows: old.totals_rows,
                columns: old.columns.clone(),
            };
            let sheet = host.model().sheet_by_id(old.sheet).map(|sheet| sheet.name().text().to_string_lossy());
            let sheet = sheet.ok_or_else(|| refusal("The worksheet is unavailable"))?;
            let sheet = format!("{}!", calc_fml::reference::format_sheet_qualifier(&sheet));
            tables.remove(index);
            rename_references(
                host,
                &mut tables,
                &|at, source| match calc_fml::reference::table_as_range(source, &info, at, &sheet) {
                    Ok(next) => Ok(next.unwrap_or_else(|| source.to_owned())),
                    Err(reason) => Err(refusal(reason)),
                },
                &mut edits,
            )?;
        }
        change => {
            let part = match &change {
                TableChange::Resize { part, .. }
                | TableChange::InsertColumn { part, .. }
                | TableChange::DeleteColumn { part, .. }
                | TableChange::ShiftRow { part, .. }
                | TableChange::Options { part, .. }
                | TableChange::Total { part, .. }
                | TableChange::RenameColumn { part, .. }
                | TableChange::Rename { part, .. }
                | TableChange::Words { part, .. }
                | TableChange::CalculatedColumn { part, .. } => part,
                _ => unreachable!(),
            };
            let index = tables
                .iter()
                .position(|t| &t.part == part)
                .ok_or_else(|| refusal("The table no longer exists"))?;
            let old = tables[index].clone();
            let mut table = old.clone();
            let mut rewrite_totals = false;
            let mut total_row_given = false;
            let mut total_column = None;
            let inserting_column = matches!(&change, TableChange::InsertColumn { .. });
            let shifting_rows = matches!(&change, TableChange::ShiftRow { .. });
            let shifting_cells = shifting_rows || inserting_column || matches!(&change, TableChange::DeleteColumn { .. });
            match change {
                TableChange::ShiftRow { cells, insert, .. } => {
                    if old.axis_opaque || old.filter.as_ref().is_some_and(|f| f.unsupported) {
                        return Err(refusal("Clear the table's filters before shifting its rows"));
                    }
                    // While a filter hides rows, new ones can only join at the end (Excel 16.0.20625, 25 December 2026).
                    let at_the_end = insert && cells.first().row() > old.area.last().row() - old.totals_rows;
                    if !at_the_end && old.filter.as_ref().is_some_and(|f| !f.columns.is_empty()) {
                        return Err(says::FILTERED.into());
                    }
                    // The row that shows in a table without data is the first of the inserted ones; the others go
                    // under it.
                    let filling = insert && host.model().table_is_empty(&old);
                    let only_filling = filling && cells.row_count() == 1;
                    let cells = if filling && !only_filling {
                        let top = old.area.first().row() + old.header_rows;
                        let cell = |row, column| CellKey::new(old.sheet, row, column).map_err(|_| refusal("There is no room to add a row"));
                        let under = (cell(top + 1, cells.first().column())?, cell(top + cells.row_count() - 1, cells.last().column())?);
                        GridArea::new(under.0, under.1).map_err(|_| refusal("Shift data rows across the table's columns"))?
                    } else {
                        cells
                    };
                    if let Some(shifted) = shifted_rows(&old, cells, insert).filter(|_| !only_filling) {
                        column_formulas_follow(host, &mut tables, index, shifted, true, insert)?;
                    }
                    table.totals_formulas = tables[index].totals_formulas.clone();
                    table.column_formulas = tables[index].column_formulas.clone();
                    let first = old.area.first();
                    let last = old.area.last();
                    let data_last = last.row() - old.totals_rows;
                    if cells.sheet() != old.sheet
                        || cells.first().column() != first.column()
                        || cells.last().column() != last.column()
                        || cells.first().row() < first.row() + old.header_rows
                        || if insert { cells.first().row() > data_last + 1 } else { cells.last().row() > data_last }
                    {
                        return Err(refusal("Shift data rows across the table's columns"));
                    }
                    if filling {
                        table.insert_row = false;
                        edits.extend(empty_row_filled(host, &table, |_| false)?);
                    }
                    if only_filling {
                        tables[index] = table;
                        edits.push(CellEdit::Tables(tables));
                        return Ok(edits);
                    }
                    // A table without data rows still shows one, which is empty.
                    let all = !insert && cells.first().row() == first.row() + old.header_rows && cells.last().row() == data_last;
                    let shifted = shifted_rows(&old, cells, insert);
                    if all {
                        table.insert_row = true;
                        table.sorted.clear();
                    }
                    let shown_row = GridArea::new(cells.first(), CellKey::new(old.sheet, cells.first().row(), last.column()).unwrap()).unwrap();
                    let Some(cells) = shifted else {
                        edits.extend(all.then_some(CellEdit::Clear { area: shown_row }));
                        links_leave(host, &mut edits, cells);
                        tables[index] = table;
                        edits.push(CellEdit::Tables(tables));
                        return Ok(edits);
                    };
                    let count = cells.row_count();
                    let bottom = if insert { last.row() + count } else { last.row() - count };
                    let edge = CellKey::new(old.sheet, bottom, last.column())
                        .map_err(|_| refusal("There is no room to add a row"))?;
                    table.area = GridArea::new(first, edge).map_err(|_| refusal("Keep at least one data row"))?;
                    if table.area.row_count() <= old.header_rows + old.totals_rows {
                        return Err(refusal("Keep at least one data row"));
                    }
                    // What stands below gives way, so only the table's own cells are asked.
                    bounds(host, if insert { old.area } else { table.area }, Some(&old.part))?;
                    tables_below_follow(&mut tables, &old, cells, insert)?;
                    edits.extend(crate::shift::shift_table_cells(host, cells, &old, true, insert)?);
                    if all {
                        // After the shift, whose formulas would fill the row again.
                        edits.push(CellEdit::Clear { area: shown_row });
                        links_leave(host, &mut edits, shown_row);
                    }
                    for index in (0..old.columns.len()).filter(|index| insert && old.column_formulas[*index].is_some()) {
                        let rule = ColumnRule::of(host, &table, index)?;
                        for row in cells.first().row()..=cells.last().row() {
                            let at = CellKey::new(old.sheet, row, first.column() + index as u32).unwrap();
                            edits.push(CellEdit::Set { at, input: rule.input(host, row)? });
                        }
                    }
                    if at_the_end {
                        reach_joined_rows(host, &old, &mut table, i64::from(count), &mut edits);
                    }
                    // The new rows have the format of the row above them; a checkbox starts out as FALSE.
                    let model = if cells.first().row() > first.row() + old.header_rows { cells.first().row() - 1 } else { cells.first().row() };
                    for index in (0..old.columns.len()).filter(|index| insert && old.column_formulas[*index].is_none()) {
                        let column = first.column() + index as u32;
                        if host.style_checkbox(host.cell_style(CellKey::new(old.sheet, model, column).unwrap())) {
                            edits.extend((cells.first().row()..=cells.last().row()).map(|row| CellEdit::Set {
                                at: CellKey::new(old.sheet, row, column).unwrap(),
                                input: CellInput::Logical(false),
                            }));
                        }
                    }
                }
                TableChange::InsertColumn { cells, .. } | TableChange::DeleteColumn { cells, .. } => {
                    if old.axis_opaque || old.filter.as_ref().is_some_and(|f| f.unsupported) {
                        return Err(refusal("This table's imported metadata prevents shifting columns"));
                    }
                    column_formulas_follow(host, &mut tables, index, cells, false, inserting_column)?;
                    table.totals_formulas = tables[index].totals_formulas.clone();
                    table.column_formulas = tables[index].column_formulas.clone();
                    let first = old.area.first();
                    let last = old.area.last();
                    let column = cells.first().column();
                    let count = cells.column_count();
                    if cells.sheet() != old.sheet
                        || cells.first().row() != first.row()
                        || cells.last().row() != last.row()
                        || column < first.column()
                        || if inserting_column { column > last.column() + 1 } else { cells.last().column() > last.column() }
                    {
                        return Err(refusal("Shift columns across the table's rows"));
                    }
                    let edge_column = if inserting_column {
                        last.column() + count
                    } else {
                        if old.columns.len() <= count as usize {
                            return Err(refusal("Keep at least one table column"));
                        }
                        last.column() - count
                    };
                    let edge = CellKey::new(old.sheet, last.row(), edge_column)
                        .map_err(|_| refusal("There is no room to add a column"))?;
                    table.area = GridArea::new(first, edge).unwrap();
                    bounds(host, table.area, Some(&old.part))?;
                    let start = (column - first.column()) as usize;
                    let gone = start..start + count as usize;
                    edits.extend(crate::shift::shift_table_cells(host, cells, &old, false, inserting_column)?);
                    if inserting_column {
                        // Each new column stands before the last one added, so that it is named after it.
                        for index in gone {
                            let name = calc_doc_model::added_column_name(&table.columns, index);
                            if table.header_rows > 0 {
                                let at = CellKey::new(old.sheet, first.row(), first.column() + index as u32).unwrap();
                                edits.push(CellEdit::Set { at, input: text(&name) });
                            }
                            table.columns.insert(index, name);
                            table.column_formulas.insert(index, None);
                            table.column_formats.insert(index, None);
                            let id = table.new_column_id();
                            table.column_ids.insert(index, id);
                            table.totals_formulas.insert(index, None);
                            table.totals_functions.insert(index, None);
                            table.totals_labels.insert(index, None);
                        }
                        for key in table.sorted.iter_mut().filter(|key| key.column >= start as u32) {
                            key.column += count;
                        }
                    } else {
                        table.sorted.retain(|key| !gone.contains(&(key.column as usize)));
                        for key in table.sorted.iter_mut().filter(|key| key.column as usize >= gone.end) {
                            key.column -= count;
                        }
                        table.columns.drain(gone.clone());
                        table.column_formulas.drain(gone.clone());
                        table.column_formats.drain(gone.clone());
                        table.column_ids.drain(gone.clone());
                        table.totals_formulas.drain(gone.clone());
                        table.totals_functions.drain(gone.clone());
                        table.totals_labels.drain(gone);
                        table.opaque = table.column_formulas.iter().any(Option::is_some);
                    }
                    if let Some(filter) = &mut table.filter {
                        let after = cells.last().column();
                        let kept = filter.columns.len();
                        if !inserting_column {
                            filter.columns.retain(|col, _| !(column..=after).contains(col));
                        }
                        if filter.columns.len() != kept {
                            // Run the remaining criteria on their old columns before moving them.
                            filter.filtered_rows = crate::filter::apply(
                                host, filter, host.styles(), calc_engine::DetachedReadPolicy::DisplayedValues,
                            )?;
                        }
                        filter.move_columns(|col| match inserting_column {
                            true if col >= column => Some(col + count),
                            false if col > after => Some(col - count),
                            false if col >= column => None,
                            _ => Some(col),
                        });
                    }
                }
                TableChange::Resize { area, .. } => {
                    if old.axis_opaque {
                        return Err(refusal(
                            "This imported table has calculated columns or other metadata whose resizing is unavailable",
                        ));
                    }
                    // Excel does nothing, not even a calculation (16.0.20729, engine case ms-columncalc-resize).
                    if area == old.area {
                        return Ok(Vec::new());
                    }
                    bounds(host, area, Some(&old.part))?;
                    // Excel's rule: the header stays in its row, and the new area overlaps the old one.
                    if area.first().row() != old.area.first().row() || area.intersection(old.area).is_none() {
                        return Err(refusal("Keep the table's first row, and some of its columns, when resizing"));
                    }
                    // For each column of the new area, its place in the table as it was.
                    let places: Vec<Option<usize>> = (area.first().column()..=area.last().column())
                        .map(|column| column_index(&old, column).ok())
                        .collect();
                    table.insert_row &= area.row_count() == old.area.row_count();
                    if area.row_count() <= old.header_rows + old.totals_rows {
                        return Err(refusal("Keep at least one data row"));
                    }
                    rewrite_totals = old.totals_rows > 0 && old.area.last().row() != area.last().row();
                    table.area = area;
                    table.columns = if table.header_rows > 0 {
                        header_names(host, area, &replaced(&places, &old.columns, |name| Some(name.clone())))?
                    } else {
                        let mut free = calc_doc_model::FreeColumnNames::new(places.iter().flatten().map(|place| &old.columns[*place]));
                        places.iter().map(|place| place.map_or_else(|| free.take(), |place| old.columns[place].clone())).collect()
                    };
                    // Formulas follow a column that gets another name, and lose one that leaves (Excel 16.0.20625).
                    // `[Count ]` meant Count until a column called exactly so came, and goes on meaning it.
                    let columns = table.columns.clone();
                    let now = |name: &str| {
                        let place = calc_fml::reference::column_index(&old.columns, name)?;
                        let Some(index) = places.iter().position(|held| *held == Some(place)) else { return Some(None) };
                        let same = columns[index] == old.columns[place] && calc_fml::reference::column_index(&columns, name) == Some(index);
                        (!same).then(|| Some(columns[index].clone()))
                    };
                    let follow = |at: Option<CellKey>, source: &str| {
                        let inside = at.is_some_and(|at| old.area.contains(at));
                        calc_fml::reference::change_table_columns(source, &old.display_name, inside, &now)
                            .map(|next| next.unwrap_or_else(|| source.to_owned()))
                            .map_err(refusal)
                    };
                    if columns != old.columns {
                        rename_references(host, &mut tables, &follow, &mut edits)?;
                    }
                    table.column_formulas = replaced(&places, &tables[index].column_formulas, Clone::clone);
                    table.column_formats = replaced(&places, &old.column_formats, Clone::clone);
                    table.column_ids = places.iter().map(|place| place.map_or_else(|| table.new_column_id(), |place| old.column_ids[place])).collect();
                    // A total row that shows has the formulas as they read now.
                    table.totals_formulas = places.iter().map(|place| {
                        let at = CellKey::new(old.sheet, old.area.last().row(), old.area.first().column() + (*place)? as u32).ok()?;
                        Some(follow(Some(at), &host.model().totals_formula(&old, (*place)?)?))
                    }).map(Option::transpose).collect::<Result<_, _>>()?;
                    table.totals_functions = replaced(&places, &old.totals_functions, Clone::clone);
                    table.totals_labels = replaced(&places, &old.totals_labels, Clone::clone);
                    table.sorted = old.sorted.iter().filter_map(|key| {
                        let column = places.iter().position(|place| *place == Some(key.column as usize))? as u32;
                        Some(calc_doc_model::SortedKey { column, ..key.clone() })
                    }).collect();
                    table.opaque = table.column_formulas.iter().any(Option::is_some);
                    // What stands beside the total row is the total of a new column.
                    for index in (0..table.columns.len()).filter(|index| places[*index].is_none() && old.totals_rows > 0 && !rewrite_totals) {
                        let at = CellKey::new(table.sheet, area.last().row(), area.first().column() + index as u32).unwrap();
                        if let Some(input) = host.model().cell(at) {
                            keep_total(host, &mut edits, &mut table, index, at, Some(input.clone()));
                        }
                    }
                    // A name that Excel gave a blank header goes with its column (16.0.20625, 25 December 2026).
                    for (place, name) in old.columns.iter().enumerate().filter(|(place, _)| old.header_rows > 0 && !places.contains(&Some(*place))) {
                        if name.strip_prefix("Column").is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|digit| digit.is_ascii_digit())) {
                            let at = CellKey::new(old.sheet, old.area.first().row(), old.area.first().column() + place as u32).unwrap();
                            edits.push(CellEdit::Clear { area: GridArea::cell(at) });
                        }
                    }
                    if table.header_rows > 0 {
                        for (i, name) in table.columns.iter().enumerate() {
                            if places[i].is_none_or(|place| old.columns[place] != *name) {
                                edits.push(CellEdit::Set {
                                    at: CellKey::new(
                                        table.sheet,
                                        area.first().row(),
                                        area.first().column() + i as u32,
                                    )
                                    .unwrap(),
                                    input: text(name),
                                });
                            }
                        }
                    }
                    if old.totals_rows > 0 && old.area.last().row() != area.last().row() {
                        // A column that leaves the table keeps its cells.
                        for col in old.area.first().column().max(area.first().column())..=old.area.last().column().min(area.last().column()) {
                            edits.push(CellEdit::Clear {
                                area: GridArea::cell(
                                    CellKey::new(old.sheet, old.area.last().row(), col).unwrap(),
                                ),
                            });
                        }
                    }
                    let first_new_row = old.area.last().row() - old.totals_rows + 1;
                    for i in 0..table.columns.len() {
                        if table.column_formulas[i].is_some() {
                            // What stood under the table stays as it is (Excel 16.0.20729, engine cases ms-expand-*).
                            // The total row that stood there has moved on.
                            let fills = |at: CellKey| host.model().cell(at).is_none() || old.area.contains(at);
                            column_writes(host, &table, i, first_new_row, fills, &mut edits)?;
                        }
                    }
                    let bottom = table.area.last().row() - table.totals_rows;
                    // The rules of a column that leaves the table stay as they are.
                    let kept = old.area.intersection(GridArea::new(area.first(), CellKey::new(old.sheet, area.last().row().max(old.area.last().row()), area.last().column()).unwrap()).unwrap());
                    edits.extend(column_rules(host, &Table { area: kept.unwrap_or(old.area), ..old.clone() }, bottom)?);
                    if bottom >= first_new_row {
                        // The row that a table without data shows becomes one of its rows.
                        if host.model().table_is_empty(&old) {
                            edits.extend(empty_row_filled(host, &table, |_| false)?);
                        }
                        edits.extend(crate::table_formats::new_rows(host, host.styles(), &table, first_new_row, bottom)?);
                        edits.extend(total_formats(host, &old, area));
                        reach_joined_rows(host, &old, &mut table, i64::from(bottom + 1 - first_new_row), &mut edits);
                    } else if bottom + 1 < first_new_row {
                        // What reads all rows follows a table that gets shorter as well (Excel 16.0.20729, engine case
                        // ms-columncalc-shrink).
                        reach_joined_rows(host, &old, &mut table, -i64::from(first_new_row - bottom - 1), &mut edits);
                    }
                }
                TableChange::Options {
                    headers,
                    totals,
                    style,
                    row_stripes,
                    column_stripes,
                    first_column,
                    last_column,
                    ..
                } => {
                    if old.axis_opaque
                        && (headers != (old.header_rows > 0) || totals != (old.totals_rows > 0))
                    {
                        return Err(refusal(
                            "This imported table's header and total metadata is preserved",
                        ));
                    }
                    if !style.is_empty()
                        && !host.has_table_style(&style)
                        && old.style.name.as_deref() != Some(style.as_str())
                    {
                        return Err(refusal("Choose a supported table style"));
                    }
                    let (mut top, mut bottom) = (old.area.first().row(), old.area.last().row());
                    if headers != (old.header_rows > 0) {
                        if headers {
                            top = top.checked_sub(1).filter(|r| *r > 0).ok_or_else(|| {
                                refusal("There is no row available above the data for headers")
                            })?;
                            for (i, name) in table.columns.iter().enumerate() {
                                let at = CellKey::new(
                                    table.sheet,
                                    top,
                                    table.area.first().column() + i as u32,
                                )
                                .unwrap();
                                if host.model().cell(at).is_some()
                                    && !matches!(host.model().cell(at),Some(CellInput::Text(t))if t.text().to_string_lossy()==*name)
                                {
                                    return Err(refusal(
                                        "Clear the row above the table before showing its headers",
                                    ));
                                }
                                edits.push(CellEdit::Set {
                                    at,
                                    input: text(name),
                                });
                            }
                        } else {
                            // The names leave the cells and come back with the row (Excel 16.0.20625, 25 December 2026).
                            let end = CellKey::new(table.sheet, top, table.area.last().column()).unwrap();
                            edits.push(CellEdit::Clear { area: GridArea::new(table.area.first(), end).unwrap() });
                            top += 1;
                            table.filter = None;
                        }
                        table.header_rows = u32::from(headers);
                    }
                    if totals != (old.totals_rows > 0) {
                        rewrite_totals = totals;
                        if !totals {
                            for (place, kept) in tables[index].totals_formulas.iter_mut().enumerate() {
                                *kept = host.model().totals_formula(&old, place);
                            }
                        }
                        // Where the cells below can't move, the row is used when it is empty, and left empty after it.
                        match total_row_shifts(host, &mut tables, index, &old, totals) {
                            Ok(moved) => {
                                edits.extend(moved);
                                total_row_given = true;
                            }
                            Err(reason) if totals && row_below_filled(host, &old) => return Err(reason),
                            Err(_) => {}
                        }
                        table.totals_formulas.clone_from(&tables[index].totals_formulas);
                        table.column_formulas.clone_from(&tables[index].column_formulas);
                        if totals {
                            bottom = bottom
                                .checked_add(1)
                                .filter(|r| *r <= calc_value::MAX_ROWS)
                                .ok_or_else(|| refusal("There is no row available for totals"))?;
                            default_totals(&mut table);
                        } else {
                            for col in (old.area.first().column()..=old.area.last().column()).filter(|_| !total_row_given) {
                                edits.push(CellEdit::Clear {
                                    area: GridArea::cell(
                                        CellKey::new(old.sheet, bottom, col).unwrap(),
                                    ),
                                });
                            }
                            bottom -= 1;
                        }
                        table.totals_rows = u32::from(totals);
                    }
                    table.area = GridArea::new(
                        CellKey::new(table.sheet, top, table.area.first().column()).unwrap(),
                        CellKey::new(table.sheet, bottom, table.area.last().column()).unwrap(),
                    )
                    .unwrap();
                    table.style = TableStyle {
                        name: (!style.is_empty()).then_some(style),
                        row_stripes,
                        column_stripes,
                        first_column,
                        last_column,
                    };
                }
                TableChange::Total {
                    column, function, ..
                } => {
                    if old.axis_opaque || old.totals_rows == 0 {
                        return Err(refusal("Show an editable total row first"));
                    }
                    let i = column
                        .checked_sub(old.area.first().column())
                        .filter(|i| *i < old.area.column_count())
                        .ok_or_else(|| refusal("Choose a table column"))?
                        as usize;
                    if !matches!(
                        function.as_str(),
                        "" | "sum"
                            | "average"
                            | "count"
                            | "countNums"
                            | "min"
                            | "max"
                            | "stdDev"
                            | "var"
                    ) {
                        return Err(refusal("Choose a supported total function"));
                    }
                    rewrite_totals = true;
                    total_column = Some(i);
                    let at = CellKey::new(old.sheet, old.area.last().row(), column).expect("a cell of the table");
                    total_takes_format(host, &mut edits, at, &function)?;
                    table.totals_functions[i] = (!function.is_empty()).then_some(function);
                    table.totals_labels[i] = None;
                    table.totals_formulas[i] = None;
                }
                TableChange::Words { comment, title, description, .. } => {
                    table.words = calc_doc_model::TableWords { comment, title, description };
                }
                TableChange::Rename { name, .. } => {
                    if name == old.name {
                        return Ok(Vec::new());
                    }
                    if old.axis_opaque {
                        return Err(refusal(
                            "This imported table's metadata is preserved; renaming it is unavailable",
                        ));
                    }
                    if name.is_empty()
                        || name.chars().count() > 255
                        || tables
                            .iter()
                            .any(|t| t.part != old.part && table_has_name(t, &name))
                    {
                        return Err(refusal("Choose a unique Excel table name"));
                    }
                    let display_name = derived_display_name(host, &tables, Some(&old.part), &name);
                    if display_name != old.display_name {
                        rename_references(
                            host,
                            &mut tables,
                            &|_, source| match calc_fml::reference::rename_table(source, &old.display_name, &display_name) {
                                Ok(next) => Ok(next.unwrap_or_else(|| source.to_owned())),
                                Err(reason) => Err(refusal(reason)),
                            },
                            &mut edits,
                        )?;
                        table = tables[index].clone();
                    }
                    edits.extend(pivots_follow(host, &old, Some(&display_name))?);
                    table.name = name;
                    table.display_name = display_name;
                }
                TableChange::RenameColumn { column, name, .. } => {
                    if old.axis_opaque {
                        return Err(refusal(
                            "This imported table's column metadata is preserved",
                        ));
                    }
                    let i = column_index(&old, column)?;
                    if !column_name_allowed(&name)
                        || old
                            .columns
                            .iter()
                            .enumerate()
                            .any(|(j, c)| j != i && calc_value::workbook_names_equal(c, &name))
                    {
                        return Err(refusal(
                            "Use a nonempty, unique column name of at most 255 UTF-16 units",
                        ));
                    }
                    if name == old.columns[i] {
                        return Ok(Vec::new());
                    }
                    rename_references(
                        host,
                        &mut tables,
                        &|at, source| renamed(host, at, source, &old.display_name, &old.columns, &old.columns[i], &name),
                        &mut edits,
                    )?;
                    table = tables[index].clone();
                    table.columns[i] = name.clone();
                    if table.header_rows > 0 {
                        edits.push(CellEdit::Set {
                            at: CellKey::new(table.sheet, table.area.first().row(), column)
                                .unwrap(),
                            input: text(&name),
                        });
                    }
                }
                TableChange::CalculatedColumn {
                    column, formula, ..
                } => {
                    if old.axis_opaque {
                        return Err(refusal(
                            "This imported table's calculated metadata is preserved",
                        ));
                    }
                    let i = column_index(&old, column)?;
                    let formula = formula.map(|s| s.strip_prefix('=').unwrap_or(&s).to_owned());
                    if let Some(source) = &formula {
                        let parsed = calc_fml::parse_formula(source);
                        if source.encode_utf16().count() > 8192
                            || parsed.expression().is_none()
                            || !parsed.diagnostics().is_empty()
                        {
                            return Err(refusal(
                                "Enter a complete supported column formula of at most 8192 UTF-16 units",
                            ));
                        }
                    }
                    // `[@Qty]` is stored as a file holds it, as an entry in the column is.
                    let first = CellKey::new(table.sheet, table.area.first().row(), table.area.first().column())
                        .unwrap();
                    let mut dynamic = false;
                    table.column_formulas[i] = formula.map(|source| {
                        let Ok(formula) = formula_text(&source) else { return source };
                        let stored = crate::shown::stored_references(host.model(), first, &formula).unwrap_or(formula);
                        let named = |qualifier: Option<&str>, name: &str| {
                            calc_doc::name_meant(host.model(), Some(table.sheet), qualifier, name, |_, _| None)
                        };
                        match calc_doc::file_form_with_lookup(&stored, &named, &[]) {
                            Ok(form) => {
                                dynamic = form.dynamic;
                                ExcelText::from_utf16_code_units(form.text).to_string_lossy()
                            }
                            Err(_) => stored.text().to_string_lossy(),
                        }
                    });
                    table.opaque = table.column_formulas.iter().any(Option::is_some);
                    if table.column_formulas[i].is_some() {
                        column_writes(
                            host,
                            &table,
                            i,
                            table.area.first().row() + table.header_rows,
                            // The rows that the table's filter hides keep what they have (Excel 16.0.20729, engine case
                            // ms-columncalc-filter).
                            |at| old.filter.as_ref().is_none_or(|filter| !filter.filtered_rows.contains(&at.row())),
                            &mut edits,
                        )?;
                        // A formula that may give an array does so in each cell, #SPILL! in a table when it is larger than
                        // one (Excel 16.0.20729, engine case ms-columncalc-spill).
                        for edit in edits.iter_mut().filter(|_| dynamic) {
                            if let CellEdit::Set { input: CellInput::Formula(formula), .. } = edit {
                                *formula = FormulaText::with_form(formula.text().clone(), calc_doc_model::FormulaForm::Dynamic)
                                    .map_err(|_| refusal("Enter a column formula"))?;
                            }
                        }
                    }
                }
                _ => unreachable!(),
            }
            if !shifting_rows {
                // What stood in the place of a total row has given way.
                let end = if total_row_given { old.area.last().min(table.area.last()) } else { table.area.last() };
                bounds(host, GridArea::new(table.area.first(), end).unwrap(), Some(&old.part))?;
            }
            if table.totals_rows > 0 {
                let moved =
                    old.totals_rows == 0 || old.area.last().row() != table.area.last().row();
                if moved
                    && !shifting_rows
                    && !total_row_given
                    && (table.area.first().column()..=table.area.last().column()).any(|c| {
                        host.model()
                            .cell(CellKey::new(table.sheet, table.area.last().row(), c).unwrap())
                            .is_some()
                    })
                {
                    return Err(refusal(
                        "Clear the destination row before moving or adding totals",
                    ));
                }
                if rewrite_totals {
                    if total_column.is_none() && old.totals_rows > 0 {
                        for i in 0..old.columns.len() {
                            let at = CellKey::new(
                                old.sheet,
                                old.area.last().row(),
                                old.area.first().column() + i as u32,
                            )
                            .unwrap();
                            if !is_total(&old, i, host.model().cell(at)) {
                                return Err(refusal(
                                    "The existing total row contains custom cells that cannot be moved",
                                ));
                            }
                        }
                    }
                    if (0..table.columns.len()).filter(|i| total_column.is_none_or(|c| c == *i)).any(|i| !supported_total(&table, i)) {
                        return Err(refusal("This imported total function cannot be rewritten"));
                    }
                    total_writes(&table, &mut edits, total_column);
                }
            }
            if table.header_rows > 0 && (!shifting_cells || table.filter.is_some()) {
                let area = GridArea::new(
                    table.area.first(),
                    CellKey::new(
                        table.sheet,
                        table.area.last().row() - table.totals_rows,
                        table.area.last().column(),
                    )
                    .unwrap(),
                )
                .unwrap();
                let mut filter = table.filter.take().unwrap_or_else(|| AutoFilter::new(area));
                filter.area = area;
                filter
                    .columns
                    .retain(|c, _| *c >= area.first().column() && *c <= area.last().column());
                filter
                    .filtered_rows
                    .retain(|r| *r > area.first().row() && *r <= area.last().row());
                // A table shift settles filters before the values move from their old coordinates. Another size applies no
                // filter again: the rows it hides stay hidden, and new ones show (Excel 16.0.20729, engine cases
                // ms-filterresize-*).
                if !shifting_cells
                    && !filter.unsupported
                    && old.filter.as_ref().is_none_or(|f| f.area != filter.area && f.columns != filter.columns)
                {
                    filter.filtered_rows = crate::filter::apply(
                        host,
                        &filter,
                        host.styles(),
                        calc_engine::DetachedReadPolicy::DisplayedValues,
                    )?;
                }
                table.filter = Some(filter);
            }
            tables[index] = table;
        }
    }
    if tables != host.model().definitions().tables() {
        query_ranges_follow(host, &tables, &mut edits);
        edits.push(CellEdit::Tables(tables));
    }
    Ok(edits)
}
/// The data validation and conditional formats of a table that gets longer, down to the row `bottom`: a rule on all
/// data cells of a column goes on in its new cells, and one that already covers them stays (Excel 16.0.20625,
/// dc-7agsh). A new cell that has a validation of its own keeps it.
fn column_rules(host: &HostState, old: &Table, bottom: u32) -> Result<Vec<CellEdit>, String> {
    let (first, last) = (old.area.first().row() + old.header_rows, old.area.last().row() - old.totals_rows);
    if bottom <= last || first > last {
        return Ok(Vec::new());
    }
    let column = |column, top, bottom| {
        GridArea::new(CellKey::new(old.sheet, top, column).unwrap(), CellKey::new(old.sheet, bottom, column).unwrap()).unwrap()
    };
    // The new cells of the columns that `areas` cover, without those it has.
    let missing = |areas: &[GridArea]| -> Vec<GridArea> {
        (old.area.first().column()..=old.area.last().column())
            .filter(|&at| crate::copy_metadata::subtract_all(vec![column(at, first, last)], areas).is_empty())
            .flat_map(|at| crate::copy_metadata::subtract_all(vec![column(at, last + 1, bottom)], areas))
            .collect()
    };
    // An area that ends at the last data row gets longer; the others are added after the rule's own, whose first cell
    // stays the one its formulas count from.
    let longer = |areas: &mut Vec<GridArea>, added: Vec<GridArea>| {
        for new in added {
            let whole = areas.iter_mut().find(|area| {
                area.last().row() + 1 == new.first().row()
                    && area.first().column() == new.first().column()
                    && area.last().column() == new.last().column()
            });
            match whole {
                Some(area) => *area = GridArea::new(area.first(), new.last()).unwrap(),
                None => areas.push(new),
            }
        }
    };
    let mut edits = Vec::new();
    let definitions = host.model().definitions();
    let mut rules = definitions.validations(old.sheet).to_vec();
    let held: Vec<GridArea> = rules.iter().flat_map(|rule| crate::copy_metadata::areas(rule, old.sheet)).collect();
    for rule in &mut rules {
        let mut areas = crate::copy_metadata::areas(rule, old.sheet);
        let added = crate::copy_metadata::subtract_all(missing(&areas), &held);
        if !added.is_empty() && areas.len() == rule.areas.len() {
            longer(&mut areas, crate::copy_metadata::merge(added));
            rule.areas = crate::copy_metadata::tuples(&areas);
        }
    }
    if rules != definitions.validations(old.sheet) {
        edits.push(CellEdit::Validations { sheet: old.sheet, rules });
    }
    let mut rules = definitions.conditional_rules(old.sheet).to_vec();
    for rule in &mut rules {
        let added = missing(&rule.areas);
        if !added.is_empty() {
            longer(&mut rule.areas, crate::copy_metadata::merge(added));
        }
    }
    if rules != definitions.conditional_rules(old.sheet) {
        edits.push(CellEdit::ConditionalRules { sheet: old.sheet, rules });
    }
    Ok(edits)
}

/// Whether a row that an entry form or a card adds to `table` calculates the column `index`: the column has a formula of its
/// own, or none is recorded and its last rows (five at most) all hold the same one.
pub fn new_row_calculates(host: &HostState, table: &Table, index: usize) -> bool {
    table.column_formulas.get(index).is_some_and(Option::is_some) || repeated_formula(host, table, index).is_some()
}

/// The formula that the last rows of a column without a formula of its own have in common, as the last row holds it.
fn repeated_formula(host: &HostState, table: &Table, index: usize) -> Option<(CellKey, FormulaText)> {
    let (first, last) = (table.area.first().row() + table.header_rows, table.area.last().row().checked_sub(table.totals_rows)?);
    let at = |row| CellKey::new(table.sheet, row, table.area.first().column() + index as u32).ok();
    let formula = |at: CellKey| match host.model().cell(at) {
        Some(CellInput::Formula(formula)) if host.model().definitions().array(at).is_none() => Some(formula),
        _ => None,
    };
    if first > last {
        return None;
    }
    let end = at(last)?;
    let model = formula(end)?;
    let same = |row| Some(calc_engine::relocate_formula(host.model(), model, end, at(row)?)?.text() == formula(at(row)?)?.text());
    (first.max(last.saturating_sub(4))..last).all(|row| same(row) == Some(true)).then(|| (end, model.clone()))
}

/// What the new last row of `table`, which `edits` add and fill, takes from the row above it where the table itself says
/// nothing: a formula that the column repeats, the number format, and the data validation of a rule that covers only a part
/// of the column. With `joined` the row was there already and only joined the table; one that was inserted has its format.
/// A row that a person types under a table is Excel's own case, not this one.
pub fn new_row_follows(host: &HostState, table: &Table, joined: bool, edits: &mut Vec<CellEdit>) {
    let last = table.area.last().row() - table.totals_rows;
    let mut rules = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::Validations { sheet, rules } if *sheet == table.sheet => Some(rules.clone()),
        _ => None,
    }).unwrap_or_else(|| host.model().definitions().validations(table.sheet).to_vec());
    let held = rules.clone();
    for index in 0..table.columns.len() {
        let column = table.area.first().column() + index as u32;
        let (Ok(like), Ok(at)) = (CellKey::new(table.sheet, last, column), CellKey::new(table.sheet, last + 1, column)) else { continue };
        if table.column_formulas[index].is_none()
            && put(edits, at).flatten().is_none()
            && let Some((from, formula)) = repeated_formula(host, table, index)
            && let Some(formula) = calc_engine::relocate_formula(host.model(), &formula, from, at)
        {
            edits.push(CellEdit::Set { at, input: CellInput::Formula(formula) });
        }
        let general = |code: Option<&str>| code.is_none_or(|code| code.eq_ignore_ascii_case("General"));
        let own = table.column_formats.get(index).copied().flatten()
            .and_then(|id| host.styles().differential_formats.get(id as usize)).is_some_and(|format| format.number_format.is_some());
        if joined && !own && general(host.number_format(at)) && !general(host.number_format(like)) {
            edits.push(CellEdit::SetFormat { at, format: Some(host.cell_style(like)) });
        }
        let covers = |rule: &calc_doc_model::Validation, at: CellKey| rule.areas.iter()
            .any(|&(top, left, bottom, right)| (top..=bottom).contains(&at.row()) && (left..=right).contains(&at.column()));
        if !rules.iter().any(|rule| covers(rule, at))
            && let Some(rule) = rules.iter_mut().find(|rule| covers(rule, like))
        {
            let longer = rule.areas.iter_mut().find(|area| (area.1, area.2, area.3) == (column, like.row(), column));
            match longer {
                Some(area) => area.2 = at.row(),
                None => rule.areas.push((at.row(), column, at.row(), column)),
            }
        }
    }
    if rules != held {
        edits.push(CellEdit::Validations { sheet: table.sheet, rules });
    }
}

/// The table that `entered` stands under or beside, and the rows or the columns that would join it: `entered` starts
/// right under its last row within its columns, or reaches past its last column within its rows. With `over`, `entered`
/// starts in the table and reaches past its last row, and these rows are the ones that join. Cells that stand out on
/// another side join nothing (Excel 16.0.20625, 25 December 2026, dc-p1ef1.5).
pub(crate) fn beside(host: &HostState, entered: GridArea, over: bool) -> Option<(&Table, GridArea)> {
    let (at, end) = (entered.first(), entered.last());
    host.model().definitions().tables().iter().filter(|table| table.sheet == at.sheet()).find_map(|table| {
        let (first, last) = (table.area.first(), table.area.last());
        let under = if over {
            table.area.contains(at) && end.row() > last.row()
        } else {
            at.row() == last.row() + 1 && at.column() >= first.column() && end.column() <= last.column()
        };
        let right = !over && at.column() >= first.column() && at.column() <= last.column() + 1 && end.column() > last.column()
            && at.row() >= first.row() && end.row() <= last.row();
        let added = if under {
            (CellKey::new(at.sheet(), last.row() + 1, first.column()), CellKey::new(at.sheet(), end.row(), last.column()))
        } else if right {
            (CellKey::new(at.sheet(), first.row(), last.column() + 1), CellKey::new(at.sheet(), last.row(), end.column()))
        } else {
            return None;
        };
        Some((table, GridArea::new(added.0.ok()?, added.1.ok()?).ok()?))
    })
}

/// The one area that `parts`, entered together, make up; `None` when they lie apart.
pub(crate) fn entered_area(parts: impl Iterator<Item = GridArea> + Clone) -> Option<GridArea> {
    let first = parts.clone().next()?;
    let whole = parts.clone().try_fold(first, |whole, part| {
        let (start, end) = (whole.first(), whole.last());
        (part.first().sheet() == start.sheet()).then_some(())?;
        let top = CellKey::new(start.sheet(), start.row().min(part.first().row()), start.column().min(part.first().column())).ok()?;
        let bottom = CellKey::new(start.sheet(), end.row().max(part.last().row()), end.column().max(part.last().column())).ok()?;
        GridArea::new(top, bottom).ok()
    })?;
    let cells = |area: GridArea| u64::from(area.row_count()) * u64::from(area.column_count());
    (parts.map(cells).sum::<u64>() == cells(whole)).then_some(whole)
}

/// The cells of `entered` that are not in the table it starts in.
pub(crate) fn outside(host: &HostState, entered: GridArea) -> Vec<GridArea> {
    match host.model().definitions().tables().iter().find(|table| table.area.contains(entered.first())) {
        Some(table) => entered.subtract(table.area),
        None => vec![entered],
    }
}

/// A formula entered in one cell right under a table makes a total row there with nothing in its other cells (Excel
/// 16.0.20625, 25 December 2026, table-follow.tsv), also one that does not read the table (Excel 16.0.20729, engine
/// cases ms-tableentry-*).
fn total_row_entered(host: &HostState, table: &Table, entered: GridArea, grown: GridArea) -> Option<Vec<CellEdit>> {
    let at = entered.first();
    let Some(input @ CellInput::Formula(_)) = host.model().cell(at) else { return None };
    if entered != GridArea::cell(at) || at.row() != table.area.last().row() + 1 || table.totals_rows > 0 {
        return None;
    }
    let mut tables = host.model().definitions().tables().to_vec();
    let own = tables.iter_mut().find(|own| own.part == table.part)?;
    let columns = own.columns.len();
    (own.area, own.totals_rows) = (grown, 1);
    (own.totals_functions, own.totals_labels, own.totals_formulas) = (vec![None; columns], vec![None; columns], vec![None; columns]);
    let mut edits = Vec::new();
    keep_total(host, &mut edits, own, (at.column() - table.area.first().column()) as usize, at, Some(input.clone()));
    edits.insert(0, CellEdit::Tables(tables));
    Some(edits)
}

/// Excel's table AutoExpansion after values are typed or pasted into blank cells beside a table (m5 tbl-type-below,
/// tbl-type-right-header; m7 tbl-col-type-right, tbl-col-type-header-right): the rows or columns that [`beside`] gives
/// join the table. A new column whose header cell is blank is named after its left neighbour
/// (`calc_doc_model::added_column_name`, m7). A table with a totals row takes in columns only: rows join it through
/// [`totals_give_way`]. A new row or column with any other cell filled does not join (Excel 16.0.20625, 25 December
/// 2026); nor does one the resize refuses. With `over`, the edits belong to the undo step of the paste, else they are a step of their own.
pub(crate) fn auto_expansion(host: &HostState, entered: GridArea, over: bool) -> Option<Vec<CellEdit>> {
    let (table, added) = beside(host, entered, over)?;
    let columns = added.last().column() > table.area.last().column();
    if table.totals_rows != 0 && !columns || table.header_rows > 1 || table.axis_opaque {
        return None;
    }
    let (first, last) = (table.area.first(), table.area.last());
    if host
        .model()
        .cells(added)
        .into_iter()
        .flatten()
        .any(|(cell, _)| !entered.contains(cell))
    {
        return None;
    }
    let grown = GridArea::new(first, added.last()).ok()?;
    if let Some(edits) = total_row_entered(host, table, entered, grown) {
        return Some(edits);
    }
    let mut edits = prepare(
        host,
        host.revision().get(),
        TableChange::Resize {
            part: table.part.clone(),
            area: grown,
        },
    )
    .ok()?;
    // A pivot cache whose worksheet range is exactly the table's range grows with it (ui28 add-row: Source!A1:E37
    // became A1:E38 when a row typed under SalesTable joined it).
    let pivots = host.model().definitions().pivots();
    let mut next = (**pivots).clone();
    let mut moved = false;
    for cache in next.caches.caches.values_mut() {
        if cache.source_type != "worksheet" || cache.source_name.is_some() {
            continue;
        }
        let Some(any) = pivots.tables().find(|t| t.cache_id == cache.id) else {
            continue;
        };
        if crate::pivot::source_area(host, cache, any.area.first()).ok() == Some(table.area) {
            std::sync::Arc::make_mut(cache).source_range = Some(format!(
                "{}:{}",
                crate::chart::cell_a1(grown.first()),
                crate::chart::cell_a1(grown.last())
            ));
            moved = true;
        }
    }
    if moved {
        edits.push(CellEdit::Pivots(std::sync::Arc::new(next)));
    }
    // What was entered in a column with a formula stays there.
    let data = first.row() + table.header_rows;
    edits.retain(|edit| !matches!(edit, CellEdit::Set { at, .. }
        if at.row() >= data && entered.contains(*at) && added.contains(*at) && host.model().cell(*at).is_some()));
    for column in (last.column() + 1..=added.last().column()).filter(|_| table.header_rows > 0) {
        let header = CellKey::new(first.sheet(), first.row(), column).ok()?;
        let formula = matches!(host.model().cell(header), Some(CellInput::Formula(_)));
        if host.model().cell(header).is_some() && !formula {
            continue;
        }
        let place = (column - first.column()) as usize;
        let grown = edits.iter_mut().find_map(|edit| match edit {
            CellEdit::Tables(tables) => tables.iter_mut().find(|t| t.part == table.part),
            _ => None,
        })?;
        // The names after it are its own or not given yet.
        let mut others = grown.columns.clone();
        others.remove(place);
        // Of a formula Excel takes the text it has before it is calculated (Excel 16.0.20729, engine case entrytable-right).
        let name = if !formula {
            calc_doc_model::added_column_name(&others, place)
        } else if others.iter().any(|other| other == "0") {
            calc_doc_model::numbered_duplicate("0", &others)
        } else {
            "0".to_owned()
        };
        grown.columns[place] = name.clone();
        for edit in &mut edits {
            if let CellEdit::Set { at, input } = edit && *at == header {
                *input = text(&name);
            }
        }
    }
    Some(edits)
}

/// Whether `entered` starts in the total row of a table, which gives way to it also with AutoExpansion off (Excel
/// 16.0.20625, 25 December 2026, table-edges.tsv).
pub fn in_total_row(host: &HostState, entered: GridArea) -> bool {
    let at = entered.first();
    host.model().definitions().tables().iter().any(|table| table.totals_rows == 1 && table.area.contains(at) && at.row() == table.area.last().row())
}

/// The table with its total row under `entered`, which starts in it and passes its last row, where nothing is in the way.
pub(crate) fn total_row_lower(host: &HostState, entered: GridArea) -> Option<TableChange> {
    let (table, added) = beside(host, entered, true)?;
    let (first, last) = (table.area.first(), table.area.last());
    if table.totals_rows != 1 || entered.first().row() < first.row() + table.header_rows {
        return None;
    }
    let grown = GridArea::new(first, CellKey::new(first.sheet(), added.last().row() + 1, last.column()).ok()?).ok()?;
    if grown.subtract(table.area).into_iter().any(|area| host.model().cells(area).into_iter().flatten().next().is_some()) {
        return None;
    }
    Some(TableChange::Resize { part: table.part.clone(), area: grown })
}

/// The formats of the total row of `old`, which goes down with it to the last row of `area`.
fn total_formats(host: &HostState, old: &Table, area: GridArea) -> impl Iterator<Item = CellEdit> {
    let columns = (old.totals_rows > 0).then(|| area.first().column()..=area.last().column());
    columns.into_iter().flatten().map(move |column| {
        let cell = |row| CellKey::new(old.sheet, row, column).expect("a cell of the total row");
        CellEdit::SetFormat { at: cell(area.last().row()), format: Some(host.cell_style(cell(old.area.last().row()))) }
    })
}

/// Has the total row of a table give way to a paste or fill into `entered`, which starts in the table above or on that
/// row and reaches past it: the rows join the table, and the total row stands under them, in the same undo step
/// (Excel 16.0.20625, 25 December 2026, dc-p1ef1.5). `edits` are those of the paste. Returns whether a table changed.
pub fn totals_give_way(host: &HostState, entered: GridArea, edits: &mut Vec<CellEdit>) -> bool {
    if edits.iter().any(|edit| matches!(edit, CellEdit::Tables(_))) {
        return false;
    }
    let Some(change) = total_row_lower(host, entered) else { return false };
    let TableChange::Resize { part, .. } = &change else { return false };
    let part = part.clone();
    let Ok(mut resized) = prepare(host, host.revision().get(), change) else { return false };
    let old = host.model().definitions().tables().iter().find(|table| table.part == part);
    // The formats of a paste stand in a style table of their own.
    let own = edits.iter().enumerate().rev().find_map(|(at, edit)| match edit {
        CellEdit::Styles(styles) => Some((at, std::sync::Arc::clone(styles))),
        _ => None,
    });
    if let Some((at, styles)) = own {
        resized.retain(|edit| !matches!(edit, CellEdit::Styles(_) | CellEdit::SetFormat { .. }));
        // The formats of the new rows are added to it.
        let grown = resized.iter().find_map(|edit| match edit {
            CellEdit::Tables(tables) => tables.iter().find(|table| table.part == part),
            _ => None,
        });
        if let Some((old, grown)) = old.zip(grown) {
            let rows = (old.area.last().row(), grown.area.last().row() - 1);
            let Ok(mut formats) = crate::table_formats::new_rows(host, &styles, grown, rows.0, rows.1) else { return false };
            formats.retain(|edit| matches!(edit, CellEdit::Styles(_)) || matches!(edit, CellEdit::SetFormat { at, .. } if !entered.contains(*at)));
            formats.extend(total_formats(host, old, grown.area));
            edits.splice(at + 1..at + 1, formats);
        }
    }
    edits.splice(0..0, resized);
    true
}

/// What makes room under a table for a paste or fill into `entered`, which starts in the table and passes its last row,
/// when cells there are in the way: the table takes the rows in first and those cells go down with everything under the
/// table (Excel 16.0.20625, 25 December 2026, dc-p1ef1.5). A total row first takes a blank row right under it. The
/// changes are to be made one after the other.
pub(crate) fn room_under(host: &HostState, entered: GridArea) -> Option<Vec<TableChange>> {
    let (table, added) = beside(host, entered, true)?;
    let (first, last) = (table.area.first(), table.area.last());
    if table.totals_rows > 1 || table.header_rows > 1 || table.axis_opaque
        || table.totals_rows == 1 && entered.first().row() < first.row() + table.header_rows
    {
        return None;
    }
    let rows = |from: u32, to: u32| {
        let ends = (CellKey::new(first.sheet(), from, first.column()).ok()?, CellKey::new(first.sheet(), to, last.column()).ok()?);
        GridArea::new(ends.0, ends.1).ok()
    };
    let filled = |area: GridArea| host.model().cells(area).into_iter().flatten().next().is_some();
    let needed = rows(added.first().row(), added.last().row() + table.totals_rows)?;
    if !filled(needed) {
        return None;
    }
    let part = || table.part.clone();
    let next = last.row() + 1;
    if table.totals_rows == 1 && !filled(rows(next, next)?) {
        let grown = GridArea::new(first, CellKey::new(first.sheet(), next, last.column()).ok()?).ok()?;
        let shifted = rows(next, entered.last().row())?;
        return Some(vec![
            TableChange::Resize { part: part(), area: grown },
            TableChange::ShiftRow { part: part(), cells: shifted, insert: true },
        ]);
    }
    // The row that shows in a table without data is the first of the rows that a table is given.
    let empty = u32::from(host.model().table_is_empty(table));
    let cells = rows(next - table.totals_rows - empty, entered.last().row())?;
    Some(vec![TableChange::ShiftRow { part: part(), cells, insert: true }])
}

/// The formula in the cell `at`, just entered, for all data cells of its table column. Excel does so when the other
/// cells are empty, or all follow the column's formula; one cell that differs keeps the entry to itself.
pub(crate) fn column_fill(host: &HostState, at: CellKey) -> Option<Vec<CellEdit>> {
    let Some(CellInput::Formula(typed)) = host.model().cell(at) else { return None };
    let table = host.model().definitions().tables().iter().find(|table| table.area.contains(at))?;
    let (first, last) = (table.area.first().row() + table.header_rows, table.area.last().row() - table.totals_rows);
    if !(first..=last).contains(&at.row()) {
        return None;
    }
    let index = (at.column() - table.area.first().column()) as usize;
    let others = || (first..=last).filter(|row| *row != at.row()).map(|row| CellKey::new(at.sheet(), row, at.column()).unwrap());
    let empty = others().all(|cell| host.model().cell(cell).is_none());
    let rule = ColumnRule::of(host, table, index);
    let follows = |cell: CellKey| rule.as_ref().is_ok_and(|rule| rule.input(host, cell.row()).is_ok_and(|own| host.model().cell(cell) == Some(&own)));
    let ruled = table.column_formulas[index].is_some();
    if ruled && follows(at) || !empty && !(ruled && others().all(follows)) {
        return None;
    }
    let top = CellKey::new(at.sheet(), first, at.column()).ok()?;
    let formula = if top == at { typed.clone() } else { calc_engine::relocate_formula(host.model(), typed, at, top)? };
    // A reference that would leave the sheet in a row above keeps the entry to its own cell.
    let lost = |formula: &FormulaText| formula.text().to_string_lossy().matches("#REF!").count();
    if lost(&formula) > lost(typed) {
        return None;
    }
    let change = TableChange::CalculatedColumn {
        part: table.part.clone(),
        column: at.column(),
        formula: Some(formula.text().to_string_lossy()),
    };
    let mut edits = prepare(host, host.revision().get(), change).ok()?;
    // The column takes the form of what was entered: a formula that handles arrays does so in every row.
    for edit in &mut edits {
        if let CellEdit::Set { at: cell, input: CellInput::Formula(formula) } = edit
            && cell.column() == at.column()
        {
            *formula = FormulaText::with_form(formula.text().clone(), typed.form()).ok()?;
        }
    }
    Some(edits)
}

fn column_name_allowed(name: &str) -> bool {
    !name.trim().is_empty() && name.encode_utf16().count() <= 255 && !name.chars().any(char::is_control)
}

/// What `edits` put in the cell `at`: the outer `None` where they leave it, the inner one where they empty it.
fn put(edits: &[CellEdit], at: CellKey) -> Option<Option<&CellInput>> {
    edits.iter().rev().find_map(|edit| match edit {
        CellEdit::Set { at: cell, input } if *cell == at => Some(Some(input)),
        CellEdit::Clear { area } if area.contains(at) => Some(None),
        _ => None,
    })
}

/// What the cell `at` shows of `input` once `edits` are done, in the format they give it.
fn shown(host: &HostState, edits: &[CellEdit], at: CellKey, input: &CellInput) -> String {
    let value = match input {
        // Excel makes a text of a formula before it has calculated it.
        CellInput::Formula(_) => return "0".into(),
        CellInput::Text(text) => return text.text().to_string_lossy(),
        CellInput::Logical(value) => return if *value { "TRUE" } else { "FALSE" }.into(),
        CellInput::Error(error) => return error.excel_spelling().into(),
        CellInput::Number(number) => calc_value::CalcValue::number(number.get()),
    };
    let styles = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::Styles(styles) => Some(&**styles),
        _ => None,
    });
    let format = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::SetFormat { at: cell, format } if *cell == at => Some(*format),
        _ => None,
    });
    let styles = styles.unwrap_or(host.styles());
    let code = host.style_number_format(styles, host.cell_style_after(styles, format, at)).unwrap_or("General");
    let system = if host.declared_date1904() { calc_func::locale::DateSystem::System1904 } else { calc_func::locale::DateSystem::System1900 };
    let environment = host.entry_environment();
    let text = environment.profile.as_ref().and_then(|profile| calc_func::cell_text(profile, system, &value, code).ok());
    text.unwrap_or_else(|| value.as_number().map(|number| number.to_string()).unwrap_or_default())
}

/// An entry in the empty row of a table without data rows makes it the first one, and the calculated columns fill it.
fn first_row_entered(host: &HostState, edits: &mut Vec<CellEdit>, table: &mut Table) -> Result<bool, String> {
    if !host.model().table_is_empty(table) {
        return Ok(false);
    }
    let row = table.area.first().row() + table.header_rows;
    let entered = |at: CellKey| put(edits, at).flatten().is_some();
    if !(table.area.first().column()..=table.area.last().column()).any(|column| entered(CellKey::new(table.sheet, row, column).unwrap())) {
        return Ok(false);
    }
    let formulas = empty_row_filled(host, table, entered)?;
    edits.extend(formulas);
    table.insert_row = false;
    Ok(true)
}

/// The tables as `edits` leave them so far.
fn authored_tables(host: &HostState, edits: &[CellEdit]) -> Vec<Table> {
    let authored = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::Tables(tables) => Some(&tables[..]),
        _ => None,
    });
    authored.unwrap_or(host.model().definitions().tables()).to_vec()
}

/// A formula that a macro puts into all data rows of a column at once is the column's own: rows added later get it.
pub(crate) fn columns_entered(host: &HostState, edits: &mut Vec<CellEdit>, areas: impl Iterator<Item = GridArea>) {
    let mut tables = authored_tables(host, edits);
    let mut changed = false;
    for area in areas {
        let Some(table) = tables.iter_mut().find(|table| table.area.contains(area.first()) && table.area.contains(area.last())) else { continue };
        let data = (table.area.first().row() + table.header_rows, table.area.last().row() - table.totals_rows);
        if (area.first().row(), area.last().row()) != data
            || table.axis_opaque
            || table.filter.as_ref().is_some_and(|filter| !filter.columns.is_empty())
        {
            continue;
        }
        for column in area.first().column()..=area.last().column() {
            let top = CellKey::new(table.sheet, data.0, column).unwrap();
            let Some(Some(CellInput::Formula(formula))) = put(edits, top) else { continue };
            let (index, form) = ((column - table.area.first().column()) as usize, formula.form());
            // `[@Qty]` is stored as a file holds it.
            let text = crate::shown::stored_references(host.model(), top, formula).map_or(formula.text().to_string_lossy(), |stored| stored.text().to_string_lossy());
            let held = table.column_formulas[index].replace(text);
            // Every row as the column's formula gives it.
            let rule = ColumnRule::of(host, table, index).ok();
            let rows: Option<Vec<CellEdit>> = (data.0..=data.1).map(|row| {
                let CellInput::Formula(formula) = rule.as_ref()?.input(host, row).ok()? else { return None };
                let input = CellInput::Formula(FormulaText::with_form(formula.text().clone(), form).ok()?);
                Some(CellEdit::Set { at: CellKey::new(table.sheet, row, column).unwrap(), input })
            }).collect();
            match rows {
                Some(rows) => {
                    edits.extend(rows);
                    table.opaque = true;
                    changed = true;
                }
                None => table.column_formulas[index] = held,
            }
        }
    }
    if changed {
        edits.push(CellEdit::Tables(tables));
    }
}

/// Lets the tables follow what `edits` put in their header and total rows: a header renames its column, and the total
/// row keeps a text or a calculation. An emptied header gets a name of its own, and a name that another column has a
/// number. Returns whether a table changed. Measured on Excel 16.0.20625, 24 December 2026 (dc-7agsh).
pub fn follow_edges(host: &HostState, edits: &mut Vec<CellEdit>) -> Result<bool, String> {
    follow_moved(host, edits, None)
}

/// [`follow_edges`] for edits that also move the cells `from` to `to`: a moved header keeps its name, and another column
/// that has it gets a number; a moved formula gives the text it shows (Excel 16.0.20625, 25 December 2026,
/// table-rows.tsv).
pub(crate) fn follow_moved(host: &HostState, edits: &mut Vec<CellEdit>, moved: Option<(GridArea, CellKey)>) -> Result<bool, String> {
    let came_from = |at: CellKey| {
        let (from, to) = moved?;
        let (row, column) = (at.row().checked_sub(to.row())? + from.first().row(), at.column().checked_sub(to.column())? + from.first().column());
        (at.sheet() == to.sheet()).then(|| CellKey::new(from.sheet(), row, column).ok())?.filter(|at| from.contains(*at))
    };
    // A change of rows or columns moves the tables itself.
    if edits.iter().any(|edit| matches!(edit, CellEdit::Axis(_))) {
        return Ok(false);
    }
    // Most edits touch no such row.
    let touched = |rows: GridArea| edits.iter().any(|edit| match edit {
        CellEdit::Set { at, .. } => rows.contains(*at),
        CellEdit::Clear { area } => rows.intersection(*area).is_some(),
        CellEdit::SetArray { array, .. } => rows.intersection(array.area()).is_some(),
        _ => false,
    });
    let row = |table: &Table, row: u32| {
        let cell = |column| CellKey::new(table.sheet, row, column).expect("a cell of a table");
        GridArea::new(cell(table.area.first().column()), cell(table.area.last().column())).expect("a row of a table")
    };
    if !host.model().definitions().tables().iter().any(|table| {
        table.header_rows > 0 && touched(row(table, table.area.first().row()))
            || table.totals_rows > 0 && touched(row(table, table.area.last().row()))
            || table.insert_row && touched(row(table, table.area.first().row() + table.header_rows))
    }) {
        return Ok(false);
    }
    let mut tables = authored_tables(host, edits);
    let mut followed = false;
    for place in 0..tables.len() {
        let table = &tables[place];
        let held = host.model().definitions().tables().iter().find(|held| held.part == table.part);
        // Another change of the same edits puts the table elsewhere, and its rows with it.
        if table.axis_opaque || held.is_none_or(|held| {
            (held.area, held.header_rows, held.totals_rows, &held.columns) != (table.area, table.header_rows, table.totals_rows, &table.columns)
        }) {
            continue;
        }
        followed |= first_row_entered(host, edits, &mut tables[place])?;
        let table = &tables[place];
        let old = table.clone();
        let cells = |row: u32| (0..old.columns.len()).map(move |index| {
            (index, CellKey::new(old.sheet, row, old.area.first().column() + index as u32).unwrap())
        });

        // The names of all headers at once: a paste can exchange two of them.
        let mut headers: Vec<(usize, CellKey)> = cells(old.area.first().row()).filter(|_| old.header_rows > 0)
            .filter(|(_, at)| put(edits, *at).is_some()).collect();
        if headers.iter().any(|(_, at)| came_from(*at).is_some()) {
            // The names that came give way to no other.
            headers = cells(old.area.first().row()).collect();
            headers.sort_by_key(|(_, at)| match put(edits, *at) {
                Some(Some(_)) if came_from(*at).is_some() => 0,
                Some(None) => 2,
                _ => 1,
            });
        }
        let mut names: Vec<Option<String>> = old.columns.iter().cloned().map(Some).collect();
        for (index, _) in &headers {
            names[*index] = None;
        }
        let mut numbered = Vec::new();
        for (index, at) in &headers {
            let others: Vec<String> = names.iter().flatten().cloned().collect();
            let name = match put(edits, *at) {
                None => old.columns[*index].clone(),
                Some(None) => calc_doc_model::free_column_name(&others),
                Some(Some(input)) => {
                    let came = came_from(*at).filter(|_| matches!(input, CellInput::Formula(_)));
                    came.and_then(|at| cell_text(host, at).ok()).unwrap_or_else(|| shown(host, edits, *at, input))
                }
            };
            if name != old.columns[*index] && !column_name_allowed(&name) {
                return Err(refusal("Use a nonempty, unique column name of at most 255 UTF-16 units"));
            }
            // Of two columns with one name the one on the right gets a number, and what is moved gives way to nothing.
            let holds = |other: &usize| names[*other].as_ref().is_some_and(|held| calc_value::workbook_names_equal(held, &name));
            let right = (0..names.len()).find(holds).filter(|other| other > index && !headers.iter().any(|(header, _)| header == other));
            if let Some(right) = right {
                let held = names[right].replace(name.clone()).expect("a column with a name");
                let others: Vec<String> = names.iter().flatten().cloned().collect();
                names[right] = Some(calc_doc_model::numbered_duplicate(&held, &others));
                names[*index] = Some(name);
                numbered.push(right);
                continue;
            }
            let taken = others.iter().any(|other| calc_value::workbook_names_equal(other, &name));
            names[*index] = Some(if taken { calc_doc_model::numbered_duplicate(&name, &others) } else { name });
        }
        headers.extend(cells(old.area.first().row()).filter(|(index, _)| numbered.contains(index)));
        let names: Vec<String> = names.into_iter().flatten().collect();
        let changed: Vec<usize> = (0..names.len()).filter(|index| names[*index] != old.columns[*index]).collect();
        if !changed.is_empty() {
            // Names that change places go by others that no column has.
            let exchanged = changed.iter().any(|index| changed.iter().any(|other| {
                other != index && calc_value::workbook_names_equal(&names[*index], &old.columns[*other])
            }));
            let mut steps: Vec<(usize, String)> = Vec::new();
            if exchanged {
                let mut held: Vec<String> = old.columns.iter().chain(&names).cloned().collect();
                for index in &changed {
                    let free = calc_doc_model::free_column_name(&held);
                    held.push(free.clone());
                    steps.push((*index, free));
                }
            }
            steps.extend(changed.iter().map(|index| (*index, names[*index].clone())));
            let follow = |at: Option<CellKey>, source: &str| {
                let (mut columns, mut source) = (old.columns.clone(), source.to_owned());
                for (index, name) in &steps {
                    source = renamed(host, at, &source, &old.display_name, &columns, &columns[*index], name)?;
                    columns[*index].clone_from(name);
                }
                Ok::<_, String>(source)
            };
            let mut references = Vec::new();
            rename_references(host, &mut tables, &follow, &mut references)?;
            follow_in(edits, &follow)?;
            // What the edits put on a worksheet already holds its rules, and what they put in a cell goes over it.
            references.retain(|reference| !edits.iter().any(|edit| match (reference, edit) {
                (CellEdit::ConditionalRules { sheet, .. }, CellEdit::ConditionalRules { sheet: own, .. })
                | (CellEdit::Validations { sheet, .. }, CellEdit::Validations { sheet: own, .. }) => sheet == own,
                _ => false,
            }));
            references.append(edits);
            *edits = references;
            tables[place].columns.clone_from(&names);
            followed = true;
        }
        for (index, at) in headers {
            let name = text(&names[index]);
            if put(edits, at).unwrap_or(host.model().cell(at)) != Some(&name) {
                edits.push(CellEdit::Set { at, input: name });
            }
        }

        for (index, at) in cells(old.area.last().row()).filter(|_| old.totals_rows > 0) {
            let Some(input) = put(edits, at).map(Option::<&CellInput>::cloned) else { continue };
            let table = &mut tables[place];
            if input.as_ref() == host.model().cell(at) && is_total(table, index, input.as_ref()) {
                continue;
            }
            // A number put there is a label, its text (Excel 16.0.20729, engine case entrytable-parts).
            let label = matches!(input, Some(CellInput::Number(_) | CellInput::Logical(_)));
            keep_total(host, edits, table, index, at, input);
            // The menu of the total's cell enters the function's formula.
            if let Some(function) = table.totals_functions[index].as_deref() {
                total_takes_format(host, edits, at, function)?;
            }
            if label && let Some(input) = total_input(table, index) {
                edits.push(CellEdit::Set { at, input });
            }
            followed = true;
        }
    }
    if followed {
        edits.retain(|edit| !matches!(edit, CellEdit::Tables(_)));
        edits.push(CellEdit::Tables(tables));
    }
    Ok(followed)
}

/// The total row of `table` keeps `input`, what its cell `at` now holds, as the total of the column `index`.
fn keep_total(host: &HostState, edits: &mut Vec<CellEdit>, table: &mut Table, index: usize, at: CellKey, input: Option<CellInput>) {
    let (mut function, mut label, mut formula) = (None, None, None);
    match &input {
        None => {}
        Some(CellInput::Formula(typed)) => {
            let typed = typed.text().to_string_lossy();
            match total_function(table, index, &typed) {
                Some(known) => function = Some(known.to_owned()),
                None => (function, formula) = (Some("custom".to_owned()), Some(typed)),
            }
        }
        Some(input) => label = Some(shown(host, edits, at, input)),
    }
    table.totals_functions[index] = function;
    table.totals_labels[index] = label;
    table.totals_formulas[index] = formula;
    if !is_total(table, index, input.as_ref()) && let Some(input) = total_input(table, index) {
        edits.push(CellEdit::Set { at, input });
    }
}

/// Puts `renamed` in place of the formulas, names and rules that `edits` write. A paste over the headers of several tables
/// follows one table after the other.
fn follow_in(edits: &mut [CellEdit], renamed: &dyn Fn(Option<CellKey>, &str) -> Result<String, String>) -> Result<(), String> {
    for edit in edits {
        let place = match edit {
            CellEdit::Set { at, .. } => Some(*at),
            CellEdit::SetArray { array, .. } => Some(array.anchor()),
            _ => None,
        };
        match edit {
            CellEdit::SetName { formula: Some(formula), .. } => *formula = renamed(None, formula)?,
            CellEdit::Set { input: CellInput::Formula(formula), .. } | CellEdit::SetArray { formula, .. } => {
                let source = formula.text().to_string_lossy();
                let next = renamed(place, &source)?;
                if next != source {
                    let next = ExcelText::from_utf16_code_units(next.encode_utf16().collect());
                    *formula = if formula.is_form_explicit() { FormulaText::with_form(next, formula.form()) } else { FormulaText::new(next) }
                        .map_err(|_| refusal("The renamed formula is empty"))?;
                }
            }
            CellEdit::ConditionalRules { rules, .. } => {
                for rule in rules {
                    let at = rule.origin();
                    for source in rule.formulas.iter_mut().chain(&mut rule.threshold_formulas) {
                        *source = renamed(at, source)?;
                    }
                }
            }
            CellEdit::Validations { sheet, rules } => {
                for rule in rules {
                    let at = rule.areas.first().and_then(|&(r, c, _, _)| CellKey::new(*sheet, r, c).ok());
                    for source in [&mut rule.formula1, &mut rule.formula2].into_iter().flatten() {
                        *source = renamed(at, source)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The functions that the total row of a table offers in the cell `at`, each with the formula that enters it, and which
/// of them the cell has. The first, None, has no formula. `None` where `at` is not in a total row.
pub fn total_choices(host: &HostState, at: CellKey) -> Option<(Vec<(&'static str, String)>, Option<usize>)> {
    const FUNCTIONS: [(&str, &str); 9] = [
        ("None", ""), ("Average", "average"), ("Count", "count"), ("Count Numbers", "countNums"), ("Max", "max"),
        ("Min", "min"), ("Sum", "sum"), ("StdDev", "stdDev"), ("Var", "var"),
    ];
    let table = host.model().definitions().tables().iter()
        .find(|table| table.totals_rows > 0 && at.row() == table.area.last().row() && table.area.contains(at))?;
    let index = (at.column() - table.area.first().column()) as usize;
    let mut one = table.clone();
    let functions = FUNCTIONS.map(|(name, function)| {
        one.totals_functions[index] = Some(function.to_owned());
        let formula = match total_input(&one, index) {
            Some(CellInput::Formula(formula)) => format!("={}", formula.text().to_string_lossy()),
            _ => String::new(),
        };
        (name, formula)
    });
    let held = table.totals_functions[index].as_deref();
    let chosen = match held {
        None if table.totals_labels[index].is_some() => None,
        held => FUNCTIONS.iter().position(|(_, function)| *function == held.unwrap_or_default()),
    };
    Some((functions.into(), chosen))
}

/// `formula` in small letters without the spaces that mean nothing: those inside a column's name stay, `Net Pay` is
/// another column than `NetPay`.
fn plain(formula: &str) -> String {
    let (mut out, mut depth, mut escaped) = (String::new(), 0, false);
    let mut space = String::new();
    for c in formula.chars() {
        if c.is_whitespace() && !escaped {
            if depth > 0 {
                space.push(c);
            }
            continue;
        }
        // Next to a bracket they mean nothing either.
        if !out.ends_with('[') && !(c == ']' && !escaped) {
            out.push_str(&space);
        }
        space.clear();
        match c {
            _ if escaped => escaped = false,
            '\'' if depth > 0 => escaped = true,
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// The function of the total row that `formula` is in the column `index`, with or without the table's name.
fn total_function(table: &Table, index: usize, formula: &str) -> Option<&'static str> {
    let typed = plain(formula);
    // With headings that differ only in a space beside them, `[Count ]` can be another column than `[Count]`.
    let reads_own = || {
        let reference = formula.split_once(',').and_then(|(_, rest)| rest.rsplit_once(')')).map(|(reference, _)| reference.trim());
        reference.and_then(|reference| calc_fml::reference::table_column_of(reference, &table.columns)).is_none_or(|column| column == index)
    };
    ["average", "countNums", "count", "max", "min", "stdDev", "sum", "var"].into_iter().find(|function| {
        let mut one = table.clone();
        one.totals_functions[index] = Some((*function).into());
        let Some(CellInput::Formula(own)) = total_input(&one, index) else { return false };
        let own = plain(&own.text().to_string_lossy());
        let name = plain(&table.display_name);
        (typed == own || typed == own.replacen(&format!(",{name}["), ",[", 1)) && reads_own()
    })
}

/// The merged areas that `operations` give each worksheet.
pub(crate) fn proposed_merges(operations: &[calc_doc_model::WorkbookOp]) -> BTreeMap<crate::value::SheetId, &[GridArea]> {
    operations.iter().filter_map(|op| match op {
        calc_doc_model::WorkbookOp::SetMerges { sheet, areas } => Some((*sheet, &areas[..])),
        _ => None,
    }).collect()
}

pub(crate) fn validate(host: &HostState, tables: &[Table], merges: &BTreeMap<crate::value::SheetId, &[GridArea]>) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut parts = BTreeSet::new();
    for old in host.model().definitions().tables() {
        // Removing a table: a program's Unlist is allowed on a protected sheet and its Delete refused by the object
        // model's table rule first (ww22 ProtectedSheet, dc-l74t0).
        if !tables.iter().any(|t| t.part == old.part) {
            bounds_under(host, old.area, Some(&old.part), crate::ProtectedEdit::Checked, None)?;
        }
    }
    for table in tables {
        if table.area.sheet() != table.sheet
            || table.id == 0
            || !ids.insert(table.id)
            || !names.insert(fold_workbook_name(&table.display_name))
            || !parts.insert(table.part.clone())
            || table.columns.len() != table.area.column_count() as usize
            || table.column_formulas.len() != table.columns.len()
            || table.column_formats.len() != table.columns.len()
            || table.column_ids.len() != table.columns.len()
            || table.totals_formulas.len() != table.columns.len()
            || table.totals_functions.len() != table.columns.len()
            || table.totals_labels.len() != table.columns.len()
            || table.header_rows > 1
            || table.totals_rows > 1
            || table.area.row_count() <= table.header_rows + table.totals_rows
        {
            return Err(refusal("The table definitions are inconsistent"));
        }
        if table
            .totals_labels
            .iter()
            .flatten()
            .any(|s| s.encode_utf16().count() > 32767)
        {
            return Err(refusal("Table total labels exceed the cell text limit"));
        }
        let mut columns = BTreeSet::new();
        if table.columns.iter().any(|c| {
            c.is_empty() || c.encode_utf16().count() > 255 || !columns.insert(fold_workbook_name(c))
        }) {
            return Err(refusal("Table column names must be nonempty and unique"));
        }
        if let Some(old) = host
            .model()
            .definitions()
            .tables()
            .iter()
            .chain(host.loaded().model().definitions().tables().iter())
            .find(|t| t.part == table.part)
        {
            // The formats that the columns keep follow the cells' own, whatever protection says of the table.
            if old != table && *table != (Table { column_formats: table.column_formats.clone(), ..old.clone() }) {
                bounds_under(host, table.area, Some(&old.part), crate::ProtectedEdit::Sheet, Some(merges))?;
            }
            if old.filter.as_ref().is_some_and(|f| f.unsupported) && old.filter != table.filter {
                return Err(refusal(
                    "This table has filter metadata whose changes are unavailable",
                ));
            }
            if old.totals_functions != table.totals_functions
                && (0..table.columns.len()).any(|index| !supported_total(table, index))
            {
                return Err(refusal(
                    "Unsupported total functions retain their original metadata",
                ));
            }
            if old.id != table.id
                || (old.axis_opaque && (old.name != table.name || old.display_name != table.display_name))
                || old.sheet != table.sheet
                || old.axis_opaque != table.axis_opaque
                || (old.axis_opaque && old.column_formulas != table.column_formulas)
                || (old.opaque != table.opaque
                    && (old.axis_opaque
                        || table.opaque != table.column_formulas.iter().any(Option::is_some)))
                || (old.axis_opaque
                    && (old.area != table.area
                        || old.columns != table.columns
                        || old.header_rows != table.header_rows
                        || old.totals_rows != table.totals_rows
                        || old.totals_functions != table.totals_functions
                        || old.totals_labels != table.totals_labels
                        || old.totals_formulas != table.totals_formulas))
            {
                return Err(refusal(
                    "Retain imported table identities and unsupported metadata",
                ));
            }
        } else {
            bounds_under(host, table.area, None, crate::ProtectedEdit::Sheet, Some(merges))?;
            if table.totals_functions.iter().flatten().any(|f| {
                !matches!(
                    f.as_str(),
                    "average" | "countNums" | "count" | "max" | "min" | "stdDev" | "sum" | "var"
                ) && !(f == "custom" && table.totals_formulas.iter().any(Option::is_some))
            }) {
                return Err(refusal("New tables need supported total functions"));
            }
            if table.name.is_empty()
                || table.opaque != table.column_formulas.iter().any(Option::is_some)
                || table.axis_opaque
                || table.id == 0
                || host
                    .model()
                    .definitions()
                    .names()
                    .iter()
                    .any(|n| calc_value::defined_names_equal(&n.name, &table.display_name))
            {
                return Err(refusal("New table names must be unique"));
            }
            let parent = host
                .loaded()
                .workbook_part()
                .rsplit_once('/')
                .map_or("", |(p, _)| p);
            let prefix = format!("{parent}/tables/dnaTable")
                .trim_start_matches('/')
                .to_owned();
            if host.loaded().has_part(&table.part)
                || !table
                    .part
                    .strip_prefix(&prefix)
                    .and_then(|s| s.strip_suffix(".xml"))
                    .is_some_and(|s| s.bytes().all(|b| b.is_ascii_digit()))
                || table.display_name.is_empty()
            {
                return Err(refusal(
                    "New tables need a unique authored package identity",
                ));
            }
        }
        if table.filter.as_ref().is_some_and(|f| {
            !f.valid()
                || f.area.sheet() != table.sheet
                || f.area.first() != table.area.first()
                || f.area.last().row() != table.area.last().row() - table.totals_rows
                || f.area.last().column() != table.area.last().column()
                || table.header_rows == 0
        }) {
            return Err(refusal("The table's filter must cover its header and data"));
        }
        if tables
            .iter()
            .any(|other| other.part != table.part && other.area.intersection(table.area).is_some())
        {
            return Err(refusal("Tables cannot overlap"));
        }
    }
    Ok(())
}

/// Header and total cells and their metadata change in one authored transaction.
pub(crate) fn validate_cells(
    host: &HostState,
    batch: &calc_doc_model::OpBatch,
) -> Result<(), String> {
    use calc_doc_model::WorkbookOp as O;
    let mut writes = BTreeMap::new();
    let mut clears = Vec::new();
    for (index, op) in batch.operations.iter().enumerate() {
        match op {
            O::SetCell { at, input } => {
                writes.insert(*at, (index, input));
            }
            // A formula that may spill, which in a table gives #SPILL! when it does.
            O::SetArray { array, input } if array.area().cell_count() == 1 => {
                writes.insert(array.anchor(), (index, input));
            }
            O::Clear { area } => clears.push((index, *area)),
            O::SetDataTable(table) => clears.push((index, table.area())),
            _ => {}
        }
    }
    // The cell that stands at `at` once the rows or columns of the batch are inserted or deleted.
    let held_at = |at: CellKey| -> Option<&CellInput> {
        let before = batch.operations.iter().rev().try_fold(at, |at, op| match op {
            O::EditAxis(edit) if edit.sheet() == at.sheet() => {
                let rows = edit.axis() == calc_doc_model::Axis::Rows;
                let line = if rows { at.row() } else { at.column() };
                let was = match edit.change() {
                    _ if line < edit.first() => line,
                    calc_doc_model::AxisChange::Delete => line + edit.count(),
                    calc_doc_model::AxisChange::Insert if line < edit.first() + edit.count() => return None,
                    calc_doc_model::AxisChange::Insert => line - edit.count(),
                };
                if rows { CellKey::new(at.sheet(), was, at.column()) } else { CellKey::new(at.sheet(), at.row(), was) }.ok()
            }
            _ => Some(at),
        });
        before.and_then(|at| host.model().cell(at))
    };
    let proposed_at = |at: CellKey| -> Option<Option<&CellInput>> {
        let write = writes.get(&at);
        let clear = clears.iter().rev().find(|(_, area)| area.contains(at));
        if let Some((index, _)) = clear {
            if write.is_none_or(|(written, _)| index > written) {
                return Some(None);
            }
        }
        write.map(|(_, input)| Some(*input))
    };
    let authored = batch.operations.iter().rev().find_map(|op| match op {
        O::SetTables(t) => Some(t.as_slice()),
        _ => None,
    });
    if let Some(tables) = authored {
        validate(host, tables, &proposed_merges(&batch.operations))?;
    }
    let tables = authored.unwrap_or(host.model().definitions().tables());
    for table in tables {
        if batch.operations.iter().any(|op| {
            matches!(op, O::SetArray { array, .. } if array.area().cell_count() > 1 && array.area().intersection(table.area).is_some())
        }) {
            return Err(refusal("Table data cannot contain array formulas"));
        }
        let old = host
            .model()
            .definitions()
            .tables()
            .iter()
            .find(|t| t.part == table.part);
        let headers_changed = old.is_none_or(|t| {
            t.columns != table.columns
                || t.header_rows != table.header_rows
                || t.area.first() != table.area.first()
        });
        let totals_changed = old.is_none_or(|t| {
            t.totals_functions != table.totals_functions
                || t.totals_labels != table.totals_labels
                || t.totals_formulas != table.totals_formulas
                || t.totals_rows != table.totals_rows
                || t.area.last() != table.area.last()
        });
        for index in 0..table.columns.len().min(table.area.column_count() as usize) {
            if table.column_formulas[index].is_some() {
                let changed = old.is_none_or(|t| {
                    t.column_formulas.get(index) != table.column_formulas.get(index)
                });
                let first = table.area.first().row() + table.header_rows;
                let last = table.area.last().row() - table.totals_rows;
                let bounds_changed = old.is_none_or(|t| {
                    first != t.area.first().row() + t.header_rows
                        || last != t.area.last().row() - t.totals_rows
                });
                if changed || bounds_changed {
                    let rule = ColumnRule::of(host, table, index);
                    let ruled = |row| rule.as_ref().map_err(Clone::clone)?.input(host, row);
                    for row in first..=last {
                        let added = old.is_none_or(|t| {
                            row < t.area.first().row() + t.header_rows
                                || row > t.area.last().row() - t.totals_rows
                        });
                        if !changed && !added || !added && table.filter.as_ref().is_some_and(|filter| filter.filtered_rows.contains(&row)) {
                            continue;
                        }
                        let at = CellKey::new(
                            table.sheet,
                            row,
                            table.area.first().column() + index as u32,
                        )
                        .unwrap();
                        // What stood under the table when it took in the row stays there (Excel 16.0.20625, dc-p1ef1.5).
                        if added && old.is_some() && proposed_at(at).is_none() && host.model().cell(at).is_some() {
                            continue;
                        }
                        let expected = ruled(row)?;
                        let proposed = proposed_at(at).unwrap_or(held_at(at));
                        // Whether a formula handles arrays is the cell's own; the table keeps only the text.
                        let same = |own: Option<&CellInput>, rule: &CellInput| match (own, rule) {
                            (Some(CellInput::Formula(own)), CellInput::Formula(rule)) => own.text() == rule.text(),
                            (own, rule) => own == Some(rule),
                        };
                        // Inserted and deleted rows and columns take the formulas along themselves.
                        if !same(proposed, &expected) && !batch.operations.iter().any(|op| matches!(op, O::EditAxis(_))) {
                            // A cell that held something of its own keeps it where its row goes.
                            let was = |old: &&Table| old.columns.iter().position(|name| *name == table.columns[index]).unwrap_or(index);
                            if let Some((old, was)) = old.map(|old| (old, was(&old))).filter(|(old, was)| old.column_formulas.get(*was).is_some_and(Option::is_some)) {
                                let old_rule = ColumnRule::of(host, old, was)?;
                                let own = |table: &Table, index: usize, rule: &ColumnRule, input: &dyn Fn(CellKey) -> Option<CellInput>| -> Result<usize, String> {
                                    let mut count = 0;
                                    for row in table.area.first().row() + table.header_rows..=table.area.last().row() - table.totals_rows {
                                        let at = CellKey::new(table.sheet, row, table.area.first().column() + index as u32).unwrap();
                                        count += usize::from(!same(input(at).as_ref(), &rule.input(host, row)?));
                                    }
                                    Ok(count)
                                };
                                // References that follow the change part the column from its rule in Excel too.
                                let held = |at| host.model().cell(at).cloned();
                                let before = own(old, was, &old_rule, &held)?.max(own(old, was, rule.as_ref().map_err(Clone::clone)?, &held)?);
                                let after = own(table, index, rule.as_ref().map_err(Clone::clone)?, &|at| proposed_at(at).unwrap_or(held_at(at)).cloned())?;
                                if after <= before {
                                    break;
                                }
                            }
                            return Err(refusal(
                                "Calculated-column metadata and its data formulas must change together",
                            ));
                        }
                    }
                }
            }
            for header in [true, false] {
                if (header && table.header_rows == 0) || (!header && table.totals_rows == 0) {
                    continue;
                }
                let row = if header {
                    table.area.first().row()
                } else {
                    table.area.last().row()
                };
                let at = CellKey::new(table.sheet, row, table.area.first().column() + index as u32)
                    .unwrap();
                if batch
                    .operations
                    .iter()
                    .any(|op| matches!(op,O::SetArray{array,..}if array.area().contains(at)))
                {
                    return Err(refusal(
                        "Table header and total cells cannot hold array formulas",
                    ));
                }
                let touches = batch.operations.iter().any(|op| match op {
                    O::SetCell { at: key, .. } => *key == at,
                    O::Clear { area } => area.contains(at),
                    O::SetDataTable(table) => table.area().contains(at),
                    _ => false,
                });
                if !touches && authored.is_none() {
                    continue;
                }
                if header && table.columns[index].encode_utf16().count() > 32767 {
                    return Err(refusal(
                        "An imported table header exceeds the cell text limit",
                    ));
                }
                let expected = if header {
                    Some(text(&table.columns[index]))
                } else {
                    total_input(table, index)
                };
                let proposed = proposed_at(at);
                let metadata_changed = if header {
                    headers_changed
                        && old.is_none_or(|t| {
                            t.header_rows != table.header_rows
                                || t.area.first() != table.area.first()
                                || t.columns.get(index) != table.columns.get(index)
                        })
                } else {
                    totals_changed
                        && old.is_none_or(|t| {
                            t.totals_rows != table.totals_rows
                                || t.area.last() != table.area.last()
                                || t.totals_functions.get(index)
                                    != table.totals_functions.get(index)
                                || t.totals_labels.get(index) != table.totals_labels.get(index)
                                || t.totals_formulas.get(index) != table.totals_formulas.get(index)
                        })
                };
                if metadata_changed {
                    let next = proposed.unwrap_or(held_at(at));
                    // A total cell that said something else than its definition goes along as it is.
                    let own = !header && old.is_some_and(|t| {
                        let was = CellKey::new(t.sheet, t.area.last().row(), at.column()).ok().and_then(|at| host.model().cell(at));
                        t.totals_rows > 0
                            && t.totals_functions.get(index) == table.totals_functions.get(index)
                            && t.totals_labels.get(index) == table.totals_labels.get(index)
                            && t.totals_formulas.get(index) == table.totals_formulas.get(index)
                            && was != total_input(t, index).as_ref()
                            && !is_total(t, index, was)
                    });
                    if !own && next != expected.as_ref() && (header || !is_total(table, index, next)) {
                        return Err(refusal(
                            "Table definitions and header or total cells must change together",
                        ));
                    }
                } else if let Some(proposed) = proposed {
                    if proposed != host.model().cell(at) && proposed != expected.as_ref() {
                        return Err(refusal(
                            "Use table controls to change header and total cells",
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}
