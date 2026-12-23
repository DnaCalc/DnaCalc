//! Which cells a chart made over a selection plots, and how Excel reads them as series, names and categories
//! (dc-piw0 Q6, Q21, Q22): shared by `Shapes.AddChart2`, `Chart.SetSourceData` and the page's Insert Chart.

use calc_value::{CellKey, GridArea};

use crate::HostState;

/// How Excel reads a source range (dc-piw0 Q6, Q21): a block of label rows on top and label
/// columns on the left, the rest the data (`source_blocks`). Series run along rows or
/// columns (`source_by_rows`); a series' name is its label cells, the categories the label
/// lines across the series. A range that is exactly a table is plotted in columns.
pub(crate) fn source_layout(
    host: &HostState,
    area: GridArea,
    explicit: Option<bool>,
    kept: Option<bool>,
) -> SourceLayout {
    let model = host.model();
    let kind_at = |row: u32, column: u32| {
        let Ok(at) = CellKey::new(
            area.sheet(),
            area.first().row() + row,
            area.first().column() + column,
        ) else {
            return SourceCell::Blank;
        };
        match model.cell(at) {
            None => SourceCell::Blank,
            Some(crate::CellInput::Text(_)) => SourceCell::Text,
            Some(crate::CellInput::Number(_))
                if host.number_format(at).is_some_and(crate::copy::date_format) =>
            {
                SourceCell::Date
            }
            Some(_) => SourceCell::Other,
        }
    };
    let (rows, columns) = (area.row_count(), area.column_count());
    let (label_rows, label_columns) = source_blocks(&kind_at, rows, columns);
    let is_table = model
        .definitions()
        .tables()
        .iter()
        .any(|t| t.sheet == area.sheet() && t.area == area);
    let by_rows = explicit.unwrap_or_else(|| {
        !is_table && source_by_rows(&kind_at, rows, columns, label_rows, label_columns, kept)
    });
    // Series in rows: names in the label columns, categories in the label rows.
    let (headers, categories) = if by_rows {
        (label_columns, label_rows)
    } else {
        (label_rows, label_columns)
    };
    SourceLayout {
        rows: by_rows,
        headers,
        categories,
    }
}

/// The data a chart made over `area` plots: a single cell with a value stands for its current region; a range stands
/// for itself when it holds a value.
pub(crate) fn data_region(host: &HostState, area: GridArea) -> Option<GridArea> {
    let sheet = area.sheet();
    let model = host.model();
    let filled = |row: u32, column: u32| {
        CellKey::new(sheet, row, column)
            .ok()
            .and_then(|at| model.cell(at))
            .is_some()
    };
    let any = |top: u32, left: u32, bottom: u32, right: u32| {
        (top..=bottom).any(|r| (left..=right).any(|c| filled(r, c)))
    };
    let (mut top, mut left) = (area.first().row(), area.first().column());
    let (mut bottom, mut right) = (area.last().row(), area.last().column());
    if area.cell_count() > 1 {
        return any(top, left, bottom, right).then_some(area);
    }
    if !filled(top, left) {
        return None;
    }
    // The current region: grow the rectangle while a ring of cells around it holds a value.
    loop {
        let (t, l) = (top.saturating_sub(1).max(1), left.saturating_sub(1).max(1));
        let (b, r) = ((bottom + 1).min(1_048_576), (right + 1).min(16_384));
        let grown = (t, l, b, r) != (top, left, bottom, right) && {
            // Only the new ring needs a look.
            any(t, l, t, r) && t != top
                || any(b, l, b, r) && b != bottom
                || any(t, l, b, l) && l != left
                || any(t, r, b, r) && r != right
        };
        if !grown {
            break;
        }
        let (nt, nl, nb, nr) = (
            if t != top && any(t, l, t, r) { t } else { top },
            if l != left && any(t, l, b, l) {
                l
            } else {
                left
            },
            if b != bottom && any(b, l, b, r) {
                b
            } else {
                bottom
            },
            if r != right && any(t, r, b, r) {
                r
            } else {
                right
            },
        );
        (top, left, bottom, right) = (nt, nl, nb, nr);
    }
    let first = CellKey::new(sheet, top, left).ok()?;
    let last = CellKey::new(sheet, bottom, right).ok()?;
    GridArea::new(first, last).ok()
}

/// How `Chart.SetSourceData` reads a range: along rows or columns, with series names and
/// categories.
pub(crate) struct SourceLayout {
    pub(crate) rows: bool,
    pub(crate) headers: u32,
    pub(crate) categories: u32,
}

/// What a source cell holds, for reading a range as labels and data.
#[derive(Clone, Copy, PartialEq)]
enum SourceCell {
    Blank,
    Text,
    /// A number with a date format.
    Date,
    /// Any other number, a logical, an error or a formula.
    Other,
}

/// The label rows and label columns of a `rows` x `columns` source (Excel 16.0, Q21, 28 cases): the
/// top `label_rows` rows and left `label_columns` columns, the rest the data; at least one data row
/// and column stay. A label row holds, right of the label columns, only text or blanks with some
/// text (a date too in the first row); a label column likewise below the label rows. The reading
/// with the fewest text cells left among the data wins, then the most label lines, then the most
/// label columns (text-only data reads as one data cell under multi-line labels). A range with
/// nothing in it takes one label row and one label column. Reading the range as a block of labels
/// and data is the rule that fits the recorded cases; it is not Excel's documented text.
fn source_blocks(kind: &dyn Fn(u32, u32) -> SourceCell, rows: u32, columns: u32) -> (u32, u32) {
    if (0..rows).all(|r| (0..columns).all(|c| kind(r, c) == SourceCell::Blank)) {
        return (1.min(rows - 1), 1.min(columns - 1));
    }
    let label_line = |cells: &mut dyn Iterator<Item = SourceCell>, first: bool| {
        let (mut text, mut ok) = (false, true);
        for cell in cells {
            match cell {
                SourceCell::Text => text = true,
                SourceCell::Date if first => text = true,
                SourceCell::Blank => {}
                _ => ok = false,
            }
        }
        ok && text
    };
    let mut best: Option<((u32, u32, u32), (u32, u32))> = None;
    for hr in 0..rows {
        for hc in 0..columns {
            let rows_ok =
                (0..hr).all(|r| label_line(&mut (hc..columns).map(|c| kind(r, c)), r == 0));
            let columns_ok =
                (0..hc).all(|c| label_line(&mut (hr..rows).map(|r| kind(r, c)), c == 0));
            if !rows_ok || !columns_ok {
                continue;
            }
            let text_in_data = (hr..rows)
                .flat_map(|r| (hc..columns).map(move |c| (r, c)))
                .filter(|(r, c)| kind(*r, *c) == SourceCell::Text)
                .count() as u32;
            // Smaller is better in the first slot: negate the others by reading them as largest wins.
            let score = (u32::MAX - text_in_data, hr + hc, hc);
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, (hr, hc)));
            }
        }
    }
    best.map_or((0, 0), |(_, blocks)| blocks)
}

/// Whether Excel plots a source along rows when PlotBy is omitted (Q21): a single column along
/// columns, a single row along rows, otherwise along the side with fewer data points per series
/// (more data rows than columns: columns; fewer: rows); equal, rows, unless the label column
/// holds dates (columns). A square source (as many rows as columns) on a chart that already has series keeps the
/// orientation they have (Q22: after xlRows an omitted PlotBy stays in rows, after xlColumns in columns, whatever the
/// cells hold); a source with more rows than columns, or fewer, is plotted by the rule whatever the chart had (m1).
fn source_by_rows(
    kind: &dyn Fn(u32, u32) -> SourceCell,
    rows: u32,
    columns: u32,
    label_rows: u32,
    label_columns: u32,
    kept: Option<bool>,
) -> bool {
    if columns == 1 {
        return false;
    }
    if rows == 1 {
        return true;
    }
    if let (true, Some(kept)) = (rows == columns, kept) {
        return kept;
    }
    let (data_rows, data_columns) = (rows - label_rows, columns - label_columns);
    match data_rows.cmp(&data_columns) {
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Equal => {
            !(label_columns > 0 && (label_rows..rows).any(|r| kind(r, 0) == SourceCell::Date))
        }
    }
}

