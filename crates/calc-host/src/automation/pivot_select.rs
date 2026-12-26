//! `PivotTable.PivotSelect`: the parts of a PivotTable that a text such as `Region[East]` names (Excel 16.0.20729,
//! dc-2y7n7.1).
use super::pivot_macros::{items_of, name_of};
use super::pivot_tables::OWNER;
use super::{AutoError, AutoValue, Call, Handlers, InvokeKind, ObjectRef, Reply, WorkbookAutomation, geometry, report};
use crate::HostState;
use crate::pivot_cell::{path, row_label_columns};
use calc_doc_model::pivot::{PivotAxisItem, PivotTable};
use calc_object_model::PivotFieldKey;
use calc_value::{CellKey, GridArea};

/// Rows and columns of the table, from its first cell.
type Block = ((u32, u32), (u32, u32));

/// One name of the text.
struct Name {
    field: Option<String>,
    /// The item, or nothing for all of a field.
    item: Option<String>,
    /// Whether the lines with values and those with the subtotals are meant.
    data: bool,
    total: bool,
}

/// The lines of one axis that a name means.
struct Lines {
    rows: bool,
    level: usize,
    /// The place of each line, and whether it has a subtotal of the field.
    lines: Vec<(u32, bool)>,
}

fn failed() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn absent() -> AutoError {
    AutoError::excel(1004, "An item name cannot be found. Check that you've typed the name correctly and the item is present in the PivotTable report.")
}

/// The text without its quotes. A number needs them.
fn unquoted(text: &str) -> Result<String, AutoError> {
    match text.strip_prefix('\'').and_then(|text| text.strip_suffix('\'')) {
        Some(inner) => Ok(inner.replace("''", "'")),
        None if text.is_empty() || text.parse::<f64>().is_ok() => Err(failed()),
        None => Ok(text.to_owned()),
    }
}

/// `text` at the marks that stand outside quotes and brackets.
fn split(text: &str, mark: char) -> Vec<&str> {
    let (mut parts, mut from, mut quoted, mut depth) = (Vec::new(), 0, false, 0);
    for (at, c) in text.char_indices() {
        if c == mark && !quoted && depth == 0 {
            parts.push(&text[from..at]);
            from = at + c.len_utf8();
        }
        match c {
            '\'' => quoted = !quoted,
            '[' if !quoted => depth += 1,
            ']' if !quoted => depth -= 1,
            _ => {}
        }
    }
    parts.push(&text[from..]);
    parts
}

fn names(text: &str) -> Result<Vec<Name>, AutoError> {
    split(text, ' ').into_iter().filter(|part| !part.is_empty()).map(|part| {
        let Some((field, inner)) = part.strip_suffix(']').and_then(|part| {
            let field = split(part, '[')[0];
            Some((field, part[field.len()..].strip_prefix('[')?))
        }) else {
            return Ok(Name { field: None, item: Some(unquoted(part)?), data: true, total: false });
        };
        let parts = split(inner, ';');
        let (data, total) = match parts.get(1) {
            None => (true, false),
            Some(kinds) => {
                let mut held = (false, false);
                for kind in kinds.split(',') {
                    match kind.trim().to_ascii_lowercase().as_str() {
                        "data" => held.0 = true,
                        "total" => held.1 = true,
                        _ => return Err(failed()),
                    }
                }
                held
            }
        };
        let item = if parts[0].eq_ignore_ascii_case("all") { None } else { Some(unquoted(parts[0])?) };
        Ok(Name { field: Some(unquoted(field)?), item, data, total })
    }).collect()
}

/// Lines that follow each other, as few runs as there are.
fn runs(lines: impl IntoIterator<Item = u32>) -> Vec<(u32, u32)> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for line in lines {
        match runs.last_mut() {
            Some(run) if run.1 + 1 == line => run.1 = line,
            _ => runs.push((line, line)),
        }
    }
    runs
}

struct Parts<'a> {
    table: &'a PivotTable,
    /// The place of the first value, and of the first row with column labels.
    row: u32,
    column: u32,
    header: u32,
    last: (u32, u32),
}

impl<'a> Parts<'a> {
    fn of(table: &'a PivotTable) -> Option<Self> {
        let number = |name: &str| table.location.get(name)?.parse().ok();
        let (first, last) = (table.area.first(), table.area.last());
        Some(Self {
            table,
            row: number("firstDataRow")?,
            column: number("firstDataCol")?,
            header: number("firstHeaderRow")?,
            last: (last.row() - first.row(), last.column() - first.column()),
        })
    }

    /// The lines of the item `item` of a field, or of all its items.
    fn lines(&self, field: usize, item: Option<usize>, name: &Name) -> Option<Lines> {
        let find = |axis: &[i32]| axis.iter().position(|own| usize::try_from(*own) == Ok(field));
        let (rows, level, items): (_, _, &[PivotAxisItem]) = match find(&self.table.row_fields) {
            Some(level) => (true, level, &self.table.row_items),
            None => (false, find(&self.table.column_fields)?, &self.table.col_items),
        };
        let lines = (0..items.len()).filter_map(|at| {
            let path = path(items, at).filter(|path| path.len() > level && item.is_none_or(|item| path[level] as usize == item))?;
            let total = items[at].kind != "data" && path.len() == level + 1;
            (if total { name.total } else { name.data }).then_some((at as u32, total))
        }).collect();
        Some(Lines { rows, level, lines })
    }

    /// The columns of one of several value fields, whose names stand right over the values. The names on the rows, or over
    /// another field, are not known.
    fn value_columns(&self, value: u32) -> Option<Lines> {
        let level = self.table.column_fields.len().checked_sub(1).filter(|&level| self.table.column_fields[level] == -2)?;
        let lines = (0..).zip(&self.table.col_items).filter(|(_, item)| item.data_index == value).map(|(at, _)| (at, false)).collect();
        Some(Lines { rows: false, level, lines })
    }

    /// These columns of value fields, each with its name but for those of the totals.
    fn named_values(&self, columns: impl IntoIterator<Item = u32>, mode: i64) -> Vec<Block> {
        columns.into_iter().filter_map(|at| {
            let named = self.table.col_items.get(at as usize)?.kind == "data";
            let first = if named && mode != 2 { self.row - 1 } else { self.row };
            let last = if mode == 1 { self.row - 1 } else { self.last.0 };
            (first <= last).then_some(((first, last), (at + self.column, at + self.column)))
        }).collect()
    }

    /// The labels of lines, those of a subtotal over all the columns or rows of labels from its own on.
    fn labels(&self, lines: &Lines) -> Vec<Block> {
        let (own, end) = if lines.rows {
            (row_label_columns(self.table)[lines.level], self.column - 1)
        } else {
            (self.header + lines.level as u32, self.row - 1)
        };
        let mut blocks: Vec<Block> = Vec::new();
        for &(at, total) in &lines.lines {
            let (at, across) = (at + if lines.rows { self.row } else { self.column }, (own, if total { end } else { own }));
            match blocks.last_mut() {
                Some((along, held)) if along.1 + 1 == at && *held == across => along.1 = at,
                _ => blocks.push(((at, at), across)),
            }
        }
        blocks.into_iter().map(|(along, across)| if lines.rows { (along, across) } else { (across, along) }).collect()
    }

    /// The values of these lines, over the whole of the other axis.
    fn values(&self, rows: bool, lines: impl IntoIterator<Item = u32>) -> Vec<Block> {
        runs(lines).into_iter().map(|(first, last)| if rows {
            ((first + self.row, last + self.row), (self.column, self.last.1))
        } else {
            ((self.row, self.last.0), (first + self.column, last + self.column))
        }).collect()
    }

    /// The labels and the values, as one block each where they stand side by side.
    fn both(labels: Vec<Block>, values: Vec<Block>) -> Vec<Block> {
        let joined: Vec<Block> = labels.iter().zip(&values).filter_map(|(label, value)| {
            (label.0 == value.0 && label.1.1 + 1 == value.1.0).then_some((label.0, (label.1.0, value.1.1)))
                .or_else(|| (label.1 == value.1 && label.0.1 + 1 == value.0.0).then_some(((label.0.0, value.0.1), label.1)))
        }).collect();
        if labels.len() == values.len() && joined.len() == labels.len() { joined } else { labels.into_iter().chain(values).collect() }
    }

    fn area(&self, ((top, bottom), (left, right)): Block) -> Option<GridArea> {
        let first = self.table.area.first();
        let at = |row, column| CellKey::new(first.sheet(), first.row() + row, first.column() + column).ok();
        GridArea::new(at(top, left)?, at(bottom, right)?).ok()
    }
}

/// The cells that `text` names: the labels and the values, the labels (1), or the values (2).
fn named(host: &HostState, table: &PivotTable, text: &str, mode: i64) -> Result<Vec<GridArea>, AutoError> {
    let parts = Parts::of(table).filter(|_| !table.collapsed && !table.is_frame()).ok_or_else(failed)?;
    let of = |labels: Vec<Block>, values: Vec<Block>| match mode {
        0 => Parts::both(labels, values),
        1 => labels,
        _ => values,
    };
    let whole = ((parts.row, parts.last.0), (parts.column, parts.last.1));
    let blocks = if text.trim().is_empty() {
        match mode {
            0 => vec![((0, parts.last.0), (0, parts.last.1))],
            1 => vec![((0, parts.last.0), (0, parts.column - 1)), ((0, parts.row - 1), (parts.column, parts.last.1))],
            _ => vec![whole],
        }
    } else {
        // The name of a value field needs no quotes, though it has spaces.
        let bare = (0..table.data_fields.len() as u32).any(|value| {
            let own = host.model().definitions().pivots().caches.caches.get(&table.cache_id).and_then(|cache| name_of(table, cache, PivotFieldKey::Data(value)));
            own.is_some_and(|own| calc_value::workbook_names_equal(&own, text.trim()))
        });
        let names = if bare { vec![Name { field: None, item: Some(text.trim().to_owned()), data: true, total: false }] } else { names(text)? };
        let grand = |items: &[PivotAxisItem]| (0..items.len() as u32).filter(|&at| items[at as usize].kind == "grand").collect::<Vec<_>>();
        let cache = host.model().definitions().pivots().caches.caches.get(&table.cache_id).ok_or_else(failed)?;
        let is = |own: Option<String>, name: &str| own.is_some_and(|own| calc_value::workbook_names_equal(&own, name));
        let field_named = |name: &str| table.row_fields.iter().chain(&table.column_fields).copied().filter_map(|field| u32::try_from(field).ok())
            .find(|field| is(name_of(table, cache, PivotFieldKey::Source(*field)), name));
        let item_named = |field: u32, name: &str| -> Result<Option<usize>, AutoError> {
            Ok(items_of(host, table, field)?.into_iter().find(|item| calc_value::workbook_names_equal(&item.1, name)).map(|item| item.0))
        };
        let values = table.attributes.get("dataCaption").map_or("Values", String::as_str);
        // The value field that a name means, by its place.
        let value_named = |name: &Name| {
            let text = name.item.as_deref().filter(|_| name.field.as_deref().is_none_or(|field| field.eq_ignore_ascii_case(values)))?;
            (name.field.is_some() || field_named(text).is_none()).then_some(())?;
            (0..table.data_fields.len() as u32).find(|value| is(name_of(table, cache, PivotFieldKey::Data(*value)), text))
        };
        let value_lines = |value: u32| parts.value_columns(value)
            .ok_or_else(|| AutoError::not_modelled("PivotTable.PivotSelect of one of several value fields that are not the last of the columns", OWNER));
        let several = table.data_fields.len() > 1;
        let only = match &names[..] {
            [Name { field: None, item: Some(name), .. }] => Some(name.as_str()),
            _ => None,
        };
        if only.is_some_and(|name| name.eq_ignore_ascii_case("Row Grand Total")) {
            let lines = grand(&table.col_items);
            let labels = runs(lines.iter().map(|line| line + parts.column)).into_iter().map(|columns| ((parts.row - 1, parts.row - 1), columns)).collect();
            of(labels, parts.values(false, lines))
        } else if only.is_some_and(|name| name.eq_ignore_ascii_case("Column Grand Total")) {
            let lines = grand(&table.row_items);
            let labels = runs(lines.iter().map(|line| line + parts.row)).into_iter().map(|rows| (rows, (0, parts.column - 1))).collect();
            of(labels, parts.values(true, lines))
        } else if let [name] = &names[..] && let Some(value) = value_named(name).filter(|_| several || name.field.is_none()) {
            if several {
                parts.named_values(value_lines(value)?.lines.into_iter().map(|line| line.0), mode)
            } else if mode == 1 {
                Vec::new()
            } else {
                vec![whole]
            }
        } else {
            let mut held = Vec::new();
            let mut of_value = false;
            for name in &names {
                if several && let Some(value) = value_named(name) {
                    of_value = true;
                    held.push(value_lines(value)?);
                    continue;
                }
                let lines = match (&name.field, &name.item) {
                    (Some(field), item) => {
                        let field = field_named(field).ok_or_else(absent)?;
                        let item = item.as_ref().map(|item| item_named(field, item)?.ok_or_else(absent)).transpose()?;
                        parts.lines(field as usize, item, name)
                    }
                    (None, Some(text)) => match field_named(text) {
                        Some(field) => parts.lines(field as usize, None, name),
                        None => {
                            let mut found = None;
                            for field in table.row_fields.iter().chain(&table.column_fields).filter_map(|field| u32::try_from(*field).ok()) {
                                if let Some(item) = item_named(field, text)? {
                                    found = parts.lines(field as usize, Some(item), name);
                                    break;
                                }
                            }
                            found
                        }
                    },
                    (None, None) => None,
                };
                held.push(lines.ok_or_else(absent)?);
            }
            match &held[..] {
                [lines] => of(parts.labels(lines), parts.values(lines.rows, lines.lines.iter().map(|line| line.0))),
                // A value field under an item of the columns has its name over the values.
                several if of_value && several.iter().all(|lines| !lines.rows) => {
                    let columns = (0..table.col_items.len() as u32).filter(|at| several.iter().all(|lines| lines.lines.iter().any(|line| line.0 == *at)));
                    parts.named_values(columns, mode)
                }
                // Several names are where they cross, and have no labels.
                _ if mode == 1 => Vec::new(),
                several => {
                    let crossing = |rows: bool, count: u32| runs((0..count).filter(|at| several.iter().filter(|lines| lines.rows == rows).all(|lines| lines.lines.iter().any(|line| line.0 == *at))));
                    let columns = crossing(false, parts.last.1 + 1 - parts.column);
                    crossing(true, parts.last.0 + 1 - parts.row).into_iter().flat_map(|rows| columns.iter().map(move |columns| {
                        ((rows.0 + parts.row, rows.1 + parts.row), (columns.0 + parts.column, columns.1 + parts.column))
                    })).collect()
                }
            }
        }
    };
    let areas: Vec<_> = blocks.into_iter().filter_map(|block| parts.area(block)).collect();
    if areas.is_empty() { Err(failed()) } else { Ok(areas) }
}

impl WorkbookAutomation {
    pub(super) fn register_pivot_select(handlers: &mut Handlers<Self>) {
        handlers.on("PivotTable", "PivotSelect", InvokeKind::Method, Self::pivot_select);
    }

    /// `PivotTable.PivotSelect(Name, Mode, UseStandardName)`. The standard names are the English ones, which are the
    /// only ones here.
    fn pivot_select(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 3 {
            return Err(geometry::bad_count());
        }
        let text = report::text_arg(call.arg(0))?;
        let mode = match call.arg(1) {
            AutoValue::Missing | AutoValue::Empty => 0,
            mode => geometry::integer(mode)?,
        };
        if !(0..=2).contains(&mode) {
            return Err(AutoError::not_modelled("PivotTable.PivotSelect of buttons, blanks or the first row", OWNER));
        }
        let mut areas = Vec::new();
        self.read_pivot_host(target, |host, table| {
            areas = named(host, table, &text, mode)?;
            Ok(AutoValue::Empty)
        })?;
        self.select_areas(&areas, "PivotTable", "PivotSelect")
    }
}
