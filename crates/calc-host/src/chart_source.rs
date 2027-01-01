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
    // A source may be whole columns: only the cells that hold something are looked at.
    let first = area.first();
    let held: Vec<_> = model.cells(area).into_iter().flatten().collect();
    // A formula is read as what it gives: a text is a label, as a typed one is.
    let formulas = held.iter().filter(|(_, input)| matches!(input, crate::CellInput::Formula(_))).map(|(at, _)| *at).collect();
    let given = crate::conditional::cell_values(host, formulas);
    let cells: SourceCells = held
        .into_iter()
        .map(|(at, input)| {
            let date = || host.number_format(at).is_some_and(crate::copy::date_format);
            let kind = match (input, given.get(&at)) {
                (crate::CellInput::Text(_), _) => SourceCell::Text,
                (_, Some(value)) if value.as_text().is_some() => SourceCell::Text,
                (crate::CellInput::Number(_), _) if date() => SourceCell::Date,
                (_, Some(value)) if value.as_number().is_some() && date() => SourceCell::Date,
                _ => SourceCell::Other,
            };
            ((at.row() - first.row(), at.column() - first.column()), kind)
        })
        .collect();
    let (rows, columns) = (area.row_count(), area.column_count());
    let (label_rows, label_columns) = source_blocks(&cells, rows, columns);
    let is_table = model
        .definitions()
        .tables()
        .iter()
        .any(|t| t.sheet == area.sheet() && t.area == area);
    let by_rows = explicit.unwrap_or_else(|| {
        !is_table && source_by_rows(&cells, rows, columns, label_rows, label_columns, kept)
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

/// The cells of a source that hold something, by row and column from its first cell.
type SourceCells = std::collections::BTreeMap<(u32, u32), SourceCell>;

/// What a source cell holds, for reading a range as labels and data.
#[derive(Clone, Copy, PartialEq)]
enum SourceCell {
    Text,
    /// A number with a date format.
    Date,
    /// Any other number, a logical or an error.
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
fn source_blocks(cells: &SourceCells, rows: u32, columns: u32) -> (u32, u32) {
    if cells.is_empty() {
        return (1.min(rows - 1), 1.min(columns - 1));
    }
    let width = columns as usize;
    // Of each column, from the row that the walk has reached: its text cells; and its last rows with a label and with
    // anything that no label holds, both counted from 1.
    let (mut texts, mut last_label, mut last_other) = (vec![0_u32; width], vec![0_u32; width], vec![0_u32; width]);
    for (&(row, column), &kind) in cells {
        let at = column as usize;
        texts[at] += u32::from(kind == SourceCell::Text);
        if kind == SourceCell::Text || (kind == SourceCell::Date && column == 0) {
            last_label[at] = row + 1;
        } else {
            last_other[at] = row + 1;
        }
    }
    let mut best: Option<((u32, u32, u32), (u32, u32))> = None;
    // By the number of label columns: whether every row above the walk is a label row.
    let mut rows_ok = vec![true; width];
    for hr in 0..rows {
        let mut text_in_data: u32 = texts.iter().sum();
        for hc in 0..width {
            if rows_ok[hc] {
                // Smaller is better in the first slot: negate the others by reading them as largest wins.
                let score = (u32::MAX - text_in_data, hr + hc as u32, hc as u32);
                if best.is_none_or(|(b, _)| score > b) {
                    best = Some((score, (hr, hc as u32)));
                }
            }
            // The next number of label columns takes this one, which has to be a label column.
            if last_other[hc] > hr || last_label[hc] <= hr {
                break;
            }
            text_in_data -= texts[hc];
        }
        // The walk goes on below this row, where it is a label row for some number of label columns.
        let (mut text, mut plain, mut end) = (false, true, width);
        let mut some = false;
        let mut judge = |from: usize, to: usize, label: bool| {
            for ok in &mut rows_ok[from..to] {
                *ok &= label;
                some |= *ok;
            }
        };
        for (&(_, column), &kind) in cells.range((hr, 0)..=(hr, u32::MAX)).rev() {
            judge(column as usize + 1, end, text && plain);
            end = column as usize + 1;
            if kind == SourceCell::Text {
                texts[column as usize] -= 1;
            }
            if kind == SourceCell::Text || (kind == SourceCell::Date && hr == 0) {
                text = true;
            } else {
                plain = false;
            }
        }
        judge(0, end, text && plain);
        if !some {
            break;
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
    cells: &SourceCells,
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
            !(label_columns > 0 && cells.iter().any(|(&(row, column), &kind)| column == 0 && row >= label_rows && kind == SourceCell::Date))
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// The rule as it reads: every number of label rows and columns, each looked at in full.
    fn by_the_rule(cells: &SourceCells, rows: u32, columns: u32) -> (u32, u32) {
        if cells.is_empty() {
            return (1.min(rows - 1), 1.min(columns - 1));
        }
        let label = |line: Vec<Option<&SourceCell>>, first: bool| {
            line.iter().flatten().all(|kind| **kind == SourceCell::Text || (first && **kind == SourceCell::Date)) && line.iter().any(Option::is_some)
        };
        let mut best = None;
        for hr in 0..rows {
            for hc in 0..columns {
                if (0..hr).all(|r| label((hc..columns).map(|c| cells.get(&(r, c))).collect(), r == 0))
                    && (0..hc).all(|c| label((hr..rows).map(|r| cells.get(&(r, c))).collect(), c == 0))
                {
                    let text = cells.iter().filter(|((r, c), kind)| *r >= hr && *c >= hc && **kind == SourceCell::Text).count() as u32;
                    let score = (u32::MAX - text, hr + hc, hc);
                    if best.is_none_or(|(held, _)| score > held) {
                        best = Some((score, (hr, hc)));
                    }
                }
            }
        }
        best.map_or((0, 0), |(_, blocks)| blocks)
    }

    #[test]
    fn labels_are_found_in_one_walk_as_by_the_rule() {
        let mut state = 7_u32;
        let mut next = |below: u32| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) % below
        };
        for _ in 0..20_000 {
            let (rows, columns, texts) = (1 + next(4), 1 + next(4), next(5));
            let mut cells = SourceCells::new();
            for row in 0..rows {
                for column in 0..columns {
                    match next(5 + texts) {
                        0 => {}
                        1 => drop(cells.insert((row, column), SourceCell::Date)),
                        2 => drop(cells.insert((row, column), SourceCell::Other)),
                        _ => drop(cells.insert((row, column), SourceCell::Text)),
                    }
                }
            }
            assert_eq!(source_blocks(&cells, rows, columns), by_the_rule(&cells, rows, columns), "{rows} by {columns}: {:?}", cells.keys());
        }
        let tall: SourceCells = (0..200_000).map(|row| ((row, 0), SourceCell::Text)).collect();
        assert_eq!(source_blocks(&tall, 1_048_576, 2), (200_000, 0), "the most label lines");
    }
}
