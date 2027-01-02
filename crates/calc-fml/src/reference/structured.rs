//! Structured references to tables (L3, dc-m3u): `Sales[Qty]`, `Sales[[#Headers],[Qty]]`,
//! `Sales[[#This Row],[Qty]]` (`Sales[@Qty]`), `Sales[[Qty]:[Price]]`, `Sales[#All]`, `Sales[]`,
//! and, in a formula inside a table, the unqualified `[@Qty]` and `[Qty]`.
//!
//! The text of a reference is split into its table name and its selectors by the bracket grammar
//! ported from OxFml 15daac5 (`crates/oxfml_core/src/binding/mod.rs`:
//! `parse_structured_reference_text`, `split_top_level_segments`, `split_top_level_once`,
//! `strip_structured_brackets_raw`, `matching_outer_bracket_end`,
//! `unescape_structured_reference_text`, `parse_section_qualifier`), where `'` escapes the next
//! `#`, `[`, `]`, `@` or `'`. OxFml's string-keyed table descriptors and bind records are left
//! behind: a table here is a [`TableInfo`] the catalogue gives, and a reference binds to a typed
//! [`ReferenceOperand`] with absolute coordinates.
//!
//! Each selection was measured on Excel 16.0.20430 through COM on 2026-10-23, over a table
//! `Sales` at A1:C5 of its sheet (a header row, three data rows, a totals row) whose columns are
//! Name, Qty and `Unit [Price]`:
//!
//! | formula | value |
//! |---|---|
//! | `=SUM(Sales[Qty])` | 9 (the data rows) |
//! | `=Sales[[#Headers],[Qty]]` | Qty |
//! | `=Sales[[#Totals],[Qty]]` | 9 |
//! | `=ROWS(Sales[#All])`, `=ROWS(Sales[#Data])`, `=ROWS(Sales)`, `=ROWS(Sales[])` | 5, 3, 3, 3 |
//! | `=ROWS(Sales[[#Headers],[#Data]])`, `=ROWS(Sales[[#Data],[#Totals]])` | 4, 4 |
//! | `=SUM(Sales[[Qty]:[Unit '[Price']]])`, `=SUM(Sales[Unit '[Price']])` | 32, 23 |
//! | `=COUNTA(Sales[[#Headers],[Name]:[Qty]])`, `=SUM(sales[qty])` | 2, 9 |
//! | `=Sales[@Qty]` in the table's second data row, beside the table | 3 |
//! | `=Sales[@Qty]` in a row outside the table | #VALUE! |
//!
//! A file stores `Sales[@Qty]` as `Sales[[#This Row],[Qty]]` and `Sales` as `Sales[]`; a legacy
//! formula's `=Sales[Qty]` is stored as `Sales[[#This Row],[Qty]]` too (Excel rewrites it).
//! `#This Row` selects the data rows and takes the formula's row from them by implicit
//! intersection, which is #VALUE! in a row outside them.

use super::{AxisRef, BindError, CellRef, FormulaAnchor, ReferenceOperand, ReferenceShape};
use super::{ReferenceCatalog, SheetTarget};
use calc_func::value::{CellKey, GridArea, SheetId};

/// A table (ListObject) as a [`ReferenceCatalog`] gives it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableInfo {
    /// The name structured references use (the table part's `displayName`).
    pub name: String,
    /// Worksheet containing the table.
    pub sheet: SheetId,
    /// The whole table: its header row, data rows and totals row.
    pub area: GridArea,
    /// 1 when the table shows a header row, else 0.
    pub header_rows: u32,
    /// 1 when the table shows a totals row, else 0.
    pub totals_rows: u32,
    /// The columns' names, left to right.
    pub columns: Vec<String>,
}

/// What a catalogue knows of a table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TableLookup {
    /// The catalogue found the table and supplied its geometry and columns.
    Found(TableInfo),
    /// The workbook has no such table.
    Unknown,
    /// The catalogue does not carry tables.
    NotModelled,
}

impl TableInfo {
    /// The data rows: below the header row and above the totals row. `None` when there are none.
    fn data_rows(&self) -> Option<(u32, u32)> {
        let top = self.area.first().row() + self.header_rows;
        let bottom = self.area.last().row().checked_sub(self.totals_rows)?;
        (top <= bottom).then_some((top, bottom))
    }

    /// The reference the table's name alone names (`Sales`, stored `Sales[]`): its data rows.
    pub(crate) fn data_body(&self) -> ReferenceOperand {
        match self.data_rows() {
            Some((top, bottom)) => operand(
                self.sheet,
                top,
                self.area.first().column(),
                bottom,
                self.area.last().column(),
            ),
            None => deleted(self.sheet),
        }
    }

    fn column_index(&self, name: &str) -> Option<u32> {
        column_index(&self.columns, name).map(|index| index as u32)
    }
}

/// Which of a table's `columns` the one column that `reference` names is, as in `Birds[Count ]`. `None` where it is no
/// reference to one column, or to none of these.
pub fn table_column_of(reference: &str, columns: &[String]) -> Option<usize> {
    match parse(reference)?.columns.as_slice() {
        [name] => column_index(columns, name),
        _ => None,
    }
}

/// Which of `columns` a formula means by `name`: the one called exactly so, else the one without the spaces around it.
pub fn column_index(columns: &[String], name: &str) -> Option<usize> {
    columns
        .iter()
        .position(|column| same_name(column, name))
        .or_else(|| {
            columns
                .iter()
                .position(|column| same_name(column, name.trim()))
        })
}

/// Excel matches table and column names without case, as workbook names: under the full Unicode
/// case fold (dc-cpr, calc-value's `workbook_names_equal`).
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a == b || calc_func::value::workbook_names_equal(a, b)
}

/// The parts of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    All,
    Data,
    Headers,
    Totals,
    ThisRow,
}

/// A structured reference's text split into its parts.
#[derive(Debug, PartialEq, Eq)]
struct Parsed {
    table: Option<String>,
    sections: Vec<Section>,
    /// No column, one, or the two ends of a column range, unescaped.
    columns: Vec<String>,
}

/// The table an unqualified selector can name at this authored formula's locus.
#[derive(Clone, Copy)]
pub enum TableColumnContext<'a> {
    /// An authored cell, with its table name when the cell belongs to a table.
    Cell(Option<&'a str>),
    /// A name can be evaluated from different tables; its unqualified selectors are ambiguous.
    Name,
}

/// Escape a column name inside a structured selector, using the binder's grammar.
pub fn quote_table_column(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if "#[]@'".contains(ch) {
            out.push('\'');
        }
        out.push(ch);
    }
    out
}

fn spelling(parsed: &Parsed) -> String {
    let table = parsed.table.as_deref().unwrap_or("");
    if parsed.sections.is_empty() && parsed.columns.len() == 1 {
        let name = quote_table_column(&parsed.columns[0]);
        // Spaces at the ends count only in brackets of their own: `Birds[[Count ]]` (Excel 16.0.20729, set 35).
        return if name.trim() == name { format!("{table}[{name}]") } else { format!("{table}[[{name}]]") };
    }
    if let ([Section::ThisRow], []) = (&parsed.sections[..], &parsed.columns[..]) {
        return format!("{table}[#This Row]");
    }
    let mut parts = parsed
        .sections
        .iter()
        .map(|section| {
            format!(
                "[{}]",
                match section {
                    Section::All => "#All",
                    Section::Data => "#Data",
                    Section::Headers => "#Headers",
                    Section::Totals => "#Totals",
                    Section::ThisRow => "#This Row",
                }
            )
        })
        .collect::<Vec<_>>();
    if !parsed.columns.is_empty() {
        parts.push(
            parsed
                .columns
                .iter()
                .map(|c| format!("[{}]", quote_table_column(c)))
                .collect::<Vec<_>>()
                .join(":"),
        );
    }
    format!("{table}[{}]", parts.join(","))
}

/// A formula's stored table references as Excel shows them: `Sales[[#This Row],[Qty]]` as
/// `Sales[@Qty]` and `Sales[]` as `Sales`. In a cell of the table itself (`own_table`), the current
/// row and a single column drop the table's name (`[@Qty]`, `[Qty]`). `None` when nothing changes.
///
/// Measured: `[@Qty]` inside, `Sales[@Qty]` and `Sales` outside (Excel 16.0.20625, engine case
/// tables). After `@` a name goes into a second pair of brackets when it has an ASCII character
/// other than a letter, a digit or `|` (Excel's answers on dc-2gup3).
pub fn display_table_references(text: &str, own_table: Option<&str>) -> Option<String> {
    if !text.contains('[') {
        return None;
    }
    respell(text, &mut |token, _| {
        let mut parsed = parse(token)?;
        let this_row = parsed.sections == [Section::ThisRow];
        if parsed.sections.is_empty() && parsed.columns.is_empty() {
            // Without its brackets the table K3 would read as the cell.
            return parsed.table.filter(|table| !super::notation::a1_cell(table));
        }
        let own = parsed.table.as_deref().zip(own_table).is_some_and(|(a, b)| same_name(a, b));
        if own && parsed.columns.len() == 1 && (this_row || parsed.sections.is_empty()) {
            parsed.table = None;
        }
        if !this_row {
            return parsed.table.is_none().then(|| spelling(&parsed));
        }
        let table = parsed.table.as_deref().unwrap_or("");
        Some(match parsed.columns.as_slice() {
            [] => format!("{table}[@]"),
            [one] if one.chars().all(|c| !c.is_ascii() || c.is_ascii_alphanumeric() || c == '|') => format!("{table}[@{one}]"),
            columns => {
                let columns: Vec<_> = columns.iter().map(|c| format!("[{}]", quote_table_column(c))).collect();
                format!("{table}[@{}]", columns.join(":"))
            }
        })
    })
}

/// An entered formula's table references as a file stores them: `[@Qty]` in a cell of the table
/// Sales as `Sales[[#This Row],[Qty]]`, `[Qty]` as `Sales[Qty]`, and the name of a table alone
/// (`is_table`) as `Sales[]`. `None` when nothing changes. A LAMBDA's optional parameter `[y]` and
/// a parameter with a table's name are left alone.
pub fn stored_table_references(
    text: &str,
    own_table: Option<&str>,
    is_table: &dyn Fn(&str) -> bool,
) -> Option<String> {
    respell(text, &mut |token, _| {
        if !token.contains('[') {
            return (!super::notation::a1_cell(token) && is_table(token)).then(|| format!("{token}[]"));
        }
        let mut parsed = parse(token)?;
        let short = parsed.sections == [Section::ThisRow] && token.contains("[@");
        if parsed.table.is_none() {
            parsed.table = Some(own_table?.to_owned());
        } else if !short {
            return None;
        }
        Some(spelling(&parsed))
    })
}

/// `text` with the table `old` called `new`, as its formulas say after a rename. Text in quotes stays, as does a LET or
/// LAMBDA parameter with the table's name. `None` when nothing changes; a selector with a workbook or sheet before the
/// table's name is refused.
pub fn rename_table(text: &str, old: &str, new: &str) -> Result<Option<String>, &'static str> {
    let named = |token: &str| names_table(token, old).map(|rest| format!("{new}{rest}"));
    qualified_table(text, &|token| named(token).is_some())?;
    Ok(respell(text, &mut |token, parameters| {
        let written = named(token)?;
        // Beside a parameter with the new name only the brackets say that the table is meant.
        let hidden = parameters.iter().any(|name| {
            calc_func::value::parameter_names_equal(calc_catalogue::strip_ascii_prefix(name, calc_catalogue::PARAMETER_PREFIX).unwrap_or(name), new)
        });
        Some(if hidden && !written.contains('[') { format!("{written}[]") } else { written })
    }))
}

/// `text` with each reference to the table `name` lost, as its formulas say after the table's worksheet is deleted:
/// `SUM(Stock[Qty])` becomes `SUM(#REF!)` (Excel 16.0.20625, dc-v3ikr.44). `None` when nothing changes.
pub fn lose_table(text: &str, name: &str) -> Option<String> {
    respell(text, &mut |token, _| names_table(token, name).map(|_| "#REF!".to_owned()))
}

/// What follows the name of the table `name` in `token`, which refers to it. A word alone that is the address of a cell
/// is the cell: a file can hold a table called K3.
fn names_table<'a>(token: &'a str, name: &str) -> Option<&'a str> {
    let (own, rest) = token.split_at(token.find('[').unwrap_or(token.len()));
    (same_name(own, name) && !(rest.is_empty() && super::notation::a1_cell(own))).then_some(rest)
}

/// `text` after columns of `table` got another name or left it. `now` gives a column's new name, `Some(None)` where it is
/// gone, which makes the whole reference `#REF!`, and `None` where it stays. A formula in the table (`inside`) may leave
/// the table's name out. `None` when nothing changes; a selector with a workbook or sheet before the table is refused.
pub fn change_table_columns(
    text: &str,
    table: &str,
    inside: bool,
    now: &dyn Fn(&str) -> Option<Option<String>>,
) -> Result<Option<String>, &'static str> {
    let changed = |token: &str| {
        let mut parsed = parse(token).filter(|parsed| parsed.table.as_deref().map_or(inside, |name| same_name(name, table)))?;
        let found: Vec<_> = parsed.columns.iter().map(|column| now(column)).collect();
        if found.iter().all(Option::is_none) {
            return None;
        }
        for (column, found) in parsed.columns.iter_mut().zip(found) {
            match found {
                Some(None) => return Some("#REF!".to_owned()),
                Some(Some(name)) => *column = name,
                None => {}
            }
        }
        Some(spelling(&parsed))
    };
    qualified_table(text, &|token| changed(token).is_some())?;
    Ok(respell(text, &mut |token, _| changed(token)))
}

/// `text` with each reference to `table` written as the absolute cells it stands for, as its formulas say after Convert
/// to Range. `at` is the formula's own cell: the row of `#This Row`, and the cell that may leave the table's name out.
/// Another worksheet's formula, or one without a cell, gets `sheet` in front, which ends in `!`.
pub fn table_as_range(text: &str, table: &TableInfo, at: Option<CellKey>, sheet: &str) -> Result<Option<String>, &'static str> {
    let inside = at.is_some_and(|at| table.area.contains(at));
    let ours = |token: &str| {
        if !token.contains('[') {
            return names_table(token, &table.name).map(|_| Parsed { table: None, sections: Vec::new(), columns: Vec::new() });
        }
        let parsed = parse(token)?;
        parsed.table.as_deref().map_or(inside, |name| same_name(name, &table.name)).then_some(parsed)
    };
    qualified_table(text, &|token| ours(token).is_some())?;
    let mut refused = None;
    let next = respell(text, &mut |token, _| {
        let parsed = ours(token)?;
        let written = cells(&parsed, table, at).map(|cells| format!("{sheet}{cells}"));
        written.map_err(|reason| refused = Some(reason)).ok()
    });
    refused.map_or(Ok(next), Err)
}

/// The cells `parsed` stands for, such as `$B$2:$B$9`.
fn cells(parsed: &Parsed, table: &TableInfo, at: Option<CellKey>) -> Result<String, &'static str> {
    let bound = resolve(parsed, table).map_err(|_| "A formula names a part that the table does not have")?;
    let cell = |at: CellRef| match (at.row, at.column) {
        (AxisRef::Absolute(row), AxisRef::Absolute(column)) => Some((row, column)),
        _ => None,
    };
    let ends = match bound.operand.shape {
        ReferenceShape::Cell(one) => cell(one).map(|one| (one, one)),
        ReferenceShape::Area { first, last } => cell(first).zip(cell(last)),
        _ => None,
    };
    let ((mut top, left), (mut bottom, right)) = ends.ok_or("A formula names a part that the table does not show")?;
    if bound.this_row {
        let row = at.map(|at| at.row()).filter(|row| (top..=bottom).contains(row));
        top = row.ok_or("A formula outside the table's rows asks for its own row of the table")?;
        bottom = top;
    }
    // The formula's own row stays its own: `S!$B2` (Excel 16.0.20625, 25 December 2026).
    let own = if bound.this_row { "" } else { "$" };
    let name = |row, column| format!("${}{own}{row}", super::column_letters(column));
    Ok(match (top, left) == (bottom, right) {
        true => name(top, left),
        false => format!("{}:{}", name(top, left), name(bottom, right)),
    })
}

/// Refuses a formula with a workbook or worksheet before a selector that `ours` knows.
fn qualified_table(text: &str, ours: &dyn Fn(&str) -> bool) -> Result<(), &'static str> {
    use crate::syntax::SyntaxKind;
    let tree = crate::parse_formula(text);
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop() {
        if matches!(node.kind(), SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr)
            // A worksheet before the reference may have the table's name.
            && node.child_nodes().flat_map(|target| target.tokens()).any(|token| ours(token.text()))
        {
            return Err("A reference names the table with a workbook or worksheet before it");
        }
        pending.extend(node.child_nodes());
    }
    Ok(())
}

/// Whether the structured reference `text` has more than one row and more than one column, as far as
/// its text says: a column is more than one row of one column, and the current row, the header row
/// or the totals row is one row, so `Sales[[#This Row],[Qty]]` is one cell and a formula of such cells is
/// stored as an ordinary formula (Excel 16.0.20625, engine case tables). `None` for anything else, and
/// where it names no column.
pub(crate) fn structured_axes(text: &str) -> Option<(bool, bool)> {
    let parsed = text.ends_with(']').then(|| parse(text))??;
    let one_row = matches!(parsed.sections[..], [Section::ThisRow | Section::Headers | Section::Totals]);
    let (first, last) = (parsed.columns.first()?, parsed.columns.last()?);
    Some((!one_row, !same_name(first, last)))
}

/// `text` with each unqualified identifier and bracket group replaced by what `change` gives, which also hears the
/// parameters in scope there. The parameters a LET or LAMBDA declares, and their uses, are not offered to it. A name of a
/// LET comes into scope after its own value: in `LET(Birds,SUM(Birds),Birds)` the sum takes the table.
fn respell(text: &str, change: &mut dyn FnMut(&str, &[String]) -> Option<String>) -> Option<String> {
    use crate::syntax::{SyntaxChild, SyntaxKind};
    use std::rc::Rc;
    let tree = crate::parse_formula(text);
    if !tree.diagnostics().is_empty() {
        return None;
    }
    let declared_in = |scope: &[String], name: &str| scope.iter().any(|own| calc_func::value::parameter_names_equal(own, name));
    let mut changes = Vec::new();
    let mut pending = vec![(tree.root(), Rc::new(Vec::<String>::new()))];
    while let Some((node, scope)) = pending.pop() {
        match node.kind() {
            SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr => continue,
            SyntaxKind::IdentifierExpr => {
                for token in node.tokens().into_iter().filter(|token| !declared_in(&scope, token.text())) {
                    // `Orders[]` beside a parameter Orders shows as Orders, and entered again it is the parameter (Excel
                    // 16.0.20729, engine case tableparam-enter). A column beside an optional parameter `[Qty]` keeps its
                    // table's name.
                    if let Some(new) = change(token.text(), &scope)
                        && new != token.text()
                        && !(new.starts_with('[') && declared_in(&scope, &new))
                    {
                        changes.push((token.span(), new));
                    }
                }
                continue;
            }
            SyntaxKind::CallExpr => {
                if let [SyntaxChild::Token(name), SyntaxChild::Node(arguments)] = node.children()
                    && let Some(form) = calc_catalogue::binding_form(
                        crate::eval::without_prefix(name.text(), calc_catalogue::FUTURE_FUNCTION_PREFIX)
                            .unwrap_or(name.text()),
                    )
                {
                    let arguments: Vec<_> = arguments.child_nodes().collect();
                    let step = if form == calc_catalogue::BindingForm::Lambda { 1 } else { 2 };
                    let last = arguments.len().saturating_sub(1);
                    let mut scope = scope;
                    let mut coming: Option<Vec<String>> = None;
                    for (at, argument) in arguments.into_iter().enumerate() {
                        if at == last || at % step != 0 {
                            pending.push((argument, scope.clone()));
                        } else {
                            let name = argument.text().trim().to_owned();
                            let plain = name.trim_start_matches('[').trim_end_matches(']').to_owned();
                            coming = Some(vec![plain, name]);
                        }
                        if at % step == step - 1 && let Some(names) = coming.take() {
                            Rc::make_mut(&mut scope).extend(names);
                        }
                    }
                    continue;
                }
            }
            _ => {}
        }
        pending.extend(node.child_nodes().map(|node| (node, scope.clone())));
    }
    if changes.is_empty() {
        return None;
    }
    changes.sort_by_key(|(span, _)| span.start);
    let mut units: Vec<u16> = text.encode_utf16().collect();
    for (span, new) in changes.into_iter().rev() {
        units.splice(span.start..span.end(), new.encode_utf16());
    }
    String::from_utf16(&units).ok()
}

/// Rename actual selectors, preserving literals, unrelated tables and all surrounding text.
/// Unsupported qualifiers and context-dependent names refuse before the caller mutates a model.
pub fn rename_table_column(
    source: &str,
    table: &str,
    columns: &[String],
    old: &str,
    new: &str,
    context: TableColumnContext<'_>,
    sheet_exists: &dyn Fn(&str) -> bool,
) -> Result<String, &'static str> {
    use crate::syntax::{SyntaxKind, Token};
    let tree = crate::parse_formula(source);
    let lambda = tree.tokens().iter().any(|t| {
        let name = crate::eval::without_prefix(t.text(), calc_catalogue::FUTURE_FUNCTION_PREFIX)
            .unwrap_or(t.text());
        calc_catalogue::binding_form(name) == Some(calc_catalogue::BindingForm::Lambda)
    });
    let old_index = columns
        .iter()
        .position(|c| same_name(c, old))
        .ok_or("The original table column is unavailable")?;
    let mut next_columns = columns.to_vec();
    next_columns[old_index] = new.into();
    let rewrite = |token: &Token| -> Result<Option<String>, &'static str> {
        let Some(mut parsed) = parse(token.text()) else {
            return Ok(None);
        };
        let replacements = parsed
            .columns
            .iter()
            .map(|c| {
                let index = column_index(columns, c)?;
                if index == old_index {
                    Some(new.to_owned())
                } else if column_index(&next_columns, c) != Some(index) {
                    Some(columns[index].clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        if replacements.iter().all(Option::is_none) {
            return Ok(None);
        }
        if let Some(name) = &parsed.table {
            if !same_name(name, table) {
                return Ok(None);
            }
        } else {
            match context {
                TableColumnContext::Name => {
                    return Err("A named formula has a context-dependent table selector");
                }
                TableColumnContext::Cell(Some(name)) if same_name(name, table) => {
                    if lambda {
                        return Err(
                            "Unqualified table selectors inside LAMBDA need a binding-aware rename",
                        );
                    }
                }
                _ => return Ok(None),
            }
        }
        for (column, replacement) in parsed.columns.iter_mut().zip(replacements) {
            if let Some(replacement) = replacement {
                *column = replacement;
            }
        }
        Ok(Some(spelling(&parsed)))
    };
    let mut changes = Vec::new();
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop() {
        match node.kind() {
            SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr => {
                if let Some((sheet, token)) = super::bind::qualified_name(node) {
                    if let Some(text) = rewrite(token)? {
                        if !sheet_exists(&sheet) {
                            return Err("A table selector has an unavailable sheet qualifier");
                        }
                        changes.push((token.span(), text));
                    }
                } else if node
                    .tokens()
                    .iter()
                    .any(|t| rewrite(t).is_err() || rewrite(t).ok().flatten().is_some())
                {
                    return Err("A table selector has an unsupported workbook or sheet qualifier");
                }
            }
            SyntaxKind::UnsupportedExpr | SyntaxKind::ArrayLiteralExpr => {
                for token in node.tokens() {
                    if rewrite(token)?.is_some() {
                        return Err("A table selector occurs in unsupported formula syntax");
                    }
                }
            }
            SyntaxKind::IdentifierExpr => {
                for token in node.tokens() {
                    if let Some(text) = rewrite(token)? {
                        changes.push((token.span(), text));
                    }
                }
            }
            _ => pending.extend(node.child_nodes()),
        }
    }
    if changes.is_empty() {
        return Ok(source.into());
    }
    if !tree.diagnostics().is_empty() {
        return Err("A table selector occurs in an incomplete formula");
    }
    changes.sort_by_key(|(span, _)| span.start);
    let mut units = source.encode_utf16().collect::<Vec<_>>();
    for (span, text) in changes.into_iter().rev() {
        units.splice(span.start..span.end(), text.encode_utf16());
    }
    String::from_utf16(&units).map_err(|_| "The renamed formula is not valid Unicode")
}

/// A structured reference bound: its operand, and whether it takes the formula's row by implicit
/// intersection (`#This Row`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bound {
    pub(crate) operand: ReferenceOperand,
    pub(crate) this_row: bool,
}

/// Binds `text`, an identifier holding a bracket group (`Sales[Qty]`) or a bracketed one
/// (`[@Qty]`), for a formula anchored at `anchor`. `None` when the text is no structured
/// reference: an unqualified bracket group in a formula outside every table (a LAMBDA's optional
/// parameter `[y]` is one), or text the grammar does not read.
pub(crate) fn bind_structured(
    text: &str,
    anchor: FormulaAnchor,
    catalog: &dyn ReferenceCatalog,
) -> Option<Result<Bound, BindError>> {
    let parsed = parse(text)?;
    let table = match &parsed.table {
        Some(name) => match catalog.table(name) {
            TableLookup::Found(table) => table,
            TableLookup::Unknown => {
                return Some(Err(BindError::UnknownTable { name: name.clone() }));
            }
            TableLookup::NotModelled => return Some(Err(BindError::TablesNotModelled)),
        },
        None => match catalog.table_containing(anchor.cell()) {
            TableLookup::Found(table) => table,
            TableLookup::Unknown => return None,
            TableLookup::NotModelled => return Some(Err(BindError::TablesNotModelled)),
        },
    };
    Some(resolve(&parsed, &table))
}

/// Whether an edit deletes a column that `text`, a selector in a cell at `at`, names: `Sales[Qty]`, or either end of
/// `Sales[[Qty]:[Price]]`. Excel then writes `#REF!`; a column between the ends may go (dc-v3ikr.7, Excel 16.0).
pub(super) fn loses_a_column(
    text: &str,
    at: CellKey,
    catalog: &dyn ReferenceCatalog,
    is_deleted: &dyn Fn(GridArea) -> bool,
) -> bool {
    let Some(parsed) = parse(text) else { return false };
    let found = match &parsed.table {
        Some(name) => catalog.table(name),
        None => catalog.table_containing(at),
    };
    let TableLookup::Found(table) = found else { return false };
    let area = table.area;
    parsed.columns.iter().filter_map(|name| table.column_index(name)).any(|index| {
        let cell = |row| CellKey::new(area.sheet(), row, area.first().column() + index);
        match (cell(area.first().row()), cell(area.last().row())) {
            (Ok(top), Ok(bottom)) => GridArea::new(top, bottom).is_ok_and(is_deleted),
            _ => false,
        }
    })
}

fn resolve(parsed: &Parsed, table: &TableInfo) -> Result<Bound, BindError> {
    let refused = || BindError::StructuredReference;
    let (left, right) = match parsed.columns.as_slice() {
        [] => (table.area.first().column(), table.area.last().column()),
        [one] => {
            let column = table.area.first().column()
                + table
                    .column_index(one)
                    .ok_or_else(|| BindError::UnknownColumn { name: one.clone() })?;
            (column, column)
        }
        [first, last] => {
            let index = |name: &String| {
                table
                    .column_index(name)
                    .ok_or_else(|| BindError::UnknownColumn { name: name.clone() })
            };
            let (a, b) = (index(first)?, index(last)?);
            let start = table.area.first().column();
            (start + a.min(b), start + a.max(b))
        }
        _ => return Err(refused()),
    };
    let this_row = parsed.sections.contains(&Section::ThisRow);
    if this_row && parsed.sections.len() > 1 {
        return Err(refused());
    }
    let mut sections = parsed.sections.clone();
    if sections.is_empty() || this_row {
        sections = vec![Section::Data];
    }
    sections.sort_by_key(|section| match section {
        Section::Headers | Section::All => 0,
        Section::Data | Section::ThisRow => 1,
        Section::Totals => 2,
    });
    sections.dedup();
    let header = table.area.first().row();
    let totals = table.area.last().row();
    let data = table.data_rows();
    // The rows each section covers, `None` for a section the table does not show (#REF!).
    let rows = |section: Section| -> Option<(u32, u32)> {
        match section {
            Section::All => Some((header, totals)),
            Section::Data | Section::ThisRow => data,
            Section::Headers => (table.header_rows > 0).then_some((header, header)),
            Section::Totals => (table.totals_rows > 0).then_some((totals, totals)),
        }
    };
    let (top, bottom) = match sections.as_slice() {
        [one] => match rows(*one) {
            Some(rows) => rows,
            None => {
                return Ok(Bound {
                    operand: deleted(table.sheet),
                    this_row: false,
                });
            }
        },
        // Two sections that meet: the header row and the data, the data and the totals row.
        [Section::Headers, Section::Data] | [Section::Data, Section::Totals] => {
            match (rows(sections[0]), rows(sections[1])) {
                (Some((top, _)), Some((_, bottom))) => (top, bottom),
                _ => {
                    return Ok(Bound {
                        operand: deleted(table.sheet),
                        this_row: false,
                    });
                }
            }
        }
        // `#All` with another section is `#All`.
        [Section::All, ..] => (header, totals),
        _ => return Err(refused()),
    };
    Ok(Bound {
        operand: operand(table.sheet, top, left, bottom, right),
        this_row,
    })
}

/// The operand of the rectangle from (`top`, `left`) to (`bottom`, `right`) on `sheet`, every
/// coordinate absolute.
fn operand(sheet: SheetId, top: u32, left: u32, bottom: u32, right: u32) -> ReferenceOperand {
    let cell = |row, column| CellRef {
        row: AxisRef::Absolute(row),
        column: AxisRef::Absolute(column),
    };
    let shape = if top == bottom && left == right {
        ReferenceShape::Cell(cell(top, left))
    } else {
        ReferenceShape::Area {
            first: cell(top, left),
            last: cell(bottom, right),
        }
    };
    ReferenceOperand {
        sheet: SheetTarget::Sheet(sheet),
        shape,
    }
}

/// `#REF!` on `sheet`: a section the table does not show.
fn deleted(sheet: SheetId) -> ReferenceOperand {
    ReferenceOperand {
        sheet: SheetTarget::Sheet(sheet),
        shape: ReferenceShape::Deleted,
    }
}

/// Splits a structured reference's text (ported from OxFml's `parse_structured_reference_text`).
fn parse(text: &str) -> Option<Parsed> {
    let (table, selector) = if text.starts_with('[') {
        (None, text)
    } else {
        let bracket = text.find('[')?;
        (Some(text[..bracket].to_owned()), &text[bracket..])
    };
    if table.as_deref().is_some_and(str::is_empty) {
        return None;
    }
    if !selector.ends_with(']') || matching_outer_bracket_end(selector)? != selector.len() - 1 {
        return None;
    }
    let inner = &selector[1..selector.len() - 1];
    let mut sections = Vec::new();
    let mut columns = Vec::new();
    if inner.trim().is_empty() {
        // `Sales[]`: the data rows of every column.
    } else if inner.starts_with('[') {
        for segment in split_top_level(inner, ',') {
            let raw = strip_brackets_raw(segment)?;
            if !contains_escape(raw)
                && let Some(section) = section(raw)
            {
                sections.push(section);
                continue;
            }
            if !columns.is_empty() {
                return None;
            }
            columns = column_segment(segment)?;
        }
    } else if let Some(rest) = inner.strip_prefix('@') {
        sections.push(Section::ThisRow);
        let rest = rest.trim();
        if !rest.is_empty() {
            columns = column_segment(rest)?;
        }
    } else if let Some(section) = section(inner) {
        sections.push(section);
    } else {
        columns.push(unescape(inner));
    }
    Some(Parsed {
        table,
        sections,
        columns,
    })
}

pub(super) fn is_selector(text: &str) -> bool {
    parse(text).is_some()
}

/// A column segment: `[Qty]`, `Qty`, or `[Qty]:[Price]`.
fn column_segment(segment: &str) -> Option<Vec<String>> {
    if let Some((left, right)) = split_top_level_once(segment, ':') {
        return Some(vec![strip_brackets(left)?, strip_brackets(right)?]);
    }
    Some(vec![strip_brackets(segment)?])
}

fn split_top_level(text: &str, delimiter: char) -> Vec<&str> {
    let mut result = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut skip_escaped = false;
    for (index, ch) in text.char_indices() {
        if skip_escaped {
            skip_escaped = false;
            continue;
        }
        if ch == '\'' && escape_at(text, index) {
            skip_escaped = true;
            continue;
        }
        match ch {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ if ch == delimiter && depth == 0 => {
                result.push(text[start..index].trim());
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    result.push(text[start..].trim());
    result
}

fn split_top_level_once(text: &str, delimiter: char) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    let mut skip_escaped = false;
    for (index, ch) in text.char_indices() {
        if skip_escaped {
            skip_escaped = false;
            continue;
        }
        if ch == '\'' && escape_at(text, index) {
            skip_escaped = true;
            continue;
        }
        match ch {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ if ch == delimiter && depth == 0 => {
                return Some((text[..index].trim(), text[index + ch.len_utf8()..].trim()));
            }
            _ => {}
        }
    }
    None
}

fn strip_brackets(text: &str) -> Option<String> {
    strip_brackets_raw(text).map(unescape)
}

fn strip_brackets_raw(text: &str) -> Option<&str> {
    if text.starts_with('[') && text.ends_with(']') && text.len() >= 2 {
        Some(&text[1..text.len() - 1])
    } else if !text.is_empty() {
        Some(text)
    } else {
        None
    }
}

fn matching_outer_bracket_end(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut skip_escaped = false;
    for (index, ch) in text.char_indices() {
        if skip_escaped {
            skip_escaped = false;
            continue;
        }
        if ch == '\'' && escape_at(text, index) {
            skip_escaped = true;
            continue;
        }
        match ch {
            '[' => depth += 1,
            ']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn unescape(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\'' && matches!(chars.peek(), Some('#' | '[' | ']' | '@' | '\'')) {
            output.push(chars.next().expect("the escaped character"));
        } else {
            output.push(ch);
        }
    }
    output
}

fn escape_at(text: &str, index: usize) -> bool {
    text[index..]
        .chars()
        .nth(1)
        .is_some_and(|ch| matches!(ch, '#' | '[' | ']' | '@' | '\''))
}

fn contains_escape(text: &str) -> bool {
    text.char_indices()
        .any(|(index, ch)| ch == '\'' && escape_at(text, index))
}

fn section(text: &str) -> Option<Section> {
    match text.to_ascii_uppercase().replace(' ', "").as_str() {
        "#ALL" => Some(Section::All),
        "#DATA" => Some(Section::Data),
        "#HEADERS" => Some(Section::Headers),
        "#TOTALS" | "#TOTALROW" => Some(Section::Totals),
        "#THISROW" => Some(Section::ThisRow),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name of a LET comes into scope after its own value, and a word that is a cell's address is the cell.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_table_is_told_from_a_parameter_and_from_a_cell() {
        let table = |name: &str| same_name(name, "Birds") || same_name(name, "K3");
        for (entered, stored) in [
            ("=LET(Finch,11,Birds,SUM(Birds),Birds+Finch)", Some("=LET(Finch,11,Birds,SUM(Birds[]),Birds+Finch)")),
            ("=LET(Birds,1,Birds+1)+SUM(Birds)", Some("=LET(Birds,1,Birds+1)+SUM(Birds[])")),
            ("=LAMBDA(Birds,Birds+1)(SUM(Birds))", Some("=LAMBDA(Birds,Birds+1)(SUM(Birds[]))")),
            ("=LAMBDA(n,[Birds],LET(m,Birds,SUM(Birds)))(1)", None),
            ("=LET(Birds,1,LAMBDA(x,x+Birds)(2))", None),
            ("=K3+SUM(K3[Qty])", None),
        ] {
            assert_eq!(stored_table_references(entered, None, &table).as_deref(), stored, "{entered}");
        }
        for (before, after) in [
            ("=LET(_xlpm.Finch,11,_xlpm.Birds,SUM(Birds),_xlpm.Birds+_xlpm.Finch)",
                "=LET(_xlpm.Finch,11,_xlpm.Birds,SUM(Finch[]),_xlpm.Birds+_xlpm.Finch)"),
            ("=LET(_xlpm.Finch,ROWS(Birds),SUM(Birds[Qty]))", "=LET(_xlpm.Finch,ROWS(Finch),SUM(Finch[Qty]))"),
        ] {
            assert_eq!(rename_table(before, "Birds", "Finch").unwrap().as_deref(), Some(after));
        }
        assert_eq!(rename_table("=K3+SUM(K3[])", "K3", "Finch").unwrap().as_deref(), Some("=K3+SUM(Finch[])"));
        assert_eq!(lose_table("=K3+SUM(K3[])", "K3").as_deref(), Some("=K3+SUM(#REF!)"));
        assert_eq!(display_table_references("=SUM(K3[])", None), None);
    }

    /// Table Design's Table Name: the formulas of the workbook follow (dc-sei2d).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_sei2d__formulas_follow_the_name_of_a_table() {
        for (before, after) in [
            ("=SUM(Table1[Qty])+Table10[Qty]", Some("=SUM(Orders[Qty])+Table10[Qty]")),
            ("=ROWS(table1[])*COUNTA(Table1[[#Headers],[Unit price]])", Some("=ROWS(Orders[])*COUNTA(Orders[[#Headers],[Unit price]])")),
            ("=ROWS(Table1)", Some("=ROWS(Orders)")),
            ("=INDIRECT(\"Table1[Qty]\")", None),
            ("=LET(Table1,2,Table1*3)", None),
            ("=[Qty]*2", None),
            // A worksheet may have the table's name.
            ("=SUM(Table1[Qty])+Table1!A1", Some("=SUM(Orders[Qty])+Table1!A1")),
            ("=SUM(Table1[Qty],'Table1'!$A$1:$B$2,Table1:Sheet9!A1)", Some("=SUM(Orders[Qty],'Table1'!$A$1:$B$2,Table1:Sheet9!A1)")),
            ("=Table1!A1+Table1!Rate", None),
        ] {
            assert_eq!(rename_table(before, "Table1", "Orders").unwrap().as_deref(), after, "{before}");
        }
        assert!(rename_table("=SUM(Sheet1!Table1[Qty])", "Table1", "Orders").is_err());
        assert!(rename_table("=SUM(Table1!Table1[Qty])", "Table1", "Orders").is_err());
    }

    /// Convert to Range: "all cell references change to their equivalent absolute A1 style references" (Microsoft,
    /// "Using structured references with Excel tables"); with the sheet's name everywhere, and the row of a cell's own
    /// row relative (Excel 16.0.20625, 25 December 2026, dc-p1ef1).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_sei2d__references_to_a_table_become_its_cells() {
        let sheet = SheetId::from_parts(0, 1);
        let at = |row, column| CellKey::new(sheet, row, column).unwrap();
        let table = TableInfo {
            name: "Orders".into(),
            sheet,
            area: GridArea::new(at(1, 1), at(5, 3)).unwrap(),
            header_rows: 1,
            totals_rows: 1,
            columns: ["Area", "Qty", "Price"].map(str::to_owned).to_vec(),
        };
        let inside = Some(at(3, 3));
        let outside = Some(at(9, 9));
        let elsewhere = Some(CellKey::new(SheetId::from_parts(1, 1), 3, 3).unwrap());
        for (before, cell, after) in [
            ("=SUM(orders[Qty])", outside, "=SUM(Data!$B$2:$B$4)"),
            ("=SUM(Orders[Qty])", elsewhere, "=SUM(Data!$B$2:$B$4)"),
            ("=ROWS(Orders[])+ROWS(Orders)", outside, "=ROWS(Data!$A$2:$C$4)+ROWS(Data!$A$2:$C$4)"),
            ("=Orders[[#This Row],[Qty]]*[Price]", inside, "=Data!$B3*Data!$C$2:$C$4"),
            ("=COUNTA(Orders[[#Headers],[Qty]:[Price]])", outside, "=COUNTA(Data!$B$1:$C$1)"),
            ("=Orders[[#Totals],[Qty]]", None, "=Data!$B$5"),
        ] {
            assert_eq!(table_as_range(before, &table, cell, "Data!").unwrap().as_deref(), Some(after), "{before}");
        }
        assert_eq!(table_as_range("=SUM(Other[Qty])+[Qty]", &table, outside, "Data!"), Ok(None));
        assert!(table_as_range("=Orders[[#This Row],[Qty]]", &table, outside, "Data!").is_err());
    }

    /// dc-cpr: table and column names compare as workbook names do (Excel 16.0, 2026-09-15:
    /// `UMSÄTZE[GRÖSSE]`, `UMSÄTZE[GRÖßE]` and `umsätze[größe]` name `Umsätze[Größe]`, and
    /// `[ΜΈΓΕΘΟΣ]` and `[μέγεθοσ]` name `[Μέγεθος]`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_cpr__table_and_column_names_compare_as_workbook_names() {
        for (held, written) in [
            ("Umsätze", "UMSÄTZE"),
            ("Umsätze", "umsätze"),
            ("Größe", "GRÖSSE"),
            ("Größe", "GRÖßE"),
            ("Größe", "größe"),
            ("Μέγεθος", "ΜΈΓΕΘΟΣ"),
            ("Μέγεθος", "μέγεθοσ"),
        ] {
            assert!(same_name(held, written), "{held} / {written}");
        }
        assert!(!same_name("Μέγεθος", "ΜΕΓΕΘΟΣ"), "accents stay significant");
        assert!(!same_name("Isik", "\u{0130}sik"), "İ is not I");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_bracket_grammar_splits_tables_sections_and_columns() {
        let p = |text: &str| parse(text).unwrap();
        assert_eq!(p("Sales[Qty]").columns, ["Qty"]);
        assert_eq!(p("Sales[Qty]").table.as_deref(), Some("Sales"));
        assert_eq!(p("Sales[]").columns, Vec::<String>::new());
        assert_eq!(p("Sales[#All]").sections, [Section::All]);
        assert_eq!(p("Sales[#This Row]").sections, [Section::ThisRow]);
        let both = p("Sales[[#Headers],[#Data]]");
        assert_eq!(both.sections, [Section::Headers, Section::Data]);
        let row = p("Sales[[#This Row],[Unit '[Price']]]");
        assert_eq!(row.sections, [Section::ThisRow]);
        assert_eq!(row.columns, ["Unit [Price]"]);
        assert_eq!(p("Sales[@[Unit '[Price']]]").columns, ["Unit [Price]"]);
        assert_eq!(p("Sales[@Qty]").columns, ["Qty"]);
        assert_eq!(p("[@Qty]").table, None);
        assert_eq!(
            p("Sales[[Qty]:[Unit '[Price']]]").columns,
            ["Qty", "Unit [Price]"]
        );
        assert_eq!(p("Sales[[#Headers],[Name]:[Qty]]").columns, ["Name", "Qty"]);
        assert_eq!(p("Sales[It''s]").columns, ["It's"]);
        assert!(parse("Sales[Qty").is_none());
        assert!(parse("Sales[Qty]x").is_none());
        assert!(parse("[Qty]]").is_none());
    }
}
