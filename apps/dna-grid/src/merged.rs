//! Merged areas drawn as one cell (dc-971p.73).
//!
//! Excel draws a merged area as one cell: no grid lines inside it, the upper-left cell's value
//! laid out across the whole area, and one selection outline around it. The worksheet table gives
//! the first shown cell of the area the span of the area's shown rows and columns and leaves out
//! the cells it covers. Hidden rows and columns are not shown, so they add nothing to the span. A
//! pane edge or a gap between the shown bands splits the area into pieces, each pane drawing its
//! own part as Excel's panes do; only the piece holding the upper-left cell shows its value.

use calc_skin::grid::{Area, Key};
use std::collections::BTreeMap;

/// One drawn part of a merged area: the table cell at its first shown row and column, spanning
/// `rows` shown rows and `columns` shown columns up to `last` (row, column).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    pub merge: Area,
    pub last: (u32, u32),
    pub rows: u32,
    pub columns: u32,
}

impl Piece {
    /// Whether this piece holds the merged area's upper-left cell, whose value the area shows.
    pub fn holds_anchor(self, first: (u32, u32)) -> bool {
        first == (self.merge.0.2, self.merge.0.3)
    }
}

/// What the table draws at one shown (row, column) of a merged area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    /// The first cell of a piece: it spans the piece.
    Host(Piece),
    /// A cell the piece's host covers: the table leaves it out.
    Covered,
}

/// The slots of the merged areas over the shown rows and columns. `rows` and `columns` list the
/// shown positions in table order, each with its segment: positions of one segment are drawn side
/// by side, and a piece never crosses from one segment to the next.
pub(crate) fn slots(merges: &[Area], rows: &[(u32, usize)], columns: &[(u32, usize)]) -> BTreeMap<(u32, u32), Slot> {
    let mut slots = BTreeMap::new();
    for &merge in merges {
        let Area(first, last) = merge;
        if (first.2, first.3) == (last.2, last.3) {
            continue;
        }
        let row_runs = runs(rows, first.2, last.2);
        let column_runs = runs(columns, first.3, last.3);
        for row_run in &row_runs {
            for column_run in &column_runs {
                let (Some(&top), Some(&bottom)) = (row_run.first(), row_run.last()) else { continue };
                let (Some(&start), Some(&end)) = (column_run.first(), column_run.last()) else { continue };
                let piece = Piece {
                    merge,
                    last: (bottom, end),
                    rows: row_run.len() as u32,
                    columns: column_run.len() as u32,
                };
                for &row in row_run {
                    for &column in column_run {
                        let slot = if (row, column) == (top, start) { Slot::Host(piece) } else { Slot::Covered };
                        slots.insert((row, column), slot);
                    }
                }
            }
        }
    }
    slots
}

/// The shown positions from `first` to `last`, split where the segment changes.
fn runs(shown: &[(u32, usize)], first: u32, last: u32) -> Vec<Vec<u32>> {
    let mut runs: Vec<Vec<u32>> = Vec::new();
    let mut segment = None;
    for &(position, part) in shown {
        if !(first..=last).contains(&position) {
            segment = None;
            continue;
        }
        match runs.last_mut() {
            Some(run) if segment == Some(part) => run.push(position),
            _ => runs.push(vec![position]),
        }
        segment = Some(part);
    }
    runs
}

/// The cell `key` and the cells its slot spans: itself when it is not part of a merged area.
pub(crate) fn extent(key: Key, slot: Option<Slot>) -> Area {
    match slot {
        Some(Slot::Host(piece)) => Area(key, Key(key.0, key.1, piece.last.0, piece.last.1)),
        _ => Area(key, key),
    }
}

/// The far edges belong to the last cell of the drawn piece. Each
/// shared edge is drawn once, unless the neighbour is off the page.
pub(crate) fn borders(
    drawn: Area,
    cells: &BTreeMap<Key, &calc_skin::WorkbookCell>,
    visible: impl Fn(Key) -> bool,
) -> calc_skin::CellBorders {
    let Area(first, last) = drawn;
    let mut edges = cells.get(&first).map(|cell| cell.borders).unwrap_or_default();
    if first != last {
        let corner = cells.get(&last).map(|cell| cell.borders).unwrap_or_default();
        (edges.bottom, edges.right) = (corner.bottom, corner.right);
    }
    let Key(sheet, generation, row, column) = first;
    let above = Key(sheet, generation, row - 1, column);
    let left = Key(sheet, generation, row, column - 1);
    if edges.top.is_some() && row > 1 && visible(above) && cells.get(&above).is_some_and(|cell| cell.borders.bottom.is_some()) {
        edges.top = None;
    }
    if edges.left.is_some() && column > 1 && visible(left) && cells.get(&left).is_some_and(|cell| cell.borders.right.is_some()) {
        edges.left = None;
    }
    edges
}

/// Whether two areas of one sheet share a cell.
pub(crate) fn overlaps(a: Area, b: Area) -> bool {
    a.0.2 <= b.1.2 && b.0.2 <= a.1.2 && a.0.3 <= b.1.3 && b.0.3 <= a.1.3
}

/// Which edges of `area` (top, bottom, start, end) run along the drawn cell `drawn`.
pub(crate) fn edges(area: Area, drawn: Area) -> (bool, bool, bool, bool) {
    let rows = drawn.0.2..=drawn.1.2;
    let columns = drawn.0.3..=drawn.1.3;
    (rows.contains(&area.0.2), rows.contains(&area.1.2), columns.contains(&area.0.3), columns.contains(&area.1.3))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(first: (u32, u32), last: (u32, u32)) -> Area {
        Area(Key(1, 0, first.0, first.1), Key(1, 0, last.0, last.1))
    }

    fn shown(positions: impl IntoIterator<Item = u32>, segment: usize) -> Vec<(u32, usize)> {
        positions.into_iter().map(|position| (position, segment)).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tab_and_enter_cycle_through_anchors_in_both_directions() {
        use super::super::{Selection, Sheet, SourceRef, Walk};
        let key = |(r, c)| Key(1, 0, r, c);
        let merges = [area((2, 2), (3, 4)), area((5, 1), (6, 2))];
        let mut selection = Selection {
            seq: 0,
            active: Some(key((2, 1))),
            target: SourceRef::Cells { sheet: Sheet(1, 0), areas: vec![area((2, 1), (3, 5)), merges[1]] },
            grouped: Vec::new(),
            item: None,
        };
        for (forward, backward, stops) in [
            (Walk::Right, Walk::Left, [(2, 1), (2, 2), (2, 5), (3, 1), (3, 5), (5, 1)]),
            (Walk::Down, Walk::Up, [(2, 1), (3, 1), (2, 2), (2, 5), (3, 5), (5, 1)]),
        ] {
            for next in stops.iter().cycle().skip(1).take(stops.len()) {
                assert!(forward.in_selection(&mut selection, &merges));
                assert_eq!(selection.active, Some(key(*next)));
            }
            for next in stops.iter().rev() {
                assert!(backward.in_selection(&mut selection, &merges));
                assert_eq!(selection.active, Some(key(*next)));
            }
        }
    }

    /// Merge & Center over B2:D3 draws one cell: B2 spans two rows and three columns and the five
    /// cells it covers are left out of the table.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_merged_area_is_one_cell_spanning_its_rows_and_columns() {
        let merge = area((2, 2), (3, 4));
        let slots = slots(&[merge], &shown(1..=10, 0), &shown(1..=6, 0));
        assert_eq!(slots.get(&(2, 2)), Some(&Slot::Host(Piece { merge, last: (3, 4), rows: 2, columns: 3 })));
        let covered: Vec<_> = slots.iter().filter(|(_, slot)| **slot == Slot::Covered).map(|(at, _)| *at).collect();
        assert_eq!(covered, [(2, 3), (2, 4), (3, 2), (3, 3), (3, 4)]);
        assert_eq!(slots.len(), 6);
        assert!(slots.get(&(1, 2)).is_none() && slots.get(&(2, 5)).is_none());
    }

    /// A hidden column inside the area adds nothing to the span; a single-cell area is no merge.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hidden_positions_add_nothing_to_the_span() {
        let merge = area((2, 2), (2, 4));
        let columns = shown([1, 2, 4, 5], 0);
        let slots = slots(&[merge, area((7, 1), (7, 1))], &shown(1..=10, 0), &columns);
        assert_eq!(slots.get(&(2, 2)), Some(&Slot::Host(Piece { merge, last: (2, 4), rows: 1, columns: 2 })));
        assert_eq!(slots.get(&(2, 4)), Some(&Slot::Covered));
        assert_eq!(slots.len(), 2);
    }

    /// Frozen rows 1-3 over a page from row 40: B2:B45 draws as B2:B3 in the frozen pane and
    /// B40:B45 below it. Only the frozen piece holds B2's value; the page's piece shows none.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_pane_edge_splits_the_area_into_pieces() {
        let merge = area((2, 2), (45, 2));
        let mut rows = shown(1..=3, 1);
        rows.extend(shown(40..=75, 2));
        let slots = slots(&[merge], &rows, &shown(1..=6, 0));
        let frozen = Piece { merge, last: (3, 2), rows: 2, columns: 1 };
        let page = Piece { merge, last: (45, 2), rows: 6, columns: 1 };
        assert_eq!(slots.get(&(2, 2)), Some(&Slot::Host(frozen)));
        assert_eq!(slots.get(&(40, 2)), Some(&Slot::Host(page)));
        assert!(frozen.holds_anchor((2, 2)) && !page.holds_anchor((40, 2)));
        assert_eq!(slots.values().filter(|slot| **slot == Slot::Covered).count(), 6);
    }

    /// The selection outline and the clipboard marquee follow the drawn cell's outer edges.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_spanning_cell_draws_the_edges_of_its_area() {
        let merge = area((2, 2), (3, 4));
        let slots = slots(&[merge], &shown(1..=10, 0), &shown(1..=6, 0));
        let drawn = extent(Key(1, 0, 2, 2), slots.get(&(2, 2)).copied());
        assert_eq!(drawn, merge);
        assert!(overlaps(merge, drawn) && !overlaps(area((4, 2), (4, 4)), drawn));
        assert_eq!(edges(merge, drawn), (true, true, true, true));
        assert_eq!(edges(area((1, 1), (3, 4)), drawn), (false, true, false, true));
    }
}
