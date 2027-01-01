//! Rewriting a formula's references for a structural edit (L3, dc-m3u): rows or columns inserted
//! or deleted, a sheet renamed or removed. [`transform_formula`] takes a formula's text as a file
//! stores it (A1 notation, no leading `=`) and its cell before the edit, and gives the text the
//! edit leaves, every other character kept as written.
//!
//! The rules are Excel's for its reference adjustment (Microsoft's "Insert or delete rows and
//! columns" and "Move or copy cells"): a reference on the edited sheet moves with the cells it
//! names, whether its coordinates are relative or absolute (`$`); a range that the inserted rows
//! fall inside grows; a range some of whose rows are deleted shrinks; a reference all of whose
//! cells are deleted becomes `#REF!` (`Sheet2!#REF!` with its qualifier); a reference pushed past
//! the grid's last row or column becomes `#REF!`, and a range is cut at the grid's edge. The axis
//! arithmetic is ported from OxCalc 1bd514ef (`src/oxcalc-core/src/grid/reference_engine/
//! transform.rs`, `transform_structural_axis_index` and `transform_structural_axis_range`); its
//! own reference model and payload codecs are left behind. A renamed sheet is renamed in every
//! qualifier that names it, quoted when its new name needs quotes; a removed sheet's qualifier
//! becomes `#REF!` (`#REF!A1`), and a run of sheets loses an end that is removed to the next sheet
//! inward.
//!
//! Left as written: a 3-D reference under a row or column edit of one of its sheets (Excel
//! 16.0.20430, 2026-10-25, through COM: `=SUM(Ja:Ma!A1:A3)`, `=SUM(Ja:Ma!B5)`, `=SUM(Ja:Fe!A2:B2)`
//! and `=SUM(Fe:Ma!$A$4)` kept their text when a row was inserted on Fe or on Ja, a row deleted on
//! Ma and a column inserted on Fe, and read the cells now there), a structured reference (its table
//! moves in the document), and reference text a function reads (INDIRECT's).
//!
//! A defined name's formula ([`transform_name`], dc-10y) moves only the coordinates it holds
//! absolute: its relative ones are offsets from the cell that uses it, which no edit changes. Excel
//! 16.0.20430 (2026-10-25), names defined relative to Nm!C3: LeftCell (`RC[-1]`, stored `Nm!XFD1`)
//! and AboveCell (`R[-1]C`, `Nm!A1048576`) kept their text when column A and row 1 were inserted on
//! Nm and row 3 deleted; ColA (`Nm!$A1`) became `Nm!$B1` when column A was inserted and kept it
//! when a row was; Abs (`Nm!$A$1`) became `Nm!$B$1`, then `Nm!$B$2`.

use super::bind::{ReferenceSite, bind_references};
use super::notation;
use super::{
    AxisRef, FormulaAnchor, ReferenceCatalog, ReferenceNotation, ReferenceShape, SheetTarget,
};
use crate::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TextSpan, Token, TokenKind};
use calc_func::value::{CellKey, GridArea, MAX_COLUMNS, MAX_ROWS, SheetId};

/// The rows or the columns of a sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditAxis {
    /// Edit addresses by row.
    Rows,
    /// Edit addresses by column.
    Columns,
}

/// A structural edit, as [`transform_formula`] applies it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum StructuralEdit {
    /// Insert or delete cells within one row/column stripe. Whole axes use Insert/Delete.
    ShiftCells {
        /// The rectangle to insert or delete.
        area: GridArea,
        /// Shift along rows when true and columns when false.
        down: bool,
        /// Insert cells when true and delete them when false.
        insert: bool,
    },
    /// `count` rows or columns inserted on `sheet` before the 1-based position `first`.
    Insert {
        /// Worksheet receiving the inserted bands.
        sheet: SheetId,
        /// Whether the bands are rows or columns.
        axis: EditAxis,
        /// One-based index of the first new band.
        first: u32,
        /// Number of bands inserted.
        count: u32,
    },
    /// `count` rows or columns deleted on `sheet` from the 1-based position `first`.
    Delete {
        /// Worksheet losing the deleted bands.
        sheet: SheetId,
        /// Whether the bands are rows or columns.
        axis: EditAxis,
        /// One-based index of the first band removed.
        first: u32,
        /// Number of bands removed.
        count: u32,
    },
    /// `sheet` renamed to `name`.
    RenameSheet {
        /// Worksheet identity being renamed.
        sheet: SheetId,
        /// New worksheet name.
        name: String,
    },
    /// `sheet` copied as `name`: what a formula or name of the copy reads (Excel 16.0.20625, 2026-12-22,
    /// dc-99tlz). A reference that names `sheet` names the copy; a run of sheets with `sheet` at an end is
    /// `#REF!` (measured for a copy placed after the run's other end).
    CopySheet {
        /// Worksheet identity being copied.
        sheet: SheetId,
        /// Name of the new worksheet.
        name: String,
    },
    /// `sheet` removed; `order` is the workbook's sheets, with their names, in their order before
    /// the removal.
    RemoveSheet {
        /// Worksheet identity being removed.
        sheet: SheetId,
        /// Ordered worksheet identities and names before removal.
        order: Vec<(SheetId, String)>,
    },
    /// `sheet` moved to the zero-based position `to` of the order after the move; `order` is the
    /// workbook's sheets, with their names, in their order before it. A 3-D reference with `sheet`
    /// at one end, moved across its other end, loses the moved end to the sheet that was next to
    /// it inside the span (Excel 16.0.20625.20108, engine cases ref3d-end-across,
    /// ref3d-start-across and ref3d-two-sheets; dc-6u6r3).
    MoveSheet {
        /// Worksheet identity being moved.
        sheet: SheetId,
        /// Ordered worksheet identities and names before the move.
        order: Vec<(SheetId, String)>,
        /// Zero-based position of the sheet after the move.
        to: usize,
    },
    /// The cells of `area` moved (cut and pasted) so that its top-left cell is `to`, on the same
    /// sheet or another (dc-09v, dc-gf0); `source_name` and `target_name` are the names of
    /// `area`'s sheet and `to`'s, as the workbook holds them. A defined name's reference moves
    /// only when every coordinate it holds is absolute.
    MoveCells {
        /// Source area whose cells are moving.
        area: GridArea,
        /// Destination of the source area’s top-left cell.
        to: CellKey,
        /// Source worksheet name as stored in the workbook.
        source_name: String,
        /// Destination worksheet name as stored in the workbook.
        target_name: String,
    },
}

impl StructuralEdit {
    /// Locations retained by a live Range, splitting partial cuts and cell shifts into
    /// areas. This shares the structural arithmetic used by command scope transforms.
    pub fn tracked_areas(&self, area: GridArea) -> Vec<GridArea> {
        let split = match self {
            Self::MoveCells { area: source, .. } => Some(*source),
            Self::ShiftCells {
                area: band, down, ..
            } if band.sheet() == area.sheet() => Some(
                if *down {
                    GridArea::new(
                        CellKey::new(band.sheet(), 1, band.first().column()).expect("stripe"),
                        CellKey::new(band.sheet(), MAX_ROWS, band.last().column()).expect("stripe"),
                    )
                } else {
                    GridArea::new(
                        CellKey::new(band.sheet(), band.first().row(), 1).expect("stripe"),
                        CellKey::new(band.sheet(), band.last().row(), MAX_COLUMNS).expect("stripe"),
                    )
                }
                .expect("one sheet"),
            ),
            _ => None,
        };
        if let Some(common) = split.and_then(|band| area.intersection(band)) {
            let mut pieces = area.subtract(common);
            pieces.extend(self.area(common));
            pieces
        } else {
            self.area(area).into_iter().collect()
        }
    }

    /// Where the 1-based position `index` on `axis` of `sheet` lies after the edit: `None` when
    /// the edit deletes it or pushes it past the grid's edge.
    pub fn position(&self, sheet: SheetId, axis: EditAxis, index: u32) -> Option<u32> {
        match self {
            StructuralEdit::Insert {
                sheet: edited,
                axis: on,
                first,
                count,
            } if *edited == sheet && *on == axis => {
                transform_index(index, Change::Insert(*first, *count), max(axis))
            }
            StructuralEdit::Delete {
                sheet: edited,
                axis: on,
                first,
                count,
            } if *edited == sheet && *on == axis => {
                transform_index(index, Change::Delete(*first, *count), max(axis))
            }
            _ => Some(index),
        }
    }

    /// Whether a cut puts something else in the cell `at`.
    pub fn overwrites(&self, at: CellKey) -> bool {
        let Self::MoveCells { area, to, .. } = self else { return false };
        !area.contains(at)
            && at.sheet() == to.sheet()
            && at.row().checked_sub(to.row()).is_some_and(|row| row < area.row_count())
            && at.column().checked_sub(to.column()).is_some_and(|column| column < area.column_count())
    }

    /// The cell `at` moves to; `None` when the edit deletes it (its row, its column or its sheet)
    /// or pushes it off the grid.
    pub fn cell(&self, at: CellKey) -> Option<CellKey> {
        if let Self::ShiftCells { area, down, insert } = self {
            if area.sheet() != at.sheet() {
                return Some(at);
            }
            let (cross, low, high, index, first, count, size) = if *down {
                (
                    at.column(),
                    area.first().column(),
                    area.last().column(),
                    at.row(),
                    area.first().row(),
                    area.row_count(),
                    MAX_ROWS,
                )
            } else {
                (
                    at.row(),
                    area.first().row(),
                    area.last().row(),
                    at.column(),
                    area.first().column(),
                    area.column_count(),
                    MAX_COLUMNS,
                )
            };
            if !(low..=high).contains(&cross) {
                return Some(at);
            }
            let changed = transform_index(
                index,
                if *insert {
                    Change::Insert(first, count)
                } else {
                    Change::Delete(first, count)
                },
                size,
            )?;
            return CellKey::new(
                at.sheet(),
                if *down { changed } else { at.row() },
                if *down { at.column() } else { changed },
            )
            .ok();
        }
        if let StructuralEdit::MoveCells { area, to, .. } = self {
            if !area.contains(at) {
                return Some(at);
            }
            let row = i64::from(at.row()) + i64::from(to.row()) - i64::from(area.first().row());
            let column =
                i64::from(at.column()) + i64::from(to.column()) - i64::from(area.first().column());
            return CellKey::new(
                to.sheet(),
                u32::try_from(row).ok()?,
                u32::try_from(column).ok()?,
            )
            .ok();
        }
        if let StructuralEdit::RemoveSheet { sheet, .. } = self
            && *sheet == at.sheet()
        {
            return None;
        }
        let row = self.position(at.sheet(), EditAxis::Rows, at.row())?;
        let column = self.position(at.sheet(), EditAxis::Columns, at.column())?;
        CellKey::new(at.sheet(), row, column).ok()
    }

    /// The area `area` covers after the edit, as a range reference to it is adjusted: grown by
    /// rows or columns inserted inside it, shrunk by those deleted from it, cut at the grid's
    /// edge; `None` when every cell of it is deleted (or its sheet removed).
    pub fn area(&self, area: GridArea) -> Option<GridArea> {
        if let Self::ShiftCells {
            area: band,
            down,
            insert,
        } = self
        {
            if band.sheet() != area.sheet() {
                return Some(area);
            }
            let contained = if *down {
                area.first().column() >= band.first().column()
                    && area.last().column() <= band.last().column()
            } else {
                area.first().row() >= band.first().row() && area.last().row() <= band.last().row()
            };
            if !contained {
                return Some(area);
            }
            let (start, end, first, count, size) = if *down {
                (
                    area.first().row(),
                    area.last().row(),
                    band.first().row(),
                    band.row_count(),
                    MAX_ROWS,
                )
            } else {
                (
                    area.first().column(),
                    area.last().column(),
                    band.first().column(),
                    band.column_count(),
                    MAX_COLUMNS,
                )
            };
            let (start, end) = transform_range(
                start,
                end,
                if *insert {
                    Change::Insert(first, count)
                } else {
                    Change::Delete(first, count)
                },
                size,
            )?;
            return GridArea::new(
                CellKey::new(
                    area.sheet(),
                    if *down { start } else { area.first().row() },
                    if *down { area.first().column() } else { start },
                )
                .ok()?,
                CellKey::new(
                    area.sheet(),
                    if *down { end } else { area.last().row() },
                    if *down { area.last().column() } else { end },
                )
                .ok()?,
            )
            .ok();
        }
        if let StructuralEdit::MoveCells { area: moved, .. } = self {
            if !(moved.contains(area.first()) && moved.contains(area.last())) {
                return Some(area);
            }
            return GridArea::new(self.cell(area.first())?, self.cell(area.last())?).ok();
        }
        if let StructuralEdit::RemoveSheet { sheet, .. } = self
            && *sheet == area.sheet()
        {
            return None;
        }
        let (first, last) = (area.first(), area.last());
        let (top, bottom) = self.range(area.sheet(), EditAxis::Rows, first.row(), last.row())?;
        let (left, right) = self.range(
            area.sheet(),
            EditAxis::Columns,
            first.column(),
            last.column(),
        )?;
        GridArea::new(
            CellKey::new(area.sheet(), top, left).ok()?,
            CellKey::new(area.sheet(), bottom, right).ok()?,
        )
        .ok()
    }

    fn range(&self, sheet: SheetId, axis: EditAxis, start: u32, end: u32) -> Option<(u32, u32)> {
        match self {
            StructuralEdit::Insert {
                sheet: edited,
                axis: on,
                first,
                count,
            } if *edited == sheet && *on == axis => {
                transform_range(start, end, Change::Insert(*first, *count), max(axis))
            }
            StructuralEdit::Delete {
                sheet: edited,
                axis: on,
                first,
                count,
            } if *edited == sheet && *on == axis => {
                transform_range(start, end, Change::Delete(*first, *count), max(axis))
            }
            _ => Some((start, end)),
        }
    }
}

fn max(axis: EditAxis) -> u32 {
    match axis {
        EditAxis::Rows => MAX_ROWS,
        EditAxis::Columns => MAX_COLUMNS,
    }
}

/// An axis edit: positions inserted before `.0`, or deleted from `.0`, `.1` of them.
#[derive(Clone, Copy)]
enum Change {
    Insert(u32, u32),
    Delete(u32, u32),
}

/// Ported from OxCalc's `transform_structural_axis_index`: where one position goes.
fn transform_index(index: u32, change: Change, max: u32) -> Option<u32> {
    match change {
        Change::Insert(before, count) => {
            if index < before {
                return Some(index);
            }
            let moved = index.checked_add(count)?;
            (moved <= max).then_some(moved)
        }
        Change::Delete(first, count) => {
            let last = first + (count - 1);
            if index < first {
                Some(index)
            } else if index <= last {
                None
            } else {
                Some(index - count)
            }
        }
    }
}

/// Ported from OxCalc's `transform_structural_axis_range`: where a run of positions goes; `None`
/// when every one of them is deleted or pushed past the edge.
fn transform_range(start: u32, end: u32, change: Change, max: u32) -> Option<(u32, u32)> {
    // A run over the whole sheet stays whole, however it was written (engine case wholelines-copied).
    if (start, end) == (1, max) && !matches!(change, Change::Delete(1, count) if count >= max) {
        return Some((start, end));
    }
    match change {
        Change::Insert(before, count) => {
            if before > end {
                return Some((start, end));
            }
            if before <= start {
                let moved = start.checked_add(count)?;
                if moved > max {
                    return None;
                }
                return Some((moved, end.saturating_add(count).min(max)));
            }
            Some((start, end.saturating_add(count).min(max)))
        }
        Change::Delete(first, count) => {
            let last = first + (count - 1);
            if last < start {
                return Some((start - count, end - count));
            }
            if first > end {
                return Some((start, end));
            }
            let overlap = end.min(last) - start.max(first) + 1;
            let length = end - start + 1;
            if overlap == length {
                return None;
            }
            let new_start = if first <= start { first } else { start };
            Some((new_start, new_start + (length - overlap) - 1))
        }
    }
}

/// The text `edit` leaves of the formula `text` (as a file stores it, without `=`) in the cell
/// `at` before the edit, its sheets resolved through `catalog`, the workbook before the edit; `None`
/// when the edit changes none of its references. See the module documentation.
pub fn transform_formula(
    text: &str,
    at: CellKey,
    edit: &StructuralEdit,
    catalog: &dyn ReferenceCatalog,
) -> Option<String> {
    transform(text, at, Some(edit), catalog, false, None)
}

/// A qualifier as a formula writes it: `Data!`, `First:Last!`, `[1]Data!` or `[1]!` (an empty sheet).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenQualifier {
    /// The workbook it names, `None` for the formula's own.
    pub book: Option<crate::reference::ExternalBookRef>,
    /// The worksheet, or the first of a run of worksheets.
    pub sheet: String,
    /// The last worksheet of a run.
    pub last: Option<String>,
}

impl WrittenQualifier {
    fn of(token: &Token) -> Option<Self> {
        let text = match token.kind() {
            TokenKind::BracketedQualifier | TokenKind::Identifier => token.text().trim_end_matches('!').to_owned(),
            TokenKind::QuotedIdentifier => unquoted(token.text()),
            _ => return None,
        };
        let (book, sheets) = match text.split_once('[').and_then(|(folder, rest)| Some((folder, rest.split_once(']')?))) {
            Some((folder, (book, sheets))) => (Some(match book.parse::<u32>() {
                Ok(number) if folder.is_empty() => crate::reference::ExternalBookRef::Number(number),
                _ => crate::reference::ExternalBookRef::File(book.to_owned()),
            }), sheets.to_owned()),
            None => (None, text),
        };
        let (sheet, last) = match sheets.split_once(':') {
            Some((first, last)) => (first.to_owned(), Some(last.to_owned())),
            None => (sheets, None),
        };
        Some(Self { book, sheet, last })
    }

    /// As a formula writes it that names its workbook `book`: a link's number or a file name (`None`: the formula's own
    /// workbook). Without `!`.
    pub fn written(&self, book: Option<&str>) -> String {
        let plain = |name: &str| name.is_empty() || plain_qualifier_identifier(name);
        let sheets = self.last.as_ref().map_or_else(|| self.sheet.clone(), |last| format!("{}:{last}", self.sheet));
        match book {
            Some(book) if plain(&self.sheet) && self.last.as_deref().is_none_or(plain)
                && (book.bytes().all(|unit| unit.is_ascii_digit()) || plain(book)) => format!("[{book}]{sheets}"),
            Some(book) => format!("'[{}]{}'", book.replace('\'', "''"), sheets.replace('\'', "''")),
            None => match &self.last {
                Some(last) => format_sheet_span_qualifier(&self.sheet, last),
                None => format_sheet_qualifier(&self.sheet),
            },
        }
    }
}

/// How the formulas of another workbook name what they read there: each qualifier as the formula has it, with the one
/// it gets, without `!`.
pub type Qualify<'a> = &'a dyn Fn(&WrittenQualifier) -> String;

/// The formula `text` of the cell `at` as another workbook holds it: every qualifier as `qualify` gives it. `moving` is
/// the cut that takes the cell there, whose sheets are named as that workbook names them.
pub fn transform_for_workbook(
    text: &str,
    at: CellKey,
    moving: Option<&StructuralEdit>,
    catalog: &dyn ReferenceCatalog,
    qualify: Qualify<'_>,
) -> Option<String> {
    transform(text, at, moving, catalog, false, Some(qualify))
}

/// [`transform_for_workbook`] for what a defined name refers to.
pub fn transform_name_for_workbook(
    text: &str,
    sheet: SheetId,
    moving: Option<&StructuralEdit>,
    catalog: &dyn ReferenceCatalog,
    qualify: Qualify<'_>,
) -> Option<String> {
    let a1 = CellKey::new(sheet, 1, 1).expect("A1 lies on the grid");
    transform(text, a1, moving, catalog, true, Some(qualify))
}

/// The formula `text` (without `=`) with the worksheet of the cell `at`, named `sheet`, in front of each reference that
/// names none: what a name refers to when it is given `=$A$1`. `None` when nothing changes.
pub fn with_own_sheet(text: &str, at: CellKey, sheet: &str, catalog: &dyn ReferenceCatalog) -> Option<String> {
    let source = format!("={text}");
    let tree = crate::parse_formula(&source);
    if !tree.diagnostics().is_empty() {
        return None;
    }
    let mut units: Vec<u16> = source.encode_utf16().collect();
    let mut places: Vec<usize> = bind_references(&tree, ReferenceNotation::A1, FormulaAnchor::new(at), catalog)
        .into_iter()
        .filter(|site| !site.structured && !site.this_row)
        .filter(|site| site.binding.as_ref().is_ok_and(|operand| matches!(operand.sheet, SheetTarget::Anchor)))
        .filter(|site| !units[site.span.start..site.span.end()].contains(&u16::from(b'!')))
        .map(|site| site.span.start)
        .collect();
    places.sort_unstable();
    places.dedup();
    if places.is_empty() {
        return None;
    }
    let qualifier: Vec<u16> = sheet_qualifier(sheet).encode_utf16().collect();
    for place in places.into_iter().rev() {
        units.splice(place..place, qualifier.iter().copied());
    }
    String::from_utf16(&units[1..]).ok()
}

/// `Sheet!` as a qualifier needs it; the name of a sheet of another workbook has it in front: `[1]Sheet`, `[Book2.xlsx]Sheet`.
pub fn sheet_qualifier(name: &str) -> String {
    // The name of a worksheet has no brackets.
    match name.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
        Some((book, sheet)) => {
            let own = WrittenQualifier { book: None, sheet: sheet.to_owned(), last: None };
            format!("{}!", own.written(Some(book)))
        }
        None => format!("{}!", format_sheet_qualifier(name)),
    }
}

/// The text `edit` leaves of a defined name's formula `text` (as a file stores it, without `=`,
/// its relative coordinates relative to A1 of `sheet`), `None` when the edit changes none of its
/// references: a row or column edit moves only the coordinates the name holds absolute on the
/// edited axis (see the module documentation).
pub fn transform_name(
    text: &str,
    sheet: SheetId,
    edit: &StructuralEdit,
    catalog: &dyn ReferenceCatalog,
) -> Option<String> {
    let a1 = CellKey::new(sheet, 1, 1).expect("A1 lies on the grid");
    transform(text, a1, Some(edit), catalog, true, None)
}

fn transform(
    text: &str,
    at: CellKey,
    edit: Option<&StructuralEdit>,
    catalog: &dyn ReferenceCatalog,
    name: bool,
    qualify: Option<Qualify<'_>>,
) -> Option<String> {
    let source = format!("={text}");
    let tree = crate::parse_formula(&source);
    if !tree.diagnostics().is_empty() {
        return None;
    }
    let units: Vec<u16> = source.encode_utf16().collect();
    let mut replacements: Vec<(TextSpan, String)> = Vec::new();
    match edit {
        None => {}
        Some(edit @ StructuralEdit::MoveCells {
            area,
            to,
            source_name,
            target_name,
        }) => {
            let anchor = FormulaAnchor::new(at);
            // A formula moves with the cells when its cell is one of them; a name never moves.
            let moving = !name && area.contains(at) && area.sheet() != to.sheet();
            let mv = Move {
                source: Rect::of(*area),
                source_sheet: area.sheet(),
                target: Rect::of(target_area(*area, *to)?),
                target_sheet: to.sheet(),
                source_qualifier: sheet_qualifier(source_name),
                target_qualifier: sheet_qualifier(target_name),
                moving,
                from_outside: source_name.starts_with('[') && !target_name.starts_with('['),
            };
            for site in bind_references(&tree, ReferenceNotation::A1, anchor, catalog).into_iter().chain(linked_sites(tree.root(), anchor, catalog)) {
                if name && !matches!(name_ends(&site, &units, edit), NameEnds::Absolute) {
                    continue;
                }
                if let Some(text) = move_site(&site, &units, anchor, &mv, catalog) {
                    replacements.push((site.span, text));
                }
            }
        }
        Some(edit @ (StructuralEdit::Insert { .. }
        | StructuralEdit::Delete { .. }
        | StructuralEdit::ShiftCells { .. })) => {
            let anchor = FormulaAnchor::new(at);
            for site in bind_references(&tree, ReferenceNotation::A1, anchor, catalog).into_iter().chain(linked_sites(tree.root(), anchor, catalog)) {
                if name {
                    match name_ends(&site, &units, edit) {
                        NameEnds::Absolute => {}
                        NameEnds::Relative => continue,
                        NameEnds::Mixed => {
                            if let Some(text) = mixed_name_site(&site, &units, anchor, edit) {
                                replacements.push((site.span, text));
                            }
                            continue;
                        }
                    }
                }
                if let Some(text) = axis_site(&site, &units, anchor, edit, catalog) {
                    replacements.push((site.span, text));
                }
            }
        }
        Some(StructuralEdit::RenameSheet { sheet, name }) => {
            sheet_span_tokens(tree.root(), &mut |first, last| {
                let renamed = |token: &Token| {
                    let written = unquoted(token.text());
                    if catalog.sheet_named(&written) == Some(*sheet) {
                        name.clone()
                    } else {
                        written
                    }
                };
                let (a, b) = (renamed(first), renamed(last));
                if (a.as_str(), b.as_str()) != (unquoted(first.text()).as_str(), unquoted(last.text()).as_str()) {
                    replacements.push((
                        TextSpan::covering(first.span(), last.span()),
                        format_sheet_span_qualifier(&a, &b),
                    ));
                }
            });
            qualifier_tokens(tree.root(), &mut |token| {
                let written = unquoted(token.text());
                if let Some((first, last)) = quoted_span(token) {
                    let renamed = |part: &str| {
                        if catalog.sheet_named(part) == Some(*sheet) {
                            name.clone()
                        } else {
                            part.to_owned()
                        }
                    };
                    let (a, b) = (renamed(&first), renamed(&last));
                    if (a.as_str(), b.as_str()) != (first.as_str(), last.as_str()) {
                        replacements.push((token.span(), format_sheet_span_qualifier(&a, &b)));
                    }
                } else if catalog.sheet_named(&written) == Some(*sheet) {
                    replacements.push((token.span(), format_sheet_qualifier(name)));
                }
            });
        }
        Some(StructuralEdit::CopySheet { sheet, name }) => {
            let copied = |part: &str| catalog.sheet_named(part) == Some(*sheet);
            let mut lost = |span: TextSpan| {
                let bang = usize::from(units.get(span.end()) == Some(&u16::from(b'!')));
                replacements.push((TextSpan::new(span.start, span.len + bang), "#REF!".to_owned()));
            };
            sheet_span_tokens(tree.root(), &mut |first, last| {
                if copied(&unquoted(first.text())) || copied(&unquoted(last.text())) {
                    lost(TextSpan::covering(first.span(), last.span()));
                }
            });
            let mut named = Vec::new();
            qualifier_tokens(tree.root(), &mut |token| {
                if let Some((first, last)) = quoted_span(token) {
                    if copied(&first) || copied(&last) {
                        lost(token.span());
                    }
                } else if copied(&unquoted(token.text())) {
                    named.push((token.span(), format_sheet_qualifier(name)));
                }
            });
            replacements.extend(named);
        }
        Some(StructuralEdit::RemoveSheet { sheet, order }) => {
            sheet_removal(tree.root(), *sheet, order, catalog, &mut replacements);
        }
        Some(StructuralEdit::MoveSheet { sheet, order, to }) => {
            sheet_move(tree.root(), *sheet, order, *to, catalog, &mut replacements);
        }
    }
    if let Some(qualify) = qualify {
        let mut named = Vec::new();
        written_qualifiers(tree.root(), &mut |span, written| {
            named.push((span, qualify(&written)));
        });
        // A reference that followed the cut is written whole.
        named.retain(|(span, _)| !replacements.iter().any(|(held, _)| held.start <= span.start && span.end() <= held.end()));
        replacements.extend(named);
    }
    if replacements.is_empty() {
        return None;
    }
    replacements.sort_by_key(|(span, _)| span.start);
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    let mut at_unit = 0;
    for (span, text) in replacements {
        if span.start < at_unit {
            continue;
        }
        out.extend_from_slice(&units[at_unit..span.start]);
        out.extend(text.encode_utf16());
        at_unit = span.end();
    }
    out.extend_from_slice(&units[at_unit..]);
    let rewritten = String::from_utf16(&out).ok()?;
    rewritten.strip_prefix('=').map(str::to_owned)
}

/// How a defined name's reference site holds its coordinates on the axis an edit edits: every one
/// absolute (the site moves as a cell formula's would), every one relative (an offset from the
/// cell that uses the name, which no edit changes: the site keeps its text), or a range with one
/// of each.
enum NameEnds {
    Absolute,
    Relative,
    Mixed,
}

/// One end of a reference as written, split into its column (`$` and letters) and row (`$` and
/// digits), either of which may be absent.
struct End<'t> {
    column_absolute: bool,
    letters: &'t str,
    row_absolute: bool,
    digits: &'t str,
}

fn parse_end(end: &str) -> End<'_> {
    let column_absolute =
        end.starts_with('$') && end[1..].starts_with(|c: char| c.is_ascii_alphabetic());
    let rest = if column_absolute { &end[1..] } else { end };
    let letters_len = rest.len()
        - rest
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .len();
    let (letters, rest) = rest.split_at(letters_len);
    let row_absolute = rest.starts_with('$');
    let digits = rest.trim_start_matches('$');
    End {
        column_absolute,
        letters,
        row_absolute,
        digits,
    }
}

impl End<'_> {
    /// Whether this end holds a coordinate on `axis`, and whether it is absolute.
    fn on(&self, axis: EditAxis) -> Option<bool> {
        match axis {
            EditAxis::Rows => (!self.digits.is_empty()).then_some(self.row_absolute),
            EditAxis::Columns => (!self.letters.is_empty()).then_some(self.column_absolute),
        }
    }
}

fn name_ends(site: &ReferenceSite, units: &[u16], edit: &StructuralEdit) -> NameEnds {
    // A table and its columns are named, whatever cell uses the name.
    if site.structured && !site.this_row {
        return NameEnds::Absolute;
    }
    let axis = match edit {
        StructuralEdit::Insert { axis, .. } | StructuralEdit::Delete { axis, .. } => *axis,
        StructuralEdit::ShiftCells { .. } => {
            return if [EditAxis::Rows, EditAxis::Columns]
                .into_iter()
                .all(|axis| matches!(name_ends_on(site, units, axis), NameEnds::Absolute))
            {
                NameEnds::Absolute
            } else {
                NameEnds::Relative
            };
        }
        StructuralEdit::MoveCells { .. } => {
            // A move changes a name's reference only when it holds every coordinate absolute.
            let all_absolute = [EditAxis::Rows, EditAxis::Columns]
                .into_iter()
                .all(|axis| matches!(name_ends_on(site, units, axis), NameEnds::Absolute));
            return if all_absolute {
                NameEnds::Absolute
            } else {
                NameEnds::Relative
            };
        }
        _ => return NameEnds::Absolute,
    };
    name_ends_on(site, units, axis)
}

/// How a defined name's reference site holds its coordinates on `axis` ([`name_ends`]).
fn name_ends_on(site: &ReferenceSite, units: &[u16], axis: EditAxis) -> NameEnds {
    let Ok(text) = String::from_utf16(&units[site.span.start..site.span.end()]) else {
        return NameEnds::Relative;
    };
    let (_, body) = split_qualifier(&text);
    let kinds: Vec<bool> = split_range(body)
        .iter()
        .filter_map(|end| parse_end(split_end(end).0).on(axis))
        .collect();
    if kinds.iter().all(|absolute| *absolute) {
        NameEnds::Absolute
    } else if kinds.iter().all(|absolute| !*absolute) {
        NameEnds::Relative
    } else {
        NameEnds::Mixed
    }
}

/// A defined name's range one of whose ends is absolute on the edited axis and the other
/// relative: the absolute coordinate moves with the edit, the relative one keeps its text, and
/// an absolute coordinate whose row or column the edit deletes makes the reference #REF!. Excel
/// 16.0.20430 (2026-10-25, dc-10y), names held as `R1C1:R[2]C1`, `RC1:R3C1`, `R1C1:R1C[1]` and
/// `R1C:R1C2`: inserting row 1 gave `R2C1:R[2]C1`, `RC1:R4C1`, `R2C1:R2C[1]` and `R2C:R2C2`;
/// inserting column A then `R2C2:R[2]C2`, `RC2:R4C2`, `R2C2:R2C[1]` and `R2C:R2C3`; deleting row 2
/// then #REF!, `RC2:R3C2`, #REF! and #REF!.
fn mixed_name_site(
    site: &ReferenceSite,
    units: &[u16],
    anchor: FormulaAnchor,
    edit: &StructuralEdit,
) -> Option<String> {
    let operand = site.binding.as_ref().ok()?;
    let (edited, axis) = match edit {
        StructuralEdit::Insert { sheet, axis, .. } | StructuralEdit::Delete { sheet, axis, .. } => {
            (*sheet, *axis)
        }
        _ => return None,
    };
    let sheet = match operand.sheet {
        SheetTarget::Anchor => anchor.sheet(),
        SheetTarget::Sheet(sheet) => sheet,
        SheetTarget::Deleted | SheetTarget::Span { .. } => return None,
    };
    if sheet != edited || site.this_row {
        return None;
    }
    let text = String::from_utf16(&units[site.span.start..site.span.end()]).ok()?;
    let (qualifier, body) = split_qualifier(&text);
    let mut written = Vec::new();
    for end in split_range(body) {
        let (end_text, end_qualifier) = split_end(end);
        let parsed = parse_end(end_text);
        let moved = match parsed.on(axis) {
            Some(true) => {
                let index = match axis {
                    EditAxis::Rows => parsed.digits.parse::<u32>().ok()?,
                    EditAxis::Columns => column_number(parsed.letters)?,
                };
                match edit.position(sheet, axis, index) {
                    Some(index) => Some(index),
                    None => return Some(format!("{qualifier}#REF!")),
                }
            }
            _ => None,
        };
        let column = if parsed.column_absolute { "$" } else { "" };
        let row = if parsed.row_absolute { "$" } else { "" };
        let (letters, digits) = match (axis, moved) {
            (EditAxis::Rows, Some(index)) => (parsed.letters.to_owned(), index.to_string()),
            (EditAxis::Columns, Some(index)) => (column_letters(index), parsed.digits.to_owned()),
            (_, None) => (parsed.letters.to_owned(), parsed.digits.to_owned()),
        };
        let column = if letters.is_empty() { "" } else { column };
        let row = if digits.is_empty() { "" } else { row };
        written.push(format!("{end_qualifier}{column}{letters}{row}{digits}"));
    }
    let rewritten = format!("{qualifier}{}", written.join(range_operator(body)));
    (rewritten != text).then_some(rewritten)
}

/// The two ends of a range with its first row and its first column first, each `$` staying with its own row or
/// column, as Excel writes a range: `D6:$C6` is `$C6:D6` and `H14:H$13` is `H$13:H14` (dc-v3ikr.6). `None` when the
/// ends are not two cells, two rows or two columns.
pub(super) fn ordered_ends(first: &str, last: &str) -> Option<(String, String)> {
    let written = |end: &End<'_>| -> Option<(Option<u32>, Option<u32>)> {
        let column = if end.letters.is_empty() { None } else { Some(column_number(end.letters)?) };
        let row = if end.digits.is_empty() { None } else { Some(end.digits.parse::<u32>().ok()?) };
        Some((column, row))
    };
    let (mut low, mut high) = (parse_end(first), parse_end(last));
    let ((low_column, low_row), (high_column, high_row)) = (written(&low)?, written(&high)?);
    if low_column.is_some() != high_column.is_some()
        || low_row.is_some() != high_row.is_some()
        || low_column.is_none() && low_row.is_none()
    {
        return None;
    }
    if low_column > high_column {
        std::mem::swap(&mut low.letters, &mut high.letters);
        std::mem::swap(&mut low.column_absolute, &mut high.column_absolute);
    }
    if low_row > high_row {
        std::mem::swap(&mut low.digits, &mut high.digits);
        std::mem::swap(&mut low.row_absolute, &mut high.row_absolute);
    }
    let text = |end: End<'_>| {
        let dollar = |absolute| if absolute { "$" } else { "" };
        format!("{}{}{}{}", dollar(end.column_absolute), end.letters, dollar(end.row_absolute), end.digits)
    };
    Some((text(low), text(high)))
}

/// The column number of letters (`A` 1, `AB` 28), case ignored; `None` past the grid.
fn column_number(letters: &str) -> Option<u32> {
    let mut number: u32 = 0;
    for c in letters.chars() {
        let digit = u32::from(c.to_ascii_uppercase()) - u32::from('A') + 1;
        number = number.checked_mul(26)?.checked_add(digit)?;
    }
    (1..=MAX_COLUMNS).contains(&number).then_some(number)
}

/// The text a reference site takes after a row or column edit, `None` when it keeps its own.
fn axis_site(
    site: &ReferenceSite,
    units: &[u16],
    anchor: FormulaAnchor,
    edit: &StructuralEdit,
    catalog: &dyn ReferenceCatalog,
) -> Option<String> {
    if let Some(ends) = qualified_pair(site, units, catalog) {
        return write_pair(&ends, |sheet, at| Some((None, edit.cell(CellKey::new(sheet, at.0, at.1).ok()?))));
    }
    let operand = site.binding.as_ref().ok()?;
    let (edited, axis) = match edit {
        StructuralEdit::Insert { sheet, axis, .. } | StructuralEdit::Delete { sheet, axis, .. } => {
            (*sheet, Some(*axis))
        }
        StructuralEdit::ShiftCells { area, down, .. } => (
            area.sheet(),
            Some(if *down {
                EditAxis::Rows
            } else {
                EditAxis::Columns
            }),
        ),
        _ => return None,
    };
    let sheet = match operand.sheet {
        SheetTarget::Anchor => anchor.sheet(),
        SheetTarget::Sheet(sheet) => sheet,
        SheetTarget::Deleted | SheetTarget::Span { .. } => return None,
    };
    if sheet != edited {
        return None;
    }
    let text = String::from_utf16(&units[site.span.start..site.span.end()]).ok()?;
    let (qualifier, body) = if site.structured { split_table_qualifier(&text) } else { split_qualifier(&text) };
    // A structured reference names its table and columns, which move with the cells.
    if site.structured {
        let gone = |area| edit.area(area).is_none();
        let read = operand.instantiate(anchor).ok()?;
        let lost = super::structured::loses_a_column(body, anchor.cell(), catalog, &gone)
            || (!site.this_row && !matches!(operand.shape, ReferenceShape::Deleted) && gone(read));
        return lost.then(|| format!("{qualifier}#REF!"));
    }
    if site.this_row {
        return None;
    }
    let placed = operand.instantiate(anchor).ok()?;
    let ends: Vec<&str> = split_range(body);
    let operator = range_operator(body);
    let deleted = || format!("{qualifier}#REF!");
    match operand.shape {
        ReferenceShape::Deleted => None,
        ReferenceShape::Cell(_) => {
            let moved = edit.cell(placed.first());
            let Some(moved) = moved else {
                return Some(deleted());
            };
            if moved == placed.first() {
                return None;
            }
            let [end] = ends[..] else { return None };
            Some(format!(
                "{qualifier}{}",
                cell_text(end, moved.row(), moved.column())
            ))
        }
        ReferenceShape::Area { .. } => {
            let Some(moved) = edit.area(placed).map(|moved| kept_at_the_edge(placed, moved, edit)) else {
                return Some(deleted());
            };
            if moved == placed {
                return None;
            }
            let [first, last] = ends[..] else { return None };
            let (first_text, first_qualifier) = split_end(first);
            let (last_text, last_qualifier) = split_end(last);
            let (first_text, last_text) = ordered_ends(first_text.trim(), last_text.trim())?;
            Some(format!(
                "{qualifier}{first_qualifier}{}{operator}{last_qualifier}{}",
                cell_text(&first_text, moved.first().row(), moved.first().column()),
                cell_text(&last_text, moved.last().row(), moved.last().column())
            ))
        }
        ReferenceShape::Rows { .. } | ReferenceShape::Columns { .. } => {
            let rows = matches!(operand.shape, ReferenceShape::Rows { .. });
            let axis = axis?;
            if (axis == EditAxis::Rows) != rows {
                return None;
            }
            let Some(moved) = edit.area(placed).map(|moved| kept_at_the_edge(placed, moved, edit)) else {
                return Some(deleted());
            };
            if moved == placed {
                return None;
            }
            let (start, end) = if rows {
                (moved.first().row(), moved.last().row())
            } else {
                (moved.first().column(), moved.last().column())
            };
            let pieces: Vec<(&str, &str)> = ends.iter().map(|end| split_end(end)).collect();
            let render = |piece: &str, index: u32| {
                let dollar = if piece.starts_with('$') { "$" } else { "" };
                if rows {
                    format!("{dollar}{index}")
                } else {
                    format!("{dollar}{}", column_letters(index))
                }
            };
            match pieces[..] {
                [(only, q)] => Some(format!(
                    "{qualifier}{q}{}:{q}{}",
                    render(only, start),
                    render(only, end)
                )),
                [(a, qa), (b, qb)] => {
                    let (a, b) = ordered_ends(a.trim(), b.trim())?;
                    Some(format!("{qualifier}{qa}{}{operator}{qb}{}", render(&a, start), render(&b, end)))
                }
                _ => None,
            }
        }
    }
}

/// A range whose end is the sheet's last row or column keeps that end when rows or columns are deleted: blank
/// ones come in there (Excel 16.0.20729, engine cases ms-shiftends-floor, -repeat, -width, -tail and
/// -spillcell: `=ROWS(A1048576:A1048576)` is 2 once row 2 is deleted, `=ROWS(A2:A1048576)` stays 1048575).
fn kept_at_the_edge(before: GridArea, after: GridArea, edit: &StructuralEdit) -> GridArea {
    let rows = match edit {
        StructuralEdit::Delete { axis, .. } => *axis == EditAxis::Rows,
        StructuralEdit::ShiftCells { down, insert: false, .. } => *down,
        _ => return after,
    };
    let last = after.last();
    let kept = if rows && before.last().row() == MAX_ROWS {
        CellKey::new(last.sheet(), MAX_ROWS, last.column())
    } else if !rows && before.last().column() == MAX_COLUMNS {
        CellKey::new(last.sheet(), last.row(), MAX_COLUMNS)
    } else {
        return after;
    };
    kept.ok().and_then(|last| GridArea::new(after.first(), last).ok()).unwrap_or(after)
}

/// One end of a range whose two ends both name their sheet.
struct PairEnd {
    qualifier: String,
    text: String,
    /// The sheet and the row and column, 1-based; `None` for an end that is `#REF!` already.
    cell: Option<(SheetId, (u32, u32))>,
}

/// The ends of `Data!A2:Data!A4`. Excel holds such a range as two cells and the range operator, so an edit
/// changes each end by itself, whatever it does to the cells between them (16.0.20729, engine cases
/// ms-shiftends: deleting row 2 leaves `Data!#REF!:Data!A3`, cutting A2 to B2 `Data!B2:Data!A4`).
fn qualified_pair(site: &ReferenceSite, units: &[u16], catalog: &dyn ReferenceCatalog) -> Option<[PairEnd; 2]> {
    if site.structured || site.this_row {
        return None;
    }
    let text = String::from_utf16(units.get(site.span.start..site.span.end())?).ok()?;
    let (qualifier, body) = split_qualifier(&text);
    if qualifier.is_empty() || range_operator(body) != ":" {
        return None;
    }
    let ends = split_range(body);
    let [first, last] = ends[..] else { return None };
    let (last, last_qualifier) = split_end(last.trim());
    if last_qualifier.is_empty() {
        return None;
    }
    let end = |qualifier: &str, text: &str| {
        let text = text.trim();
        let cell = if text.eq_ignore_ascii_case("#REF!") {
            None
        } else {
            let end = parse_end(text);
            let sheet = catalog.sheet_named(&unquoted(qualifier.strip_suffix('!')?))?;
            let row = end.digits.parse().ok().filter(|row| (1..=MAX_ROWS).contains(row))?;
            Some((sheet, (row, column_number(end.letters).filter(|column| *column <= MAX_COLUMNS)?)))
        };
        Some(PairEnd { qualifier: qualifier.to_owned(), text: text.to_owned(), cell })
    };
    Some([end(qualifier, first)?, end(last_qualifier, last)?])
}

/// The pair's text once `moved` gave each end's new qualifier, when it changes, and its new cell, `None` for
/// `#REF!`; nothing when both ends stay.
fn write_pair(
    ends: &[PairEnd; 2],
    moved: impl Fn(SheetId, (u32, u32)) -> Option<(Option<String>, Option<CellKey>)>,
) -> Option<String> {
    let mut changed = false;
    let mut written = Vec::with_capacity(2);
    for end in ends {
        let as_it_was = || format!("{}{}", end.qualifier, end.text);
        let Some((sheet, at)) = end.cell else {
            written.push(as_it_was());
            continue;
        };
        let (qualifier, cell) = moved(sheet, at)?;
        let text = match cell {
            Some(cell) if qualifier.is_none() && (cell.row(), cell.column()) == at => as_it_was(),
            Some(cell) => format!(
                "{}{}",
                qualifier.as_deref().unwrap_or(&end.qualifier),
                cell_text(&end.text, cell.row(), cell.column())
            ),
            None => format!("{}#REF!", end.qualifier),
        };
        changed |= text != as_it_was();
        written.push(text);
    }
    changed.then(|| written.join(":"))
}

/// A rectangle of one sheet, 1-based and inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    top: u32,
    left: u32,
    bottom: u32,
    right: u32,
}

impl Rect {
    fn of(area: GridArea) -> Rect {
        Rect {
            top: area.first().row(),
            left: area.first().column(),
            bottom: area.last().row(),
            right: area.last().column(),
        }
    }

    fn is_rows(self) -> bool {
        (self.left, self.right) == (1, MAX_COLUMNS)
    }

    fn is_columns(self) -> bool {
        (self.top, self.bottom) == (1, MAX_ROWS)
    }

    fn within(self, other: Rect) -> bool {
        other.top <= self.top
            && self.bottom <= other.bottom
            && other.left <= self.left
            && self.right <= other.right
    }

    fn meets(self, other: Rect) -> bool {
        self.top <= other.bottom
            && other.top <= self.bottom
            && self.left <= other.right
            && other.left <= self.right
    }

    /// This range after a band at one of its ends, over its whole width (or height), was cut from `source` and pasted
    /// at `target` straight above or below (or beside) it: from the band's new place to what is left of the range,
    /// neither cut nor pasted over. Excel 16.0.20729, engine cases ms-recalcmap-*: with A1 cut to A2 `A1:A3` is `A2:A3`,
    /// with A2 cut to A4 `A1:A2` is `A1:A4`, and with A1 cut to C1 `A1:D1` is `B1:D1`.
    fn pulled(self, source: Rect, target: Rect) -> Option<Rect> {
        let turned = |rect: Rect| Rect { top: rect.left, left: rect.top, bottom: rect.right, right: rect.bottom };
        let down = |range: Rect, source: Rect, target: Rect| {
            let covers = source.left == target.left && source.left <= range.left && source.right >= range.right;
            let (first, last) = (source.top.max(range.top), source.bottom.min(range.bottom));
            if !covers || first > last || (first == range.top) == (last == range.bottom) {
                return None;
            }
            let (first, last) = ((first + target.top) - source.top, (last + target.top) - source.top);
            let free = |row: &u32| !(source.top..=source.bottom).contains(row) && !(target.top..=target.bottom).contains(row);
            // What is left begins or ends beside a band, so only the rows next to one can be its ends.
            let beside = [range.top, source.bottom + 1, target.bottom + 1];
            let top = beside.into_iter().filter(|row| (range.top..=range.bottom).contains(row)).filter(free).min();
            let beside = [range.bottom, source.top.saturating_sub(1), target.top.saturating_sub(1)];
            let bottom = beside.into_iter().filter(|row| (range.top..=range.bottom).contains(row)).filter(free).max();
            Some(Rect { top: top.map_or(first, |top| top.min(first)), bottom: bottom.map_or(last, |bottom| bottom.max(last)), ..range })
        };
        down(self, source, target).or_else(|| down(turned(self), turned(source), turned(target)).map(turned))
    }

    /// This rectangle without the cells of `gone`, when what is left is one rectangle: `gone`
    /// covers a band at one edge, the whole width (or height) of it. `None` otherwise, when the
    /// reference keeps its cells.
    fn without(self, gone: Rect) -> Option<Rect> {
        let cut = Rect {
            top: self.top.max(gone.top),
            left: self.left.max(gone.left),
            bottom: self.bottom.min(gone.bottom),
            right: self.right.min(gone.right),
        };
        if (cut.left, cut.right) == (self.left, self.right) {
            if cut.top == self.top && cut.bottom < self.bottom {
                return Some(Rect {
                    top: cut.bottom + 1,
                    ..self
                });
            }
            if cut.bottom == self.bottom && cut.top > self.top {
                return Some(Rect {
                    bottom: cut.top - 1,
                    ..self
                });
            }
        }
        if (cut.top, cut.bottom) == (self.top, self.bottom) {
            if cut.left == self.left && cut.right < self.right {
                return Some(Rect {
                    left: cut.right + 1,
                    ..self
                });
            }
            if cut.right == self.right && cut.left > self.left {
                return Some(Rect {
                    right: cut.left - 1,
                    ..self
                });
            }
        }
        None
    }
}

/// The area `area` covers when its top-left cell is moved to `to`; `None` when it would leave
/// the grid.
fn target_area(area: GridArea, to: CellKey) -> Option<GridArea> {
    let last = CellKey::new(
        to.sheet(),
        to.row().checked_add(area.row_count() - 1)?,
        to.column().checked_add(area.column_count() - 1)?,
    )
    .ok()?;
    GridArea::new(to, last).ok()
}

/// A move of cells, as [`move_site`] applies it to one formula.
struct Move {
    source: Rect,
    source_sheet: SheetId,
    target: Rect,
    target_sheet: SheetId,
    /// `Sheet!` for the source's and the target's sheets, quoted as a qualifier needs.
    source_qualifier: String,
    target_qualifier: String,
    /// The formula is in a moved cell and moves to another sheet with it.
    moving: bool,
    /// The cells come from another workbook.
    from_outside: bool,
}

/// What a move (cut and paste, dc-gf0) does to one reference, as Excel 16.0.20430 did it
/// (2026-10-27, through COM `Range.Cut(Destination)`; calc-host's
/// tests/fixtures/dc_gf0/cut-excel.json):
///
/// - A reference all of whose cells moved follows them: `=A1` becomes `=E5`; on another sheet it
///   is written with the target sheet's qualifier (`='Target Sheet'!C2`, and `=Other!E1` in a
///   formula on Other itself), except an unqualified one in a formula that moves with it.
/// - A reference all of whose cells the paste writes over (and that did not move) is `#REF!`,
///   with its qualifier (`=Data!#REF!`, `=SUM(Data!#REF!)`).
/// - A range the paste writes over in part loses the band it writes over when that leaves one
///   rectangle (`=SUM(Data!E4:E6)` with E5:F7 pasted over is `=SUM(Data!E4:E4)`); otherwise it
///   keeps its text.
/// - A move to another sheet also takes the moved cells out of a range that held them in part,
///   the same way (`=SUM(A1:A5)` after A1:A3 moved away is `=SUM(A4:A5)`, `SUM(Data!A1:C3)` after
///   A1:B3 is `SUM(Data!C1:C3)`; a band in the middle leaves it as written). A move on one sheet
///   leaves such a range as written.
/// - A formula that moves to another sheet keeps reading the cells it read: each unqualified
///   reference that does not follow the move takes the source sheet's qualifier (`=Data!D1`).
/// - Whole columns follow, are lost or lose a band when whole columns move, and whole rows when whole rows do
///   (`=SUM(A:A)` after column A moved to E is `=SUM(E:E)`); a move of less leaves them as written.
fn move_site(
    site: &ReferenceSite,
    units: &[u16],
    anchor: FormulaAnchor,
    mv: &Move,
    catalog: &dyn ReferenceCatalog,
) -> Option<String> {
    if let Some(ends) = qualified_pair(site, units, catalog) {
        return write_pair(&ends, |sheet, (row, column)| {
            let at = Rect { top: row, left: column, bottom: row, right: column };
            Some(if sheet == mv.source_sheet && at.within(mv.source) {
                let row = mv.target.top + (row - mv.source.top);
                let column = mv.target.left + (column - mv.source.left);
                let qualifier = (mv.source_sheet != mv.target_sheet).then(|| mv.target_qualifier.clone());
                (qualifier, CellKey::new(mv.target_sheet, row, column).ok())
            } else if sheet == mv.target_sheet && at.within(mv.target) {
                (None, None)
            } else {
                (None, CellKey::new(sheet, row, column).ok())
            })
        });
    }
    let operand = site.binding.as_ref().ok()?;
    // A structured reference goes on naming its table, wherever the table or the formula goes.
    if site.structured || site.this_row {
        return None;
    }
    let text = String::from_utf16(&units[site.span.start..site.span.end()]).ok()?;
    let (qualifier, body) = split_qualifier(&text);
    let ends: Vec<&str> = split_range(body);
    let operator = range_operator(body);
    let qualified = !qualifier.is_empty() || ends.iter().any(|end| !split_end(end).1.is_empty());
    // A formula moving to another sheet: an unqualified reference that does not follow names
    // its old sheet.
    let kept_qualifier = if mv.moving && !qualified {
        mv.source_qualifier.as_str()
    } else {
        qualifier
    };
    let unchanged = || (mv.moving && !qualified).then(|| format!("{}{text}", mv.source_qualifier));
    let sheet = match operand.sheet {
        SheetTarget::Anchor => anchor.sheet(),
        SheetTarget::Sheet(sheet) => sheet,
        SheetTarget::Deleted | SheetTarget::Span { .. } => return unchanged(),
    };
    let rect = match operand.shape {
        ReferenceShape::Cell(_) | ReferenceShape::Area { .. } => {
            Rect::of(operand.instantiate(anchor).ok()?)
        }
        ReferenceShape::Rows { .. } if mv.source.is_rows() => Rect::of(operand.instantiate(anchor).ok()?),
        ReferenceShape::Columns { .. } if mv.source.is_columns() => Rect::of(operand.instantiate(anchor).ok()?),
        ReferenceShape::Deleted | ReferenceShape::Rows { .. } | ReferenceShape::Columns { .. } => {
            return unchanged();
        }
    };
    let end_text = |end: &str, row: u32, column: u32| {
        let absolute = if end.starts_with('$') { "$" } else { "" };
        match operand.shape {
            ReferenceShape::Rows { .. } => format!("{absolute}{row}"),
            ReferenceShape::Columns { .. } => format!("{absolute}{}", column_letters(column)),
            _ => cell_text(end, row, column),
        }
    };
    let cell = matches!(operand.shape, ReferenceShape::Cell(_));
    let write = |qualifier: &str, area: Rect, keep_end_qualifiers: bool| -> Option<String> {
        if cell {
            let [end] = ends[..] else { return None };
            let (end_text, _) = split_end(end);
            return Some(format!(
                "{qualifier}{}",
                cell_text(end_text, area.top, area.left)
            ));
        }
        let [first, last] = ends[..] else { return None };
        let (first_text, first_qualifier) = split_end(first);
        let (last_text, last_qualifier) = split_end(last);
        let (first_qualifier, last_qualifier) = if keep_end_qualifiers {
            (first_qualifier, last_qualifier)
        } else {
            ("", "")
        };
        Some(format!(
            "{qualifier}{first_qualifier}{}{operator}{last_qualifier}{}",
            end_text(first_text, area.top, area.left),
            end_text(last_text, area.bottom, area.right)
        ))
    };
    let cross = mv.source_sheet != mv.target_sheet;
    if sheet == mv.source_sheet && rect.within(mv.source) {
        let rows = i64::from(mv.target.top) - i64::from(mv.source.top);
        let columns = i64::from(mv.target.left) - i64::from(mv.source.left);
        let shift = |position: u32, by: i64| u32::try_from(i64::from(position) + by).ok();
        let moved = Rect {
            top: shift(rect.top, rows)?,
            left: shift(rect.left, columns)?,
            bottom: shift(rect.bottom, rows)?,
            right: shift(rect.right, columns)?,
        };
        if !cross {
            return write(qualifier, moved, true);
        }
        // An unqualified reference in a formula that moves with the cells stays unqualified.
        let to = if mv.moving && !qualified {
            ""
        } else {
            mv.target_qualifier.as_str()
        };
        return write(to, moved, false);
    }
    let band = matches!(operand.shape, ReferenceShape::Area { .. });
    if !cross && sheet == mv.source_sheet && band && let Some(pulled) = rect.pulled(mv.source, mv.target) {
        return write(kept_qualifier, pulled, true);
    }
    if sheet == mv.target_sheet && rect.within(mv.target) {
        return Some(format!("{kept_qualifier}#REF!"));
    }
    // A range stays as it is under cells from another workbook (Excel 16.0.20729, 26 December 2026), under cells of
    // its own, and where the paste begins with it (engine cases ms-shiftends-onto and -widen: `=SUM(Data!A2:A4)`
    // stays when A3 is cut to A4 and when B2 is cut to A2; also under cells of another sheet, ms-recalcmap-across).
    let stays = |target: Rect| {
        band && !cross && (sheet == mv.source_sheet && rect.meets(mv.source) || target.within(rect))
            || rect.without(target).is_some_and(|left| {
                left.top > rect.top && target.top == rect.top || left.left > rect.left && target.left == rect.left
            })
    };
    let gone = if sheet == mv.target_sheet && rect.meets(mv.target) && !stays(mv.target) && !mv.from_outside {
        Some(mv.target)
    } else if cross && sheet == mv.source_sheet && rect.meets(mv.source) {
        Some(mv.source)
    } else {
        None
    };
    match gone.and_then(|gone| rect.without(gone)) {
        Some(left) if !cell => write(kept_qualifier, left, true),
        _ => unchanged(),
    }
}

/// The formula `text` (without `=`) written in `from` notation, rewritten in `to` notation for a
/// formula in the cell `at`: each reference the binder reads (a cell, a rectangle, whole rows or
/// columns, with any qualifier as written) spelled in the other notation, every other character
/// kept. A1 `$B$3` is R1C1 `R3C2`, `B3` in C5 is `R[-2]C[-1]`, `2:4` is `R2:R4`, `B:B` is `C2`; a
/// relative R1C1 offset that leaves the grid at `at` is `#REF!` in A1. `None` when the text does
/// not parse. Excel shows a formula in either notation (`Range.Formula`, `Range.FormulaR1C1`);
/// the document holds A1 text.
pub fn convert_notation(
    text: &str,
    at: CellKey,
    from: ReferenceNotation,
    to: ReferenceNotation,
    catalog: &dyn ReferenceCatalog,
) -> Option<String> {
    convert_notation_with_type(text, at, from, to, None, catalog)
}

/// The absolute or relative treatment of each axis in `Application.ConvertFormula`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReferenceType {
    /// Both axes are absolute.
    Absolute,
    /// The row is absolute and the column is relative.
    AbsoluteRow,
    /// The row is relative and the column is absolute.
    AbsoluteColumn,
    /// Both axes are relative.
    Relative,
}

/// Convert notation and optionally change the absolute or relative treatment of references at `at`.
pub fn convert_notation_with_type(
    text: &str,
    at: CellKey,
    from: ReferenceNotation,
    to: ReferenceNotation,
    reference_type: Option<ReferenceType>,
    catalog: &dyn ReferenceCatalog,
) -> Option<String> {
    convert_notation_impl(text, (at, at), from, to, reference_type, catalog, Placing::Formula)
}

/// The A1 formula `text` (without `=`) of the cell `from` as a copy of it in the cell `to` has it: every relative row
/// or column keeps its offset from the formula's cell, and one that leaves the grid is `#REF!`. The text is never
/// written in R1C1 on the way, where the parameters of `LAMBDA(r,c,r*c)` would read as a row and a column.
pub fn relocated(text: &str, from: CellKey, to: CellKey, catalog: &dyn ReferenceCatalog) -> Option<String> {
    let a1 = ReferenceNotation::A1;
    convert_notation_impl(text, (from, to), a1, a1, None, catalog, Placing::Formula)
}

/// [`relocated`] for a formula that a sort moves: a reference that names a sheet, its own too, stays as it is
/// (Excel 16.0.20729: `=Other!A1` sorted from row 1 to row 3 is still `=Other!A1`), and a range that goes past the
/// edge of the sheet with one end keeps its part on the sheet ([`shortened`]).
pub fn relocated_sorted(text: &str, from: CellKey, to: CellKey, catalog: &dyn ReferenceCatalog) -> Option<String> {
    let a1 = ReferenceNotation::A1;
    convert_notation_impl(text, (from, to), a1, a1, None, catalog, Placing::Sorted)
}

/// [`relocated`] for a copy of the cells `source` that is pasted transposed: a relative reference keeps its distance
/// from the formula with rows and columns exchanged, `=F1*2` in F2 pasted at C3 is `=B3*2`. One with a `$` stays as it
/// is unless it reads some of the copied cells, which it then follows: `=SUM($G$9:$I$10)` in J10 of H9:J12 is
/// `=SUM($M$19:$N$21)` at M20. `G:G` becomes the row its cells land in, `$D17:$XFD17` (Excel 16.0.20729, 174 answers of
/// 26 December 2026).
pub fn relocated_transposed(
    text: &str, source: GridArea, from: CellKey, to: CellKey, catalog: &dyn ReferenceCatalog,
) -> Option<String> {
    let a1 = ReferenceNotation::A1;
    convert_notation_impl(text, (from, to), a1, a1, None, catalog, Placing::Transposed(source))
}

/// `shape` of the formula in `from` as its transposed copy in `to` has it; `reads_copied` tells whether it reads some
/// of the copied cells.
fn transposed(shape: ReferenceShape, from: CellKey, to: CellKey, reads_copied: bool) -> ReferenceShape {
    let relative = |axis| matches!(axis, AxisRef::Relative(_));
    let row = |axis: AxisRef| i64::from(to.column()) + axis.at(from.row()) - i64::from(from.row());
    let column = |axis: AxisRef| i64::from(to.row()) + axis.at(from.column()) - i64::from(from.column());
    // The same place, with a `$` where the exchanged row or column had one.
    let place = |at: i64, was: AxisRef, anchor: u32, limit: u32| {
        let at = u32::try_from(at).ok().filter(|at| (1..=limit).contains(at))?;
        Some(if relative(was) { AxisRef::Relative(at as i32 - anchor as i32) } else { AxisRef::Absolute(at) })
    };
    let as_column = |axis| place(row(axis), axis, to.column(), MAX_COLUMNS);
    let as_row = |axis| place(column(axis), axis, to.row(), MAX_ROWS);
    let cell = |cell: super::CellRef| Some(super::CellRef { row: as_row(cell.column)?, column: as_column(cell.row)? });
    let moves = |axes: &[AxisRef]| axes.iter().all(|&axis| relative(axis));
    let turned = match shape {
        ReferenceShape::Cell(at) if reads_copied || moves(&[at.row, at.column]) => cell(at).map(ReferenceShape::Cell),
        ReferenceShape::Area { first, last }
            if reads_copied || moves(&[first.row, first.column, last.row, last.column]) =>
        {
            cell(first).zip(cell(last)).map(|(first, last)| ReferenceShape::Area { first, last })
        }
        // The first row and column of a whole one move along, its last are the sheet's edge again.
        ReferenceShape::Columns { first, last } if moves(&[first, last]) => (|| {
            let left = place(row(AxisRef::Absolute(1)), AxisRef::Absolute(1), to.column(), MAX_COLUMNS)?;
            Some(ReferenceShape::Area {
                first: super::CellRef { row: as_row(first)?, column: left },
                last: super::CellRef { row: as_row(last)?, column: AxisRef::Absolute(MAX_COLUMNS) },
            })
        })(),
        ReferenceShape::Rows { first, last } if moves(&[first, last]) => (|| {
            let top = place(column(AxisRef::Absolute(1)), AxisRef::Absolute(1), to.row(), MAX_ROWS)?;
            Some(ReferenceShape::Area {
                first: super::CellRef { row: top, column: as_column(first)? },
                last: super::CellRef { row: AxisRef::Absolute(MAX_ROWS), column: as_column(last)? },
            })
        })(),
        // It names the same cells from where it is now.
        kept => {
            let stay = |axis: AxisRef, from: u32, to: u32| match axis {
                AxisRef::Relative(offset) => AxisRef::Relative(offset + from as i32 - to as i32),
                fixed => fixed,
            };
            let row = |axis| stay(axis, from.row(), to.row());
            let column = |axis| stay(axis, from.column(), to.column());
            let cell = |cell: super::CellRef| super::CellRef { row: row(cell.row), column: column(cell.column) };
            Some(match kept {
                ReferenceShape::Cell(at) => ReferenceShape::Cell(cell(at)),
                ReferenceShape::Area { first, last } => ReferenceShape::Area { first: cell(first), last: cell(last) },
                ReferenceShape::Rows { first, last } => ReferenceShape::Rows { first: row(first), last: row(last) },
                ReferenceShape::Columns { first, last } => ReferenceShape::Columns { first: column(first), last: column(last) },
                ReferenceShape::Deleted => ReferenceShape::Deleted,
            })
        }
    };
    turned.unwrap_or(ReferenceShape::Deleted)
}

/// The range `shape` of a formula that a sort moves to `to`, without its rows and columns past the edge of the sheet:
/// `=SUM(F1:F3)` moved up a row is `=SUM(F1:F2)`, and `=SUM(F1:F2)` is `=SUM(F1:F1)` (Excel 16.0.20729, engine cases
/// creator-sortrefs-*). A range with both ends past it stays, and is `#REF!` as in a copy.
fn shortened(shape: ReferenceShape, to: CellKey) -> ReferenceShape {
    let within = |one: AxisRef, other: AxisRef, anchor: u32, limit: u32| {
        let (at, across) = (one.at(anchor), other.at(anchor));
        let inside = |at: i64| (1..=i64::from(limit)).contains(&at);
        if inside(at) || !inside(across) {
            return one;
        }
        AxisRef::Relative((at.clamp(1, i64::from(limit)) - i64::from(anchor)) as i32)
    };
    let rows = |one, other| within(one, other, to.row(), MAX_ROWS);
    let columns = |one, other| within(one, other, to.column(), MAX_COLUMNS);
    match shape {
        ReferenceShape::Area { first, last } => ReferenceShape::Area {
            first: super::CellRef { row: rows(first.row, last.row), column: columns(first.column, last.column) },
            last: super::CellRef { row: rows(last.row, first.row), column: columns(last.column, first.column) },
        },
        ReferenceShape::Rows { first, last } => ReferenceShape::Rows { first: rows(first, last), last: rows(last, first) },
        ReferenceShape::Columns { first, last } => {
            ReferenceShape::Columns { first: columns(first, last), last: columns(last, first) }
        }
        other => other,
    }
}

/// Spell an invariant R1C1 name definition as the document stores it in A1 notation.
/// Relative coordinates wrap from A1, as they do when a defined name is evaluated.
pub fn convert_defined_name_r1c1(
    text: &str,
    sheet: SheetId,
    catalog: &dyn ReferenceCatalog,
) -> Option<String> {
    let origin = CellKey::new(sheet, 1, 1).expect("A1 is within the sheet");
    convert_notation_impl(
        text, (origin, origin), ReferenceNotation::R1C1, ReferenceNotation::A1, None, catalog, Placing::Name,
    )
}

/// The formula `text` (without `=`) typed in the cell `at` read in R1C1 notation, as Excel's entry
/// reads a formula that does not read in A1 ([`crate::eval::check_entry_in`]), written in A1
/// notation in the form a file stores it, as the document holds every formula: each reference in
/// A1, a relative one wrapping round the grid's edge (`=ROW(R[-1]C)` in row 1 is 1048576 and
/// shows `=ROW(AC1048576)`); each LET name and LAMBDA parameter, and each use of one, with the
/// file prefix `_xlpm.`, so that a reference spelt like a name in scope stays a reference
/// (`=LET(A1,2,A1+R[-6]C[-4])` in E7 is 5 and shows `=LET(A1,2,A1+A1)`); and each name that would
/// read as a reference in A1 as Excel shows it, an A1 cell in quotes (`=LET(m1,1,m1+B3)` shows
/// `=LET(m1,1,m1+'B3')` and is #NAME?, `D!A1` shows `D!'A1'`) and the second of two column letters
/// in parentheses (`SUM(A:B)` shows `SUM(A:(B))`) (sweep280 money r18 RB, RD and RG, Excel
/// 16.0.20625). `None` when the formula does not read in R1C1 either.
pub fn read_entry_in_r1c1(text: &str, at: CellKey, catalog: &dyn ReferenceCatalog) -> Option<String> {
    convert_notation_impl(text, (at, at), ReferenceNotation::R1C1, ReferenceNotation::A1, None, catalog, Placing::Entry)
}

/// How a conversion to A1 places a relative reference, and what it does with one that does not bind.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Placing {
    /// A formula's: an offset that leaves the grid is `#REF!`, and a reference that does not
    /// bind is left as written.
    Formula,
    /// The same, except that a reference that names a sheet stays ([`relocated_sorted`]).
    Sorted,
    /// The same with rows and columns exchanged ([`relocated_transposed`]), for a copy of these cells.
    Transposed(GridArea),
    /// A defined name's: offsets wrap round the grid's edge, and a reference that does not bind
    /// refuses the conversion.
    Name,
    /// A typed formula read in R1C1 ([`read_entry_in_r1c1`]): offsets wrap, and the names are
    /// written as A1 text keeps them apart from references.
    Entry,
}

/// `text` read in `from` notation in the cell `at` and written in `to` notation for the cell `placed`.
fn convert_notation_impl(
    text: &str,
    (at, placed): (CellKey, CellKey),
    from: ReferenceNotation,
    to: ReferenceNotation,
    reference_type: Option<ReferenceType>,
    catalog: &dyn ReferenceCatalog,
    placing: Placing,
) -> Option<String> {
    let source = format!("={text}");
    let tree = crate::parse_formula(&source);
    if !tree.diagnostics().is_empty() {
        return None;
    }
    if placing == Placing::Entry && crate::eval::check_entry_in(&tree, from).is_err() {
        return None;
    }
    if from == to && reference_type.is_none() && at == placed && !matches!(placing, Placing::Transposed(_)) {
        return Some(text.to_owned());
    }
    let units: Vec<u16> = source.encode_utf16().collect();
    let anchor = FormulaAnchor::new(at);
    let mut replacements: Vec<(TextSpan, String)> = Vec::new();
    if placing == Placing::Entry {
        replacements = entry_names(&tree);
        for (span, text) in ranges_like_spans(&tree, at, catalog) {
            replacements.retain(|(inner, _)| inner.start < span.start || inner.end() > span.end());
            replacements.push((span, text));
        }
    }
    for site in bind_references(&tree, from, anchor, catalog) {
        let written = String::from_utf16(&units[site.span.start..site.span.end()]).ok()?;
        let bound = match &site.binding {
            Ok(operand) => operand.shape,
            Err(super::BindError::ExternalWorkbook) => match spelled_reference(split_qualifier(&written).1, at, from) {
                Some(shape) => shape,
                None if placing == Placing::Name => return None,
                None => continue,
            },
            Err(_) if placing == Placing::Name => return None,
            Err(_) => continue,
        };
        if matches!(bound, ReferenceShape::Deleted) {
            continue;
        }
        let (qualifier, selector) = if site.structured { split_table_qualifier(&written) } else { split_qualifier(&written) };
        if placing == Placing::Sorted && !site.structured && !qualifier.is_empty() {
            continue;
        }
        // A table selector keeps its authored membership and current-row semantics
        // through a copy. Converting its bound area would freeze it to old cells.
        if super::structured::is_selector(selector)
            && !(from == ReferenceNotation::R1C1
                && selector
                    .split(':')
                    .all(|end| notation::r1c1(end.trim()).is_some()))
        {
            continue;
        }
        // Binding orders each axis independently to share evaluation plans. A
        // notation change should keep the endpoints and their axes as written.
        let shape = match bound {
            ReferenceShape::Area { .. } | ReferenceShape::Rows { .. } | ReferenceShape::Columns { .. } => {
                spelled_range(selector, at, from).unwrap_or(bound)
            }
            shape => shape,
        };
        let shape = match placing {
            Placing::Transposed(source) => {
                let copied = site.binding.as_ref().ok().and_then(|operand| operand.instantiate(anchor).ok());
                let copied = copied.is_some_and(|area| area.intersection(source).is_some());
                transposed(shape, at, placed, copied)
            }
            Placing::Sorted => shortened(shape, placed),
            _ => shape,
        };
        let shape = reference_type.map_or(shape, |reference_type| {
            change_reference_type(shape, at, reference_type).unwrap_or(ReferenceShape::Deleted)
        });
        let body = match to {
            ReferenceNotation::R1C1 => r1c1_text(shape),
            ReferenceNotation::A1 => a1_text(shape, placed, matches!(placing, Placing::Name | Placing::Entry)),
        };
        let body = match body.split_once(':').and_then(|(first, last)| ordered_ends(first, last)) {
            Some((first, last)) if to == ReferenceNotation::A1 && placing != Placing::Name => {
                format!("{first}:{last}")
            }
            _ => body,
        };
        let body = match range_operator(selector) {
            ":" => body,
            // A range of one cell, or R1C1's one whole row or column, is written without its colon.
            trimmed if !body.contains(':') && !body.starts_with('#') => {
                format!("{body}{trimmed}{body}")
            }
            trimmed => body.replacen(':', trimmed, 1),
        };
        // At entry and in a copy the second end keeps a sheet of its own (`Data!R1C1:Data!R2C3` is
        // `Data!$A$1:Data!$C$2`; Excel 16.0.20625, dc-qm205; `=SUM(Data!B1:Data!B2)` copied one row down is
        // `=SUM(Data!B2:Data!B3)`; 16.0.20729, engine cases ms-reftext-copy and -fill).
        let keeps_second = placing == Placing::Entry || from == to && placing != Placing::Name && reference_type.is_none();
        let second = split_range(selector).get(1).map_or("", |end| split_qualifier(end.trim()).0);
        let body = match body.split_once(':') {
            Some((first, last)) if keeps_second && !second.is_empty() => format!("{first}:{second}{last}"),
            _ => body,
        };
        replacements.push((site.span, format!("{qualifier}{body}")));
    }
    replacements.sort_by_key(|(span, _)| span.start);
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    let mut at_unit = 0;
    for (span, text) in replacements {
        out.extend_from_slice(&units[at_unit..span.start]);
        out.extend(text.encode_utf16());
        at_unit = span.end();
    }
    out.extend_from_slice(&units[at_unit..]);
    String::from_utf16(&out)
        .ok()?
        .strip_prefix('=')
        .map(str::to_owned)
}

/// The ranges of `tree`, read in R1C1, that are spelt like a span of sheets: `C:Data!C` is column `C` to
/// `Data!C` where no sheet is named C (Excel 16.0.20625: entered in E7 it is `E:E:Data!E:E`, dc-qm205). Each
/// with its A1 text.
fn ranges_like_spans(
    tree: &crate::syntax::SyntaxTree,
    at: CellKey,
    catalog: &dyn ReferenceCatalog,
) -> Vec<(TextSpan, String)> {
    let mut found = Vec::new();
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop() {
        pending.extend(node.child_nodes());
        if node.kind() != SyntaxKind::SheetSpan3DReferenceExpr {
            continue;
        }
        let written = node.text();
        let Some((first, second)) = written.trim().split_once(':') else {
            continue;
        };
        if notation::r1c1(first).is_none() || catalog.sheet_named(first).is_some() {
            continue;
        }
        let (Some(first), Some(second)) = (read_entry_in_r1c1(first, at, catalog), read_entry_in_r1c1(second, at, catalog))
        else {
            continue;
        };
        found.push((node.span(), format!("{first}:{second}")));
    }
    found
}

/// The edits that write the names of a formula read in R1C1 as A1 text keeps them
/// ([`read_entry_in_r1c1`]).
fn entry_names(tree: &crate::syntax::SyntaxTree) -> Vec<(TextSpan, String)> {
    let names = crate::eval::names(tree);
    let prefixed = |text: &str| {
        crate::eval::without_prefix(text, calc_catalogue::PARAMETER_PREFIX).is_some()
            || crate::eval::without_prefix(text, calc_catalogue::OPTIONAL_PARAMETER_PREFIX).is_some()
    };
    let parameter = |span: TextSpan, text: &str| (span, format!("{}{text}", calc_catalogue::PARAMETER_PREFIX));
    let mut edits = Vec::new();
    for token in names.declared.iter().chain(&names.bound_calls) {
        if !prefixed(token.text()) && !token.text().starts_with('[') {
            edits.push(parameter(token.span(), token.text()));
        }
    }
    for leaf in &names.leaves {
        if leaf.bound && !prefixed(leaf.text) {
            edits.push(parameter(leaf.span, leaf.text));
        } else if crate::eval::Names::a1_only_cell(leaf) {
            edits.push((leaf.span, format!("'{}'", leaf.text)));
        }
    }
    for &span in &names.column_pairs {
        let text = names.leaves.iter().find(|leaf| leaf.span == span).map_or("", |leaf| leaf.text);
        edits.push((span, format!("({text})")));
    }
    edits
}

fn change_reference_type(
    shape: ReferenceShape,
    at: CellKey,
    reference_type: ReferenceType,
) -> Option<ReferenceShape> {
    use ReferenceType::{Absolute, AbsoluteColumn, AbsoluteRow, Relative};

    let (row_absolute, column_absolute) = match reference_type {
        Absolute => (true, true),
        AbsoluteRow => (true, false),
        AbsoluteColumn => (false, true),
        Relative => (false, false),
    };
    let axis = |position: u32, anchor: u32, absolute: bool| {
        if absolute {
            AxisRef::Absolute(position)
        } else {
            AxisRef::Relative(position as i32 - anchor as i32)
        }
    };
    let row = |r| Some(axis(super::row_at(r, at).ok()?, at.row(), row_absolute));
    let column = |c| Some(axis(super::column_at(c, at).ok()?, at.column(), column_absolute));
    let cell = |cell: super::CellRef| {
        Some(super::CellRef {
            row: row(cell.row)?,
            column: column(cell.column)?,
        })
    };
    Some(match shape {
        ReferenceShape::Cell(one) => ReferenceShape::Cell(cell(one)?),
        ReferenceShape::Area { first, last } => ReferenceShape::Area {
            first: cell(first)?,
            last: cell(last)?,
        },
        ReferenceShape::Rows { first, last } => ReferenceShape::Rows {
            first: row(first)?,
            last: row(last)?,
        },
        ReferenceShape::Columns { first, last } => ReferenceShape::Columns {
            first: column(first)?,
            last: column(last)?,
        },
        ReferenceShape::Deleted => ReferenceShape::Deleted,
    })
}

/// A reference to cells of another workbook, without its qualifier.
fn spelled_reference(text: &str, at: CellKey, from: ReferenceNotation) -> Option<ReferenceShape> {
    use notation::Spelled;

    if split_range(text).len() == 2 {
        return spelled_range(text, at, from);
    }
    let one = match from {
        ReferenceNotation::A1 => notation::a1(text.trim(), at.row(), at.column()),
        ReferenceNotation::R1C1 => notation::r1c1(text.trim()),
    };
    Some(match one? {
        Spelled::Cell(cell) => ReferenceShape::Cell(cell),
        Spelled::Row(row) => ReferenceShape::Rows { first: row, last: row },
        Spelled::Column(column) => ReferenceShape::Columns { first: column, last: column },
        Spelled::OutsideGrid(_) => return None,
    })
}

/// A bound range's endpoints in their original order, before binding canonicalizes its axes.
fn spelled_range(text: &str, at: CellKey, from: ReferenceNotation) -> Option<ReferenceShape> {
    use notation::Spelled;

    let [first, last] = split_range(text)[..] else {
        return None;
    };
    let spell = |end: &str| {
        let end = split_end(end.trim()).0;
        match from {
            ReferenceNotation::A1 => notation::a1(end, at.row(), at.column()),
            ReferenceNotation::R1C1 => notation::r1c1(end),
        }
    };
    match (spell(first)?, spell(last)?) {
        (Spelled::Cell(first), Spelled::Cell(last)) => Some(ReferenceShape::Area { first, last }),
        (Spelled::Row(first), Spelled::Row(last)) => Some(ReferenceShape::Rows { first, last }),
        (Spelled::Column(first), Spelled::Column(last)) => Some(ReferenceShape::Columns { first, last }),
        _ => None,
    }
}

/// One axis in R1C1: `R3`, `R`, `R[-2]` (with `letter` R or C).
fn r1c1_axis(letter: char, axis: AxisRef) -> String {
    match axis {
        AxisRef::Absolute(index) => format!("{letter}{index}"),
        AxisRef::Relative(0) => letter.to_string(),
        AxisRef::Relative(offset) => format!("{letter}[{offset}]"),
    }
}

fn r1c1_text(shape: ReferenceShape) -> String {
    let cell = |cell: super::CellRef| {
        format!(
            "{}{}",
            r1c1_axis('R', cell.row),
            r1c1_axis('C', cell.column)
        )
    };
    match shape {
        ReferenceShape::Cell(one) => cell(one),
        ReferenceShape::Area { first, last } => format!("{}:{}", cell(first), cell(last)),
        ReferenceShape::Rows { first, last } if first == last => r1c1_axis('R', first),
        ReferenceShape::Rows { first, last } => {
            format!("{}:{}", r1c1_axis('R', first), r1c1_axis('R', last))
        }
        ReferenceShape::Columns { first, last } if first == last => r1c1_axis('C', first),
        ReferenceShape::Columns { first, last } => {
            format!("{}:{}", r1c1_axis('C', first), r1c1_axis('C', last))
        }
        ReferenceShape::Deleted => "#REF!".to_owned(),
    }
}

/// One A1 row (`3`, `$3`) or column (`B`, `$B`) at `anchor`; `None` off the grid.
fn a1_axis(axis: AxisRef, anchor: u32, max: u32, column: bool, wrap: bool) -> Option<String> {
    let (dollar, index) = match axis {
        AxisRef::Absolute(index) => ("$", i64::from(index)),
        AxisRef::Relative(_) if wrap => ("", i64::from(super::wrap(axis, anchor, max))),
        AxisRef::Relative(offset) => ("", i64::from(anchor) + i64::from(offset)),
    };
    let index = u32::try_from(index)
        .ok()
        .filter(|i| (1..=max).contains(i))?;
    Some(if column {
        format!("{dollar}{}", column_letters(index))
    } else {
        format!("{dollar}{index}")
    })
}

fn a1_text(shape: ReferenceShape, at: CellKey, wrap: bool) -> String {
    let row = |axis| a1_axis(axis, at.row(), MAX_ROWS, false, wrap);
    let column = |axis| a1_axis(axis, at.column(), MAX_COLUMNS, true, wrap);
    let cell = |cell: super::CellRef| Some(format!("{}{}", column(cell.column)?, row(cell.row)?));
    let text = match shape {
        ReferenceShape::Cell(one) => cell(one),
        ReferenceShape::Area { first, last } => {
            cell(first).and_then(|a| Some(format!("{a}:{}", cell(last)?)))
        }
        ReferenceShape::Rows { first, last } => {
            row(first).and_then(|a| Some(format!("{a}:{}", row(last)?)))
        }
        ReferenceShape::Columns { first, last } => {
            column(first).and_then(|a| Some(format!("{a}:{}", column(last)?)))
        }
        ReferenceShape::Deleted => None,
    };
    text.unwrap_or_else(|| "#REF!".to_owned())
}

/// Where the qualifier ends when `rest`, the text after a sheet's name, goes on as a sheet span
/// does: a `:`, an unquoted name and a `!` (`:Ma!` of `Ja:Ma!A1`), as the parser reads one.
fn span_tail(rest: &str) -> Option<usize> {
    let name = rest.trim_start().strip_prefix(':')?;
    let bang = name.find('!')?;
    let last = name[..bang].trim();
    (!last.is_empty() && !last.starts_with('.') && !last.contains([':', '\'']))
        .then(|| rest.len() - name.len() + bang + 1)
}

/// As [`split_qualifier`], for a structured reference: a `!` in a column's name (`Sales[Net!]`) ends no qualifier.
fn split_table_qualifier(text: &str) -> (&str, &str) {
    let quoted = text.starts_with('\'');
    let split = split_qualifier(text);
    let brackets = text.find('[').unwrap_or(text.len());
    if quoted || split.0.len() <= brackets { split } else { ("", text) }
}

/// A site's text split into its leading qualifier (`Sheet2!`, `'Q2 Data'!`, `Ja:Ma!`, `#REF!` or
/// nothing) and the rest.
fn split_qualifier(text: &str) -> (&str, &str) {
    if let Some(rest) = text.strip_prefix('\'') {
        // A quoted qualifier: its closing quote is followed by `!`.
        let mut chars = rest.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            if c == '\'' {
                if matches!(chars.peek(), Some((_, '\''))) {
                    chars.next();
                    continue;
                }
                let end = 1 + at + 1;
                if text[end..].starts_with('!') {
                    return (&text[..end + 1], &text[end + 1..]);
                }
                if let Some(tail) = span_tail(&text[end..]) {
                    return text.split_at(end + tail);
                }
                return ("", text);
            }
        }
        return ("", text);
    }
    match text.find('!') {
        Some(bang) if !text[..bang].contains(':') => (&text[..bang + 1], &text[bang + 1..]),
        Some(_) => {
            let colon = text.find(':').expect("a colon before the bang");
            match span_tail(&text[colon..]) {
                Some(tail) if !text[..colon].ends_with('.') => text.split_at(colon + tail),
                _ => ("", text),
            }
        }
        None => ("", text),
    }
}

/// An endpoint split into its own text and the qualifier it repeats (`sheet2!D7` in
/// `Sheet2!B3:sheet2!D7`), returned as (text, qualifier).
fn split_end(end: &str) -> (&str, &str) {
    let (qualifier, rest) = split_qualifier(end);
    (rest, qualifier)
}

/// Where the `:` outside quotes stands that joins a range's two ends.
fn range_colon(text: &str) -> Option<usize> {
    let mut quoted = false;
    text.char_indices().find_map(|(at, c)| {
        if c == '\'' {
            quoted = !quoted;
        }
        (c == ':' && !quoted).then_some(at)
    })
}

/// A range's two ends, or the one text of a cell, split at its operator ([`range_operator`]).
fn split_range(text: &str) -> Vec<&str> {
    let Some(at) = range_colon(text) else {
        return vec![text];
    };
    let (first, last) = (&text[..at], &text[at + 1..]);
    vec![
        first.strip_suffix('.').unwrap_or(first),
        last.strip_prefix('.').unwrap_or(last),
    ]
}

/// The operator between a range's ends as written: `:`, or the trim operator `.:`, `:.` or `.:.`,
/// which a rewritten reference keeps (dc-pt9uz).
fn range_operator(text: &str) -> &'static str {
    let Some(at) = range_colon(text) else {
        return ":";
    };
    match (text[..at].ends_with('.'), text[at + 1..].starts_with('.')) {
        (false, false) => ":",
        (true, false) => ".:",
        (false, true) => ":.",
        (true, true) => ".:.",
    }
}

/// A cell written as `written` was (its `$`s kept) at `row` and `column`.
fn cell_text(written: &str, row: u32, column: u32) -> String {
    let column_absolute = written.starts_with('$');
    let after_letters = written
        .trim_start_matches('$')
        .trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let row_absolute = after_letters.starts_with('$');
    format!(
        "{}{}{}{}",
        if column_absolute { "$" } else { "" },
        column_letters(column),
        if row_absolute { "$" } else { "" },
        row
    )
}

/// The letters of a 1-based column: 1 is A, 27 is AA.
/// Letters of a one-based Excel column index.
pub fn column_letters(mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        let rest = (column - 1) % 26;
        letters.push(char::from(b'A' + rest as u8));
        column = (column - 1) / 26;
    }
    letters.iter().rev().collect()
}

/// The references to other workbooks in the tree under `root`, each bound to the sheet its link holds.
fn linked_sites(root: &SyntaxNode, anchor: FormulaAnchor, catalog: &dyn ReferenceCatalog) -> Vec<ReferenceSite> {
    let mut sites = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if let Some(operand) = super::bind::external_operand(node, ReferenceNotation::A1, anchor) {
            if let Some(sheet) = catalog.external_sheet(&operand.book, &operand.sheet) {
                sites.push(ReferenceSite {
                    span: node.span(),
                    binding: Ok(super::ReferenceOperand { sheet: SheetTarget::Sheet(sheet), shape: operand.shape }),
                    structured: false,
                    this_row: false,
                });
            }
            continue;
        }
        pending.extend(node.child_nodes());
    }
    sites
}

/// Shows `visit` each qualifier in the tree under `root` and where it stands, without its `!`.
fn written_qualifiers(root: &SyntaxNode, visit: &mut dyn FnMut(TextSpan, WrittenQualifier)) {
    sheet_span_tokens(root, &mut |first, last| {
        let (Some(from), Some(to)) = (WrittenQualifier::of(first), WrittenQualifier::of(last)) else { return };
        visit(TextSpan::covering(first.span(), last.span()), WrittenQualifier { last: Some(to.sheet), ..from });
    });
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node.kind() == SyntaxKind::QualifiedReferenceExpr
            && let Some(SyntaxChild::Token(token)) = node.children().first()
            && let Some(written) = WrittenQualifier::of(token)
        {
            let bang = usize::from(token.text().ends_with('!'));
            visit(TextSpan::new(token.span().start, token.span().len - bang), written);
        }
        pending.extend(node.child_nodes());
    }
}

/// Shows `visit` each qualifier token naming one sheet in the tree under `root`: the qualifier of
/// one sheet (`Sheet2` in `Sheet2!A1`) and each end of a run of sheets (`Sheet1:Sheet3!A1`).
/// Visits the two sheet-name tokens of each `A:B!ref` run of sheets.
fn sheet_span_tokens(root: &SyntaxNode, visit: &mut dyn FnMut(&Token, &Token)) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node.kind() == SyntaxKind::SheetSpan3DReferenceExpr {
            let names: Vec<&Token> = node
                .children()
                .iter()
                .filter_map(|child| match child {
                    SyntaxChild::Token(token)
                        if matches!(
                            token.kind(),
                            TokenKind::Identifier | TokenKind::QuotedIdentifier
                        ) =>
                    {
                        Some(token)
                    }
                    _ => None,
                })
                .collect();
            if let [first, last] = names[..] {
                visit(first, last);
            }
        }
        pending.extend(node.child_nodes());
    }
}

fn qualifier_tokens(root: &SyntaxNode, visit: &mut dyn FnMut(&Token)) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        match node.kind() {
            SyntaxKind::QualifiedReferenceExpr => {
                if let Some(SyntaxChild::Token(token)) = node.children().first()
                    && matches!(
                        token.kind(),
                        TokenKind::Identifier | TokenKind::QuotedIdentifier
                    )
                {
                    visit(token);
                }
            }
            SyntaxKind::SheetSpan3DReferenceExpr => {}
            _ => {}
        }
        pending.extend(node.child_nodes());
    }
}

/// What removing a sheet leaves of a run of sheets.
enum SpanAfter {
    /// The removed sheet is no end of the run.
    Unchanged,
    /// The run's new ends, in the order they are written.
    Ends(String, String),
    /// The run held the removed sheet alone.
    Gone,
}

/// What removing `removed` leaves of the run from `first` to `last` (as written): an end that is
/// removed moves to the next sheet inward.
fn span_without(
    first: &str,
    last: &str,
    removed: SheetId,
    order: &[(SheetId, String)],
    catalog: &dyn ReferenceCatalog,
) -> SpanAfter {
    let position = |name: &str| {
        let id = catalog.sheet_named(name)?;
        order.iter().position(|(sheet, _)| *sheet == id)
    };
    let (Some(i), Some(j)) = (position(first), position(last)) else {
        return SpanAfter::Unchanged;
    };
    if order[i].0 != removed && order[j].0 != removed {
        return SpanAfter::Unchanged;
    }
    let (lo, hi) = (i.min(j), i.max(j));
    let kept: Vec<&String> = order[lo..=hi]
        .iter()
        .filter(|(sheet, _)| *sheet != removed)
        .map(|(_, name)| name)
        .collect();
    match (kept.first(), kept.last()) {
        (Some(low), Some(high)) => {
            let (a, b) = if i <= j { (low, high) } else { (high, low) };
            SpanAfter::Ends((*a).clone(), (*b).clone())
        }
        _ => SpanAfter::Gone,
    }
}

/// The two sheet names of a quoted run of sheets (`'Q1 Data:Q3 Data'`), when `token` is one.
fn quoted_span(token: &Token) -> Option<(String, String)> {
    if token.kind() != TokenKind::QuotedIdentifier {
        return None;
    }
    let name = unquoted(token.text());
    let (first, last) = name.split_once(':')?;
    Some((first.to_owned(), last.to_owned()))
}

/// Format an A1 sheet span without the trailing `!`. Quote the whole span when either sheet
/// name needs quotes. A span that begins and ends on one sheet is that sheet.
pub fn format_sheet_span_qualifier(first: &str, last: &str) -> String {
    if first == last {
        return format_sheet_qualifier(first);
    }
    let plain = format_sheet_qualifier(first) == first && format_sheet_qualifier(last) == last;
    if plain {
        format!("{first}:{last}")
    } else {
        format!(
            "'{}:{}'",
            first.replace('\'', "''"),
            last.replace('\'', "''")
        )
    }
}

/// The replacements a sheet's removal makes: each qualifier naming it becomes `#REF!`, and a run
/// of sheets with it at an end loses that end to the next sheet inward (the whole run becomes
/// `#REF!` when it held that sheet alone).
fn sheet_removal(
    root: &SyntaxNode,
    removed: SheetId,
    order: &[(SheetId, String)],
    catalog: &dyn ReferenceCatalog,
    out: &mut Vec<(TextSpan, String)>,
) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        match node.kind() {
            SyntaxKind::QualifiedReferenceExpr => {
                if let [SyntaxChild::Token(token), SyntaxChild::Token(bang), ..] = node.children()
                    && matches!(
                        token.kind(),
                        TokenKind::Identifier | TokenKind::QuotedIdentifier
                    )
                {
                    if let Some((first, last)) = quoted_span(token) {
                        // A quoted run of sheets (`'Q1 Data:Q3 Data'!A1`).
                        match span_without(&first, &last, removed, order, catalog) {
                            SpanAfter::Unchanged => {}
                            SpanAfter::Ends(a, b) => out.push((token.span(), format_sheet_span_qualifier(&a, &b))),
                            SpanAfter::Gone => out.push((
                                TextSpan::covering(token.span(), bang.span()),
                                "#REF!".to_owned(),
                            )),
                        }
                    } else if catalog.sheet_named(&unquoted(token.text())) == Some(removed) {
                        out.push((
                            TextSpan::covering(token.span(), bang.span()),
                            "#REF!".to_owned(),
                        ));
                    }
                }
            }
            SyntaxKind::SheetSpan3DReferenceExpr => {
                let tokens: Vec<&Token> = node
                    .children()
                    .iter()
                    .filter_map(|child| match child {
                        SyntaxChild::Token(token)
                            if matches!(
                                token.kind(),
                                TokenKind::Identifier
                                    | TokenKind::QuotedIdentifier
                                    | TokenKind::Bang
                            ) =>
                        {
                            Some(token)
                        }
                        _ => None,
                    })
                    .collect();
                if let [first, last, bang] = tokens[..] {
                    let position = |token: &Token| {
                        let id = catalog.sheet_named(&unquoted(token.text()))?;
                        order.iter().position(|(sheet, _)| *sheet == id)
                    };
                    if let (Some(i), Some(j)) = (position(first), position(last)) {
                        let (lo, hi) = (i.min(j), i.max(j));
                        let kept: Vec<&(SheetId, String)> = order[lo..=hi]
                            .iter()
                            .filter(|(sheet, _)| *sheet != removed)
                            .collect();
                        let touched = order[i].0 == removed || order[j].0 == removed;
                        match (kept.first(), kept.last()) {
                            _ if !touched => {}
                            (Some((_, low)), Some((_, high))) => {
                                // The run keeps its direction: the end written first stays first.
                                let (new_first, new_last) =
                                    if i <= j { (low, high) } else { (high, low) };
                                let text = format_sheet_span_qualifier(new_first, new_last);
                                out.push((TextSpan::covering(first.span(), bang.span()), format!("{text}!")));
                            }
                            _ => out.push((
                                TextSpan::covering(first.span(), bang.span()),
                                "#REF!".to_owned(),
                            )),
                        }
                    }
                }
            }
            _ => {}
        }
        pending.extend(node.child_nodes());
    }
}

/// The sheet a 3-D span written `first:last` becomes when `moved` is moved to `to`: `None` when
/// the moved sheet is not an end of the span or stays on its side of the other end; otherwise the
/// span with the moved end replaced by the sheet next to it inside the old span, which is the
/// other end when the span held two sheets (the result is then one sheet).
fn span_after_move(
    first: &str,
    last: &str,
    moved: SheetId,
    order: &[(SheetId, String)],
    to: usize,
    catalog: &dyn ReferenceCatalog,
) -> Option<String> {
    let position = |name: &str| {
        let id = catalog.sheet_named(name)?;
        order.iter().position(|(sheet, _)| *sheet == id)
    };
    let (i, j) = (position(first)?, position(last)?);
    if i == j {
        return None;
    }
    let (p, q) = if order[i].0 == moved {
        (i, j)
    } else if order[j].0 == moved {
        (j, i)
    } else {
        return None;
    };
    let mut after: Vec<SheetId> = order.iter().map(|(sheet, _)| *sheet).collect();
    after.remove(p);
    after.insert(to.min(after.len()), moved);
    let now = |id: SheetId| after.iter().position(|sheet| *sheet == id);
    let (moved_now, other_now) = (now(moved)?, now(order[q].0)?);
    if (p < q) == (moved_now < other_now) {
        return None;
    }
    let neighbour = if p < q { p + 1 } else { p - 1 };
    let replacement = &order[neighbour].1;
    let (new_first, new_last) = if p == i {
        (replacement.as_str(), last)
    } else {
        (first, replacement.as_str())
    };
    Some(if neighbour == q {
        format_sheet_qualifier(&order[q].1)
    } else {
        format_sheet_span_qualifier(new_first, new_last)
    })
}

/// The replacements a sheet's move makes in 3-D spans ([`span_after_move`]).
fn sheet_move(
    root: &SyntaxNode,
    moved: SheetId,
    order: &[(SheetId, String)],
    to: usize,
    catalog: &dyn ReferenceCatalog,
    out: &mut Vec<(TextSpan, String)>,
) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        match node.kind() {
            SyntaxKind::QualifiedReferenceExpr => {
                if let [SyntaxChild::Token(token), SyntaxChild::Token(bang), ..] = node.children()
                    && let Some((first, last)) = quoted_span(token)
                    && let Some(text) = span_after_move(&first, &last, moved, order, to, catalog)
                {
                    out.push((TextSpan::covering(token.span(), bang.span()), format!("{text}!")));
                }
            }
            SyntaxKind::SheetSpan3DReferenceExpr => {
                let tokens: Vec<&Token> = node
                    .children()
                    .iter()
                    .filter_map(|child| match child {
                        SyntaxChild::Token(token)
                            if matches!(
                                token.kind(),
                                TokenKind::Identifier | TokenKind::QuotedIdentifier | TokenKind::Bang
                            ) =>
                        {
                            Some(token)
                        }
                        _ => None,
                    })
                    .collect();
                if let [first, last, bang] = tokens[..]
                    && let Some(text) = span_after_move(
                        &unquoted(first.text()),
                        &unquoted(last.text()),
                        moved,
                        order,
                        to,
                        catalog,
                    )
                {
                    out.push((TextSpan::covering(first.span(), bang.span()), format!("{text}!")));
                }
            }
            _ => {}
        }
        pending.extend(node.child_nodes());
    }
}

/// A qualifier token's sheet name, without its quotes and with each doubled quote one quote.
pub(super) fn unquoted(text: &str) -> String {
    match text
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        Some(inner) => inner.replace("''", "'"),
        None => text.to_owned(),
    }
}

fn plain_qualifier_identifier(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
}
/// Formats a sheet name as an A1 reference qualifier without the trailing `!`.
/// Names that could be parsed as a cell, row, column, or logical are quoted.
/// When quoting is necessary, each embedded apostrophe is doubled.
pub fn format_sheet_qualifier(name: &str) -> String {
    if calc_func::sheet_name_needs_quotes(name) {
        format!("'{}'", name.replace('\'', "''"))
    } else {
        name.to_owned()
    }
}

/// A workbook/sheet qualifier, without its trailing `!`, using the ordinary
/// reference printer's quoting and apostrophe escaping rules. The workbook
/// qualifier disambiguates cell-like and logical sheet names, as Excel Address does.
pub fn format_workbook_sheet_qualifier(book: &str, sheet: &str) -> String {
    let text = format!("[{book}]{sheet}");
    if plain_qualifier_identifier(book) && plain_qualifier_identifier(sheet) {
        text
    } else {
        format!("'{}'", text.replace('\'', "''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_func::value::IdAllocator;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn workbook_qualified_names_match_excel_address_observations() {
        // Excel 16.0.20527.20088, isolated 2026-11-01 reads retained with X4.
        for (sheet, qualifier) in [
            ("X0", "[Book1]X0"),
            ("Q2 Data", "'[Book1]Q2 Data'"),
            ("O'Brien", "'[Book1]O''Brien'"),
            ("A1", "[Book1]A1"),
            ("TRUE", "[Book1]TRUE"),
            ("R1C1", "[Book1]R1C1"),
            ("Sheet1", "[Book1]Sheet1"),
            ("Résumé", "[Book1]Résumé"),
            ("1", "'[Book1]1'"),
            ("3.14", "'[Book1]3.14'"),
            ("_x", "[Book1]_x"),
            ("a-b", "'[Book1]a-b'"),
            ("a$b", "'[Book1]a$b'"),
            ("A.B", "[Book1]A.B"),
            ("!wow", "'[Book1]!wow'"),
            ("École", "[Book1]École"),
            ("中文", "[Book1]中文"),
        ] {
            assert_eq!(format_workbook_sheet_qualifier("Book1", sheet), qualifier);
        }
    }

    /// What Excel 16.0.20729 wrote for 31 formulas in J10 pasted transposed: alone at M20 and D30, on another sheet,
    /// and as a part of H9:J12, at N22 and P21 (26 December 2026; names are left as they are).
    #[test]
    fn transposed_copies_read_what_excels_do() {
        let ids = [SheetId::from_parts(1, 1), SheetId::from_parts(2, 1)];
        let sheets = Sheets(vec![("Data", ids[0]), ("Other", ids[1])]);
        let at = |sheet: usize, row, column| CellKey::new(ids[sheet], row, column).unwrap();
        let (one, block) = (GridArea::cell(at(0, 10, 10)), GridArea::new(at(0, 9, 8), at(0, 12, 10)).unwrap());
        let mut wrong = String::new();
        for line in include_str!("../../tests/fixtures/transposed.tsv").lines() {
            let [case, asked, answer] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
            let (formula, place) = asked.split_once(" to ").unwrap_or((asked, ""));
            let places = match (case, place) {
                ("one", "M20") => vec![(one, at(0, 10, 10), at(0, 20, 13))],
                ("one", "D30") => vec![(one, at(0, 10, 10), at(0, 30, 4))],
                ("other sheet", _) => vec![(one, at(0, 10, 10), at(1, 20, 13))],
                _ => vec![(block, at(0, 10, 10), at(0, 22, 14)), (block, at(0, 12, 9), at(0, 21, 16))],
            };
            let ours: Vec<String> = places.into_iter()
                .map(|(source, from, to)| relocated_transposed(&formula[1..], source, from, to, &sheets))
                .map(|text| format!("={}", text.unwrap_or_default())).collect();
            if ours.join("|") != answer {
                wrong += &format!("{line}\there {}\n", ours.join("|"));
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
    }

    struct Sheets(Vec<(&'static str, SheetId)>);

    impl ReferenceCatalog for Sheets {
        fn defined_name(
            &self,
            _: &str,
            _: crate::reference::NameScope,
        ) -> crate::reference::NameDefinition {
            crate::reference::NameDefinition::NotModelled
        }

        fn table(&self, name: &str) -> crate::reference::TableLookup {
            let _ = name;
            crate::reference::TableLookup::NotModelled
        }

        fn table_containing(
            &self,
            cell: calc_func::value::CellKey,
        ) -> crate::reference::TableLookup {
            let _ = cell;
            crate::reference::TableLookup::NotModelled
        }

        fn sheet_span(
            &self,
            first: calc_func::value::SheetId,
            last: calc_func::value::SheetId,
        ) -> Option<Vec<calc_func::value::SheetId>> {
            let _ = (first, last);
            None
        }

        fn unknown_calls_are_names(&self) -> bool {
            false
        }

        fn workbook_name(&self) -> Option<&str> {
            None
        }

        fn external_sheet(
            &self,
            book: &crate::reference::ExternalBookRef,
            sheet: &str,
        ) -> Option<calc_func::value::SheetId> {
            let _ = (book, sheet);
            None
        }

        fn external_function_target(
            &self,
            book: &crate::reference::ExternalBookRef,
        ) -> Option<String> {
            let _ = book;
            None
        }

        fn sheet_named(&self, name: &str) -> Option<SheetId> {
            self.0
                .iter()
                .find(|(known, _)| known.eq_ignore_ascii_case(name))
                .map(|(_, sheet)| *sheet)
        }
    }

    fn fixture() -> (Sheets, SheetId, SheetId) {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let (one, two) = (ids.issue().unwrap(), ids.issue().unwrap());
        (Sheets(vec![("Sheet1", one), ("Sheet2", two)]), one, two)
    }

    #[test]
    fn references_to_other_workbooks_move_and_change_notation() {
        let (catalog, one, _) = fixture();
        let cell = |row, column| CellKey::new(one, row, column).unwrap();
        let (a1, r1c1) = (ReferenceNotation::A1, ReferenceNotation::R1C1);
        for (text, copied, other) in [
            ("[1]Sheet1!A1+1", "[1]Sheet1!B3+1", "[1]Sheet1!R[-1]C[-1]+1"),
            ("SUM('[1]My Sheet'!$A1:B$20)", "SUM('[1]My Sheet'!$A3:C$20)", "SUM('[1]My Sheet'!R[-1]C1:R20C)"),
            ("VLOOKUP(A1,[2]S!$A:$B,2,0)", "VLOOKUP(B3,[2]S!$A:$B,2,0)", "VLOOKUP(R[-1]C[-1],[2]S!C1:C2,2,0)"),
        ] {
            assert_eq!(relocated(text, cell(2, 2), cell(4, 3), &catalog).as_deref(), Some(copied));
            assert_eq!(convert_notation(text, cell(2, 2), a1, r1c1, &catalog).as_deref(), Some(other));
            assert_eq!(convert_notation(other, cell(2, 2), r1c1, a1, &catalog).as_deref(), Some(text));
        }
    }

    fn rows(sheet: SheetId, change: &str, first: u32, count: u32) -> StructuralEdit {
        match change {
            "insert" => StructuralEdit::Insert {
                sheet,
                axis: EditAxis::Rows,
                first,
                count,
            },
            _ => StructuralEdit::Delete {
                sheet,
                axis: EditAxis::Rows,
                first,
                count,
            },
        }
    }

    /// Sheets F, Ja, Fe, Ma and Nm in that order, with their order known.
    struct Ordered(Vec<(&'static str, SheetId)>);

    impl ReferenceCatalog for Ordered {
        fn defined_name(
            &self,
            _: &str,
            _: crate::reference::NameScope,
        ) -> crate::reference::NameDefinition {
            crate::reference::NameDefinition::NotModelled
        }

        fn table(&self, name: &str) -> crate::reference::TableLookup {
            let _ = name;
            crate::reference::TableLookup::NotModelled
        }

        fn table_containing(
            &self,
            cell: calc_func::value::CellKey,
        ) -> crate::reference::TableLookup {
            let _ = cell;
            crate::reference::TableLookup::NotModelled
        }

        fn unknown_calls_are_names(&self) -> bool {
            false
        }

        fn workbook_name(&self) -> Option<&str> {
            None
        }

        fn external_sheet(
            &self,
            book: &crate::reference::ExternalBookRef,
            sheet: &str,
        ) -> Option<calc_func::value::SheetId> {
            let _ = (book, sheet);
            None
        }

        fn external_function_target(
            &self,
            book: &crate::reference::ExternalBookRef,
        ) -> Option<String> {
            let _ = book;
            None
        }

        fn sheet_named(&self, name: &str) -> Option<SheetId> {
            self.0
                .iter()
                .find(|(known, _)| known.eq_ignore_ascii_case(name))
                .map(|(_, sheet)| *sheet)
        }

        fn sheet_span(&self, first: SheetId, last: SheetId) -> Option<Vec<SheetId>> {
            let at = |sheet| self.0.iter().position(|(_, held)| *held == sheet);
            let (a, b) = (at(first)?, at(last)?);
            Some(
                self.0[a.min(b)..=a.max(b)]
                    .iter()
                    .map(|(_, s)| *s)
                    .collect(),
            )
        }
    }

    fn ordered() -> (Ordered, Vec<SheetId>) {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let names = ["F", "Ja", "Fe", "Ma", "Nm"];
        let sheets: Vec<(&'static str, SheetId)> = names
            .iter()
            .map(|name| (*name, ids.issue().unwrap()))
            .collect();
        let ids = sheets.iter().map(|(_, id)| *id).collect();
        (Ordered(sheets), ids)
    }

    fn axis(sheet: SheetId, axis: EditAxis, insert: bool, first: u32) -> StructuralEdit {
        if insert {
            StructuralEdit::Insert {
                sheet,
                axis,
                first,
                count: 1,
            }
        } else {
            StructuralEdit::Delete {
                sheet,
                axis,
                first,
                count: 1,
            }
        }
    }

    /// Excel 16.0.20430 through COM, 2026-10-25 (module documentation): a 3-D reference keeps its
    /// text under a row or column edit of one of its sheets, and a defined name moves only its
    /// absolute coordinates.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn three_d_references_and_names_under_row_and_column_edits() {
        let (catalog, s) = ordered();
        let (f, ja, fe, ma, nm) = (s[0], s[1], s[2], s[3], s[4]);
        let at = CellKey::new(f, 1, 1).unwrap();
        for edit in [
            axis(fe, EditAxis::Rows, true, 1),
            axis(ja, EditAxis::Rows, true, 1),
            axis(ma, EditAxis::Rows, false, 2),
            axis(fe, EditAxis::Columns, true, 1),
        ] {
            for formula in [
                "SUM(Ja:Ma!A1:A3)",
                "SUM(Ja:Ma!B5)",
                "SUM(Ja:Fe!A2:B2)",
                "SUM(Fe:Ma!$A$4)",
            ] {
                assert_eq!(
                    transform_formula(formula, at, &edit, &catalog),
                    None,
                    "{formula}"
                );
            }
        }
        let column_a = axis(nm, EditAxis::Columns, true, 1);
        let row_1 = axis(nm, EditAxis::Rows, true, 1);
        let row_3_deleted = axis(nm, EditAxis::Rows, false, 3);
        for edit in [&column_a, &row_1, &row_3_deleted] {
            for name in ["Nm!XFD1", "Nm!A1048576"] {
                assert_eq!(transform_name(name, nm, edit, &catalog), None, "{name}");
            }
        }
        assert_eq!(
            transform_name("Nm!$A1", nm, &column_a, &catalog).as_deref(),
            Some("Nm!$B1")
        );
        assert_eq!(transform_name("Nm!$B1", nm, &row_1, &catalog), None);
        assert_eq!(
            transform_name("Nm!$A$1", nm, &column_a, &catalog).as_deref(),
            Some("Nm!$B$1")
        );
        assert_eq!(
            transform_name("Nm!$B$1", nm, &row_1, &catalog).as_deref(),
            Some("Nm!$B$2")
        );
        assert_eq!(
            transform_name("Nm!$B$2", nm, &row_3_deleted, &catalog),
            None
        );
        // Ranges with an absolute and a relative end on the edited axis (mixed_name_site): each
        // name through row 1 inserted, column A inserted and row 2 deleted, in turn.
        let row_2_deleted = axis(nm, EditAxis::Rows, false, 2);
        for steps in [
            ["Nm!$A$1:$A3", "Nm!$A$2:$A3", "Nm!$B$2:$B3", "Nm!#REF!"],
            ["Nm!$A1:$A$3", "Nm!$A1:$A$4", "Nm!$B1:$B$4", "Nm!$B1:$B$3"],
            ["Nm!$A$1:B$1", "Nm!$A$2:B$2", "Nm!$B$2:B$2", "Nm!#REF!"],
            ["Nm!A$1:$B$1", "Nm!A$2:$B$2", "Nm!A$2:$C$2", "Nm!#REF!"],
        ] {
            for (edit, (before, after)) in [&row_1, &column_a, &row_2_deleted]
                .into_iter()
                .zip(steps.iter().zip(steps.iter().skip(1)))
            {
                let got = transform_name(before, nm, edit, &catalog);
                assert_eq!(got.as_deref().unwrap_or(before), *after, "{before}");
            }
        }
    }

    /// Hand-derived from Excel's documented adjustment rules (module documentation).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rows_inserted_and_deleted_move_and_resize_references() {
        let (catalog, one, two) = fixture();
        let at = CellKey::new(one, 10, 5).unwrap();
        let t = |text: &str, edit: &StructuralEdit| {
            transform_formula(text, at, edit, &catalog).unwrap_or_else(|| text.to_owned())
        };
        let insert = rows(one, "insert", 3, 2);
        assert_eq!(t("B3+$B$2+B$4", &insert), "B5+$B$2+B$6");
        assert_eq!(t("SUM(A1:A5)", &insert), "SUM(A1:A7)");
        assert_eq!(t("SUM(A3:A5)", &insert), "SUM(A5:A7)");
        assert_eq!(t("SUM(A1:A2)", &insert), "SUM(A1:A2)");
        assert_eq!(t("SUM(2:4)", &insert), "SUM(2:6)");
        assert_eq!(t("SUM(B:B)", &insert), "SUM(B:B)");
        assert_eq!(t("Sheet2!B3+B3", &insert), "Sheet2!B3+B5");
        assert_eq!(t("Sheet1!B3:Sheet1!B4", &insert), "Sheet1!B5:Sheet1!B6");
        assert_eq!(t("A1048575", &insert), "#REF!");
        assert_eq!(t("SUM(A1:A1048576)", &insert), "SUM(A1:A1048576)");
        let delete = rows(one, "delete", 3, 2);
        assert_eq!(t("B3+B5+B2", &delete), "#REF!+B3+B2");
        assert_eq!(t("SUM(A1:A5)", &delete), "SUM(A1:A3)");
        assert_eq!(t("SUM(A3:A4)", &delete), "SUM(#REF!)");
        assert_eq!(t("SUM(A4:A6)", &delete), "SUM(A3:A4)");
        assert_eq!(t("Sheet1!B3*2", &delete), "Sheet1!#REF!*2");
        assert_eq!(t("SUM(3:4)", &delete), "SUM(#REF!)");
        // The sheet's last row stays the end of a range (Excel 16.0.20729, engine cases ms-shiftends-*).
        assert_eq!(t("SUM(A5:A1048576)", &delete), "SUM(A3:A1048576)");
        assert_eq!(t("ROWS(A1048576:A1048576)", &delete), "ROWS(A1048574:A1048576)");
        assert_eq!(t("ROWS(1048576:1048576)", &delete), "ROWS(1048574:1048576)");
        assert_eq!(t("A1048576", &delete), "A1048574");
        // Two ends with their sheet are two cells.
        assert_eq!(t("SUM(Sheet1!A3:Sheet1!A6)", &delete), "SUM(Sheet1!#REF!:Sheet1!A4)");
        assert_eq!(t("SUM(Sheet1!A6:Sheet1!A2)", &delete), "SUM(Sheet1!A4:Sheet1!A2)");
        assert_eq!(t("Sheet1!A5:Sheet1!A1048576", &delete), "Sheet1!A3:Sheet1!A1048574");
        let on_two = rows(two, "insert", 1, 1);
        assert_eq!(t("B3+Sheet2!B3", &on_two), "B3+Sheet2!B4");
        let columns = StructuralEdit::Insert {
            sheet: one,
            axis: EditAxis::Columns,
            first: 2,
            count: 1,
        };
        assert_eq!(t("SUM(A1:C1)+$B$1+D:D", &columns), "SUM(A1:D1)+$C$1+E:E");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sheet_qualifier_quotes_as_excel_does() {
        // Excel 16.0.20625.20108, case sheet-quotes (dc-h97ny): one sheet renamed through 70 names.
        let quoted = [
            "R", "C", "RC", "r", "c", "rc", "R1", "C1", "R1C1", "RC1", "R1C", "R2D2", "C3PO",
            "TRUE", "FALSE", "true", "A1", "a1", "Z99", "XFD1", "XFD1048576", "A01", "Q4",
            "FY2024", "E5", "1E5", ".x", "1a", "12", "Has Space", "a-b", "a!b", "a,b", "a+b",
            "a&b", "a(b)", "a=b", "a<b", "a#b", "a$b",
        ];
        let plain = [
            "A", "AB", "XFD", "XFE", "RR", "CC", "Mid", "Zz", "e", "pi", "SUM", "IF", "T", "F",
            "N", "XFE1", "XFD1048577", "A0", "AAAA1", "A1B", "A1.5", "A_1", "_x", "x_y", "x.y",
            "Sheet1", "\u{e9}t\u{e9}", "\u{65e5}\u{672c}", "x\u{b2}",
        ];
        for name in quoted {
            assert_eq!(format_sheet_qualifier(name), format!("'{name}'"), "{name}");
        }
        for name in plain {
            assert_eq!(format_sheet_qualifier(name), name, "{name}");
        }
        assert_eq!(format_sheet_span_qualifier("R", "Y"), "'R:Y'");
        assert_eq!(format_sheet_span_qualifier("Has Space", "O'Brien"), "'Has Space:O''Brien'");
        assert_eq!(format_sheet_span_qualifier("Bb", "Zz"), "Bb:Zz");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn three_d_run_ends_renamed_and_removed_as_excel_writes_them() {
        // Excel, cases ref3d-rename-ends and ref3d-delete-ends (dc-h97ny).
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let mut names = Vec::new();
        for name in ["Main", "Aa", "Bb", "Cc", "Dd", "Ee"] {
            names.push((name, ids.issue().unwrap()));
        }
        let catalog = Ordered(names.clone());
        let at = CellKey::new(names[0].1, 1, 1).unwrap();
        let rename = |sheet: usize, new: &str| StructuralEdit::RenameSheet {
            sheet: names[sheet].1,
            name: new.to_owned(),
        };
        let f = "SUM(Bb:Dd!A1)";
        assert_eq!(transform_formula(f, at, &rename(4, "Zz"), &catalog).as_deref(), Some("SUM(Bb:Zz!A1)"));
        assert_eq!(transform_formula(f, at, &rename(2, "Yy"), &catalog).as_deref(), Some("SUM(Yy:Dd!A1)"));
        assert_eq!(transform_formula(f, at, &rename(4, "Has Space"), &catalog).as_deref(), Some("SUM('Bb:Has Space'!A1)"));
        assert_eq!(transform_formula(f, at, &rename(4, "R"), &catalog).as_deref(), Some("SUM('Bb:R'!A1)"));
        let order: Vec<(SheetId, String)> = names.iter().map(|(n, id)| (*id, (*n).to_owned())).collect();
        let remove = |sheet: usize| StructuralEdit::RemoveSheet { sheet: names[sheet].1, order: order.clone() };
        assert_eq!(transform_formula(f, at, &remove(4), &catalog).as_deref(), Some("SUM(Bb:Cc!A1)"));
        assert_eq!(transform_formula(f, at, &remove(2), &catalog).as_deref(), Some("SUM(Cc:Dd!A1)"));
        assert_eq!(transform_formula("SUM(Bb:Cc!A1)", at, &remove(4), &catalog), None);
        assert_eq!(transform_formula("SUM(Bb:Cc!A1)", at, &remove(2), &catalog).as_deref(), Some("SUM(Cc!A1)"));
        assert_eq!(transform_formula("SUM('Bb:Cc'!A1)", at, &remove(2), &catalog).as_deref(), Some("SUM(Cc!A1)"));
        // dc-6u6r3: an end sheet moved across the other end loses that end (Excel 16.0.20625.20108).
        let shift = |sheet: usize, to: usize| StructuralEdit::MoveSheet { sheet: names[sheet].1, order: order.clone(), to };
        assert_eq!(transform_formula(f, at, &shift(4, 2), &catalog).as_deref(), Some("SUM(Bb:Cc!A1)"));
        assert_eq!(transform_formula(f, at, &shift(2, 4), &catalog).as_deref(), Some("SUM(Cc:Dd!A1)"));
        assert_eq!(transform_formula("SUM(Bb:Cc!A1)", at, &shift(3, 2), &catalog).as_deref(), Some("SUM(Bb!A1)"));
        assert_eq!(transform_formula("SUM(Bb:Cc!A1)", at, &shift(2, 3), &catalog).as_deref(), Some("SUM(Cc!A1)"));
        // On its own side of the other end, or not an end: no rewrite.
        assert_eq!(transform_formula(f, at, &shift(4, 5), &catalog), None);
        assert_eq!(transform_formula(f, at, &shift(4, 3), &catalog), None);
        assert_eq!(transform_formula(f, at, &shift(3, 5), &catalog), None);
        assert_eq!(transform_formula(f, at, &shift(5, 1), &catalog), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sheets_renamed_and_removed() {
        let (catalog, one, two) = fixture();
        let at = CellKey::new(one, 1, 1).unwrap();
        let rename = StructuralEdit::RenameSheet {
            sheet: two,
            name: "Q2 Data".to_owned(),
        };
        assert_eq!(
            transform_formula("Sheet2!A1+'Sheet2'!B2+A1", at, &rename, &catalog).as_deref(),
            Some("'Q2 Data'!A1+'Q2 Data'!B2+A1")
        );
        // Excel 16.0.20625, 2026-12-22 (dc-99tlz): what the cells of a copied sheet hold.
        let copy = StructuralEdit::CopySheet { sheet: two, name: "Sheet2 (2)".to_owned() };
        for (formula, copied) in [
            ("Sheet2!A1+'Sheet2'!B2+A1", Some("'Sheet2 (2)'!A1+'Sheet2 (2)'!B2+A1")),
            ("SUM(Sheet2:Sheet1!A1)", Some("SUM(#REF!A1)")),
            ("SUM('Sheet1:Sheet2'!A1)", Some("SUM(#REF!A1)")),
            ("Sheet2!Rate", Some("'Sheet2 (2)'!Rate")),
            ("INDIRECT(\"Sheet2!A1\")+Sheet1!A1", None),
        ] {
            assert_eq!(transform_formula(formula, at, &copy, &catalog).as_deref(), copied, "{formula}");
        }
        assert_eq!(
            transform_name("Sheet2!$A$1,Sheet2!$C$1", two, &copy, &catalog).as_deref(),
            Some("'Sheet2 (2)'!$A$1,'Sheet2 (2)'!$C$1")
        );
        let remove = StructuralEdit::RemoveSheet {
            sheet: two,
            order: vec![(one, "Sheet1".to_owned()), (two, "Sheet2".to_owned())],
        };
        assert_eq!(
            transform_formula("Sheet2!A1+SUM(Sheet2!A1:B2)+A1", at, &remove, &catalog).as_deref(),
            Some("#REF!A1+SUM(#REF!A1:B2)+A1")
        );
        assert_eq!(format_sheet_qualifier("Data"), "Data");
        assert_eq!(format_sheet_qualifier("A1"), "'A1'");
        assert_eq!(format_sheet_qualifier("It's"), "'It''s'");
        assert_eq!(column_letters(28), "AB");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    /// Internal consistency of the shared reference sites, not an Excel edit observation.
    /// The captured cell-call results are exercised by calc-host-vba; broader call edits
    /// and notation-entry behavior remain eng17 questions.
    fn cell_call_sites_preserve_qualifiers_and_builtin_precedence() {
        use ReferenceNotation::{A1, R1C1};
        let (catalog, one, _) = fixture();
        let at = CellKey::new(one, 5, 3).unwrap();
        let text = "A1(2)+Module1.A1(2)+LOG10(100)";
        let converted = convert_notation(text, at, A1, R1C1, &catalog).unwrap();
        assert_eq!(converted, "R[-4]C[-2](2)+Module1.A1(2)+LOG10(100)");
        assert_eq!(
            convert_notation(&converted, at, R1C1, A1, &catalog).as_deref(),
            Some(text)
        );
        let edit = axis(one, EditAxis::Rows, true, 1);
        assert_eq!(
            transform_formula(text, at, &edit, &catalog).as_deref(),
            Some("A2(2)+Module1.A1(2)+LOG10(100)")
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn notation_conversion_preserves_written_range_endpoints() {
        use ReferenceNotation::{A1, R1C1};
        let (catalog, sheet, _) = fixture();
        let at = CellKey::new(sheet, 1, 1).unwrap();
        for (a1, r1c1) in [
            ("$B3:D$4", "R[2]C2:R4C[3]"),
            ("SUM(3:$7)+SUM($B:D)", "SUM(R[2]:R7)+SUM(C2:C[3])"),
        ] {
            assert_eq!(convert_notation(a1, at, A1, R1C1, &catalog).as_deref(), Some(r1c1));
            assert_eq!(convert_notation(r1c1, at, R1C1, A1, &catalog).as_deref(), Some(a1));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    /// Measured: Excel 16.0 through COM on 2026-10-23, each formula set in Sheet1!C5 through
    /// `Range.Formula` and read back through `Range.FormulaR1C1`, and the reverse.
    fn formulas_convert_between_a1_and_r1c1() {
        use ReferenceNotation::{A1, R1C1};
        let (catalog, one, _) = fixture();
        let at = CellKey::new(one, 5, 3).unwrap();
        let to_r1c1 = |text: &str| convert_notation(text, at, A1, R1C1, &catalog).unwrap();
        let to_a1 = |text: &str| convert_notation(text, at, R1C1, A1, &catalog).unwrap();
        assert_eq!(to_r1c1("$B$3+B3+C5"), "R3C2+R[-2]C[-1]+RC");
        assert_eq!(
            to_r1c1("SUM(Sheet2!A1:B2)*$A1"),
            "SUM(Sheet2!R[-4]C[-2]:R[-3]C[-1])*R[-4]C1"
        );
        assert_eq!(
            to_r1c1("SUM(2:4)+SUM(B:B)+SUM($B:$D)"),
            "SUM(R[-3]:R[-1])+SUM(C[-1])+SUM(C2:C4)"
        );
        assert_eq!(to_r1c1("\"B3\"&TaxRate"), "\"B3\"&TaxRate");
        assert_eq!(to_a1("R3C2+R[-2]C[-1]+RC"), "$B$3+B3+C5");
        assert_eq!(to_r1c1("SUM(C:E)+$A$1:B9"), "SUM(C:C[2])+R1C1:R[4]C[-1]");
        assert_eq!(to_a1("SUM(R2:R4)+SUM(C2)"), "SUM($2:$4)+SUM($B:$B)");
        // Whitespace around a range colon is accepted and dropped, as Excel shows `=sum( a1 : a2 )` as
        // `=SUM( A1:A2 )` (Q16); the R1C1 conversion of the spelling is not measured, so only the
        // A1 rendering of the same range is asserted.
        assert_eq!(
            convert_notation("SUM(C : C[2])", at, R1C1, A1, &catalog),
            convert_notation("SUM(C:C[2])", at, R1C1, A1, &catalog)
        );
        // Not measured: an offset that leaves the grid.
        assert_eq!(to_a1("R[-10]C"), "#REF!");
        for text in ["$B$3*2+B3", "SUM(Sheet2!A1:B2)", "SUM(C:E)+$A$1:B9"] {
            assert_eq!(to_a1(&to_r1c1(text)), text, "{text}");
        }
    }

    /// dc-09v: a move (cut and paste) of B2:C3 to E5 on Sheet1, as Excel's move adjusts
    /// references: to a moved cell, and to a range all of whose cells moved, they follow; a range
    /// partly moved, whole rows and columns, and other sheets' cells keep their text.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_move_takes_references_to_the_moved_cells_with_them() {
        let (catalog, one, two) = fixture();
        let at = |sheet, row, column| CellKey::new(sheet, row, column).unwrap();
        let area = GridArea::new(at(one, 2, 2), at(one, 3, 3)).unwrap();
        let edit = StructuralEdit::MoveCells {
            area,
            to: at(one, 5, 5),
            source_name: "Sheet1".to_owned(),
            target_name: "Sheet1".to_owned(),
        };
        let moved = |text: &str, sheet| transform_formula(text, at(sheet, 10, 1), &edit, &catalog);
        assert_eq!(moved("B2*2", one).as_deref(), Some("E5*2"));
        assert_eq!(moved("$B$2+C$3", one).as_deref(), Some("$E$5+F$6"));
        assert_eq!(moved("SUM(B2:C3)", one).as_deref(), Some("SUM(E5:F6)"));
        assert_eq!(moved("SUM(B2:D3)", one), None, "a range partly moved stays");
        assert_eq!(moved("A1+D4", one), None);
        // Excel 16.0.20729, engine cases ms-shiftends-onto, -widen and -split.
        assert_eq!(moved("SUM(Sheet1!B2:Sheet1!B9)", one).as_deref(), Some("SUM(Sheet1!E5:Sheet1!B9)"));
        assert_eq!(moved("SUM(Sheet1!E5:Sheet1!B9)", one).as_deref(), Some("SUM(Sheet1!#REF!:Sheet1!B9)"));
        assert_eq!(moved("SUM(E5:E8)", one), None, "the paste begins with the range");
        assert_eq!(moved("SUM(E4:E6)", one).as_deref(), Some("SUM(E4:E4)"));
        assert_eq!(moved("SUM(2:3)+SUM(B:C)", one), None);
        // Excel 16.0.20729, engine cases ms-recalcmap-*: an end of a range that moves along it takes the range with it.
        let along = |from: (u32, u32), to: (u32, u32), rows: u32, text: &str| {
            let edit = StructuralEdit::MoveCells {
                area: GridArea::new(at(one, from.0, from.1), at(one, from.0 + rows - 1, from.1)).unwrap(),
                to: at(one, to.0, to.1),
                source_name: "Sheet1".to_owned(),
                target_name: "Sheet1".to_owned(),
            };
            transform_formula(text, at(one, 10, 9), &edit, &catalog)
        };
        for (from, to, rows, text, now) in [
            ((1, 1), (2, 1), 1, "SUM(A1:A2)", "SUM(A2:A2)"),
            ((1, 1), (3, 1), 2, "SUM(A1:A3)", "SUM(A3:A4)"),
            ((1, 1), (3, 1), 2, "SUM(A1:A5)", "SUM(A3:A5)"),
            ((2, 1), (4, 1), 1, "SUM(A1:A2)", "SUM(A1:A4)"),
            ((2, 1), (1, 1), 2, "SUM(A1:A3)", "SUM(A1:A2)"),
            ((2, 1), (1, 1), 1, "SUM(A2:A3)", "SUM(A1:A3)"),
            ((1, 1), (1, 3), 1, "SUM($A$1:$D$1)", "SUM($B$1:$D$1)"),
        ] {
            assert_eq!(along(from, to, rows, text).as_deref(), Some(now), "{text} {from:?} to {to:?}");
        }
        assert_eq!(moved("Sheet1!B2", two).as_deref(), Some("Sheet1!E5"));
        assert_eq!(moved("B2", two), None, "Sheet2's B2 did not move");
        // A defined name moves with the cells only when it holds every coordinate absolute.
        assert_eq!(
            transform_name("Sheet1!$B$2", one, &edit, &catalog).as_deref(),
            Some("Sheet1!$E$5")
        );
        assert_eq!(transform_name("Sheet1!B$2", one, &edit, &catalog), None);
        assert_eq!(edit.cell(at(one, 3, 2)), Some(at(one, 6, 5)));
        assert_eq!(edit.cell(at(one, 1, 1)), Some(at(one, 1, 1)));
    }

    /// dc-2y7n7: whole columns that move take the references to them along.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn references_to_whole_columns_follow_whole_columns() {
        let (catalog, one, two) = fixture();
        let at = |sheet, row, column| CellKey::new(sheet, row, column).unwrap();
        let edit = |last: (u32, u32), to: CellKey| StructuralEdit::MoveCells {
            area: GridArea::new(at(one, 1, 1), at(one, last.0, last.1)).unwrap(),
            to,
            source_name: "Sheet1".to_owned(),
            target_name: if to.sheet() == one { "Sheet1".to_owned() } else { "Sheet2".to_owned() },
        };
        let moved = |text: &str, edit: &StructuralEdit| transform_formula(text, at(one, 9, 9), edit, &catalog);
        // Columns A and B go to E and F.
        let columns = edit((MAX_ROWS, 2), at(one, 1, 5));
        for (text, wanted) in [
            ("SUM(A:A)", Some("SUM(E:E)")),
            ("SUM($A:B)", Some("SUM($E:F)")),
            ("SUM(A1:A5000)", Some("SUM(E1:E5000)")),
            ("SUM(A:C)", None),
            ("SUM(E:E)", Some("SUM(#REF!)")),
            ("SUM(D:F)", Some("SUM(D:D)")),
            ("SUM(2:3)", None),
        ] {
            assert_eq!(moved(text, &columns).as_deref(), wanted, "{text}");
        }
        assert_eq!(moved("SUM(A:A)", &edit((MAX_ROWS, 2), at(two, 1, 5))).as_deref(), Some("SUM(Sheet2!E:E)"));
        assert_eq!(moved("SUM(1:$2)", &edit((2, MAX_COLUMNS), at(one, 7, 1))).as_deref(), Some("SUM(7:$8)"));
    }

    /// dc-p1ef1.16: only a reference that lies wholly within the columns of the cells that move follows them. The answers
    /// for B5:D5 are Excel 16.0.20625's.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn shifted_cells_take_only_the_ranges_within_their_columns_along() {
        let (catalog, one, _) = fixture();
        let at = |row, column| CellKey::new(one, row, column).unwrap();
        let area = GridArea::new(at(5, 2), at(5, 4)).unwrap();
        let far = at(20, 9);
        for (text, inserted, deleted) in [
            ("A1:G12", None, None),
            ("C5:F9", None, None),
            ("$A$4:$C$4", None, None),
            ("4:5", None, None),
            ("C:D", None, None),
            ("A5:G5", None, None),
            ("F5:G9", None, None),
            ("B5:D5", Some("B6:D6"), Some("#REF!")),
            ("B4:D6", Some("B4:D7"), Some("B4:D5")),
            ("B9:D9", Some("B10:D10"), Some("B8:D8")),
            ("B1:D12", Some("B1:D13"), Some("B1:D11")),
        ] {
            assert!(shift_formula_supported(text, far, area, true, false, &catalog), "{text}");
            for (insert, wanted) in [(true, inserted), (false, deleted)] {
                let edit = StructuralEdit::ShiftCells { area, down: true, insert };
                assert_eq!(transform_formula(text, far, &edit, &catalog).as_deref(), wanted, "{text}");
            }
        }
    }

    /// dc-gf0: a move of Sheet1!A1:B3 to Sheet2!C2, the forms Excel 16.0.20430 wrote for the same
    /// move (calc-host's tests/fixtures/dc_gf0/cut-excel.json, with Data as Sheet1 and Other as
    /// Sheet2): references to the moved cells follow with Sheet2's qualifier, a formula that moves
    /// keeps reading its old sheet's cells, a range loses the band that moved away, and a
    /// reference to the cells written over is `#REF!`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_move_to_another_sheet_qualifies_and_cuts_as_excel_does() {
        let (catalog, one, two) = fixture();
        let at = |sheet, row, column| CellKey::new(sheet, row, column).unwrap();
        let edit = StructuralEdit::MoveCells {
            area: GridArea::new(at(one, 1, 1), at(one, 3, 2)).unwrap(),
            to: at(two, 2, 3),
            source_name: "Sheet1".to_owned(),
            target_name: "Sheet2".to_owned(),
        };
        let moved = |text: &str, cell: CellKey| transform_formula(text, cell, &edit, &catalog);
        // Formulas that move with the cells.
        assert_eq!(moved("A1*10", at(one, 1, 2)).as_deref(), Some("C2*10"));
        assert_eq!(
            moved("A1+Sheet2!A1+D1", at(one, 3, 2)).as_deref(),
            Some("C2+Sheet2!A1+Sheet1!D1")
        );
        // Formulas that stay.
        assert_eq!(moved("B1+1", at(one, 1, 3)).as_deref(), Some("Sheet2!D2+1"));
        assert_eq!(
            moved("$A$2*A3", at(one, 3, 3)).as_deref(),
            Some("Sheet2!$C$3*Sheet2!C4")
        );
        assert_eq!(
            moved("SUM(A1:A5)", at(one, 2, 3)).as_deref(),
            Some("SUM(A4:A5)")
        );
        assert_eq!(
            moved("SUM(A2:A5)", at(one, 2, 3)).as_deref(),
            Some("SUM(A4:A5)")
        );
        assert_eq!(
            moved("SUM(A1:B5)", at(one, 2, 3)).as_deref(),
            Some("SUM(A4:B5)")
        );
        assert_eq!(
            moved("SUM(A1:C2)", at(one, 2, 3)).as_deref(),
            Some("SUM(C1:C2)")
        );
        assert_eq!(
            moved("SUM(A1:C5)", at(one, 2, 3)),
            None,
            "no band of whole rows or columns"
        );
        assert_eq!(
            moved("Sheet1!A1", at(two, 1, 2)).as_deref(),
            Some("Sheet2!C2")
        );
        assert_eq!(
            moved("SUM(Sheet1!A1:C3)", at(two, 1, 2)).as_deref(),
            Some("SUM(Sheet1!C1:C3)")
        );
        // The cells the paste writes over.
        assert_eq!(moved("C3", at(two, 9, 1)).as_deref(), Some("#REF!"));
        assert_eq!(
            moved("Sheet2!C2:D3", at(one, 9, 1)).as_deref(),
            Some("Sheet2!#REF!")
        );
        assert_eq!(
            moved("SUM(C1:C3)", at(two, 9, 1)).as_deref(),
            Some("SUM(C1:C1)")
        );
        // Names: an absolute one follows or is cut; a mixed one stays.
        assert_eq!(
            transform_name("Sheet1!$A$1:$A$3", one, &edit, &catalog).as_deref(),
            Some("Sheet2!$C$2:$C$4")
        );
        assert_eq!(
            transform_name("Sheet1!$A$1:$A$5", one, &edit, &catalog).as_deref(),
            Some("Sheet1!$A$4:$A$5")
        );
        assert_eq!(transform_name("Sheet1!$A1", one, &edit, &catalog), None);
    }
}

/// Checks the presently supported rectangular shift contract before any cells are changed.
/// 3D references and relative defined names need
/// Excel readings before they can be transformed without guessing.
pub fn shift_formula_supported(
    text: &str,
    at: CellKey,
    area: GridArea,
    down: bool,
    name: bool,
    catalog: &dyn ReferenceCatalog,
) -> bool {
    let source = format!("={}", text.trim_start_matches('='));
    let tree = crate::parse_formula(&source);
    if !tree.diagnostics().is_empty() {
        return false;
    }
    let units: Vec<u16> = source.encode_utf16().collect();
    let anchor = FormulaAnchor::new(at);
    for site in bind_references(&tree, ReferenceNotation::A1, anchor, catalog) {
        let Ok(operand) = &site.binding else {
            continue;
        };
        if matches!(operand.sheet, SheetTarget::Span { .. }) {
            return false;
        }
        let Ok(placed) = operand.instantiate(anchor) else {
            continue;
        };
        if placed.sheet() != area.sheet() {
            continue;
        }
        // A name that names a table keeps doing so, or loses the column.
        if name && site.structured && !site.this_row {
            continue;
        }
        if name
            && !matches!(
                name_ends(
                    &site,
                    &units,
                    &StructuralEdit::ShiftCells {
                        area,
                        down,
                        insert: true
                    }
                ),
                NameEnds::Absolute
            )
        {
            return false;
        }
        let (low, high, first, last, band_low, band_high, band_first) = if down {
            (
                placed.first().column(),
                placed.last().column(),
                placed.first().row(),
                placed.last().row(),
                area.first().column(),
                area.last().column(),
                area.first().row(),
            )
        } else {
            (
                placed.first().row(),
                placed.last().row(),
                placed.first().column(),
                placed.last().column(),
                area.first().row(),
                area.last().row(),
                area.first().column(),
            )
        };
        let _ = first;
        if high < band_low || low > band_high || last < band_first {
            continue;
        }
        // `[@Qty]` keeps its spelling where the cell moves with its table. The host refuses to move a part of a table.
        if site.this_row && !(at.sheet() == area.sheet() && (band_low..=band_high).contains(&if down { at.column() } else { at.row() })) {
            return false;
        }
        // A range that reaches past the columns whose cells move down or up keeps its text, whole rows and columns too
        // (Excel 16.0.20625, dc-p1ef1.16).
        if low < band_low || high > band_high || matches!(operand.shape, ReferenceShape::Rows { .. } | ReferenceShape::Columns { .. }) {
            continue;
        }
        if name
            && !matches!(
                name_ends(
                    &site,
                    &units,
                    &StructuralEdit::ShiftCells {
                        area,
                        down,
                        insert: true
                    }
                ),
                NameEnds::Absolute
            )
        {
            return false;
        }
    }
    true
}
