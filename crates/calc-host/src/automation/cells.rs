//! Range structure members: Insert, Delete (dc-oxh8w.4). Whole rows and columns go through the
//! axis edit, any other range through the cell shift, so references adjust as the Insert and Delete
//! commands of the grid do.
use super::*;
use crate::{Axis, AxisChange, AxisEdit, SessionCommand, SortKey, SortOptions, WorkbookCommand};
use calc_value::{MAX_COLUMNS, MAX_ROWS};

/// The open bead that owns the structural remainders this file refuses.
const OWNER: &str = "dc-oxh8w.43";

pub(super) const XL_SHIFT_DOWN: i64 = -4121;
const XL_SHIFT_TO_RIGHT: i64 = -4161;
pub(super) const XL_SHIFT_UP: i64 = -4162;
const XL_SHIFT_TO_LEFT: i64 = -4159;

impl WorkbookAutomation {
    pub(super) fn register_cells(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "Insert", InvokeKind::Method, Self::range_insert);
        handlers.on("Range", "Delete", InvokeKind::Method, Self::range_delete);
        handlers.on("Range", "Copy", InvokeKind::Method, Self::range_copy);
        handlers.on("Range", "Cut", InvokeKind::Method, Self::range_cut);
        handlers.on("Range", "Sort", InvokeKind::Method, Self::range_sort);
    }

    fn range_insert(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.shift_range(target, call, true)
    }
    fn range_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.shift_range(target, call, false)
    }

    fn range_copy(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.copy_range(target, call, false)
    }
    fn range_cut(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.copy_range(target, call, true)
    }

    /// Copy or Cut with a Destination: the copy and paste of the grid (values, formulas relocated, formats;
    /// a cut also moves references). Without a Destination the source goes to the application's clipboard (clipboard.rs).
    fn copy_range(&self, target: &ObjectRef, call: &Call<'_>, cut: bool) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        let AutoValue::Object(destination) = call.arg(0) else {
            return if call.arg(0).is_missing() {
                self.copy_to_clipboard(target, cut)
            } else {
                Err(geometry::type_mismatch())
            };
        };
        let held = match &destination.key {
            ObjectKey::Range(held)
            | ObjectKey::RangeView {
                reference: held, ..
            } => held.clone(),
            _ => return Err(geometry::type_mismatch()),
        };
        if !self.owns_range(&held) {
            return self.copy_to_another_book(target, destination, cut);
        }
        // A Copy only reads its source: the destination is what is written (a Cut also clears the source).
        self.mutate(target, call, |session, range| {
            let range = range.ok_or_else(geometry::type_mismatch)?;
            if range.area_count() != 1 {
                return Err(AutoError::not_modelled(
                    format!("{} multi-area write", call.label()),
                    "dc-1nbp.6",
                ));
            }
            let to = self.resolve(&mut Access::Session(session, false), &held)?;
            if to.area_count() != 1 {
                return Err(AutoError::not_modelled(
                    "Range.Copy to several areas",
                    OWNER,
                ));
            }
            let from = super::clipboard::copied_part(session, range.areas()[0]);
            let to = super::clipboard::pasted_part(from, to.areas()[0]);
            self.guard_area(session, Self::written_area(from, to, false))?;
            if cut {
                self.guard_locked(session, &range)?;
            }
            Ok(SessionCommand::Copy { from, to, cut })
        })?;
        Ok(AutoValue::Bool(true))
    }

    /// Copy with a Destination in another open workbook: that workbook pastes it.
    fn copy_to_another_book(&self, target: &ObjectRef, destination: &ObjectRef, cut: bool) -> Reply {
        if cut {
            return Err(AutoError::not_modelled("Range.Cut into another workbook", OWNER));
        }
        let kept = self.runtime().app.clipboard.borrow_mut().take();
        let copied = self.copy_to_clipboard(target, false).and_then(|_| {
            let mut to = destination.clone();
            to.interface = target.interface;
            self.invoke_named(&to, "PasteSpecial", InvokeKind::Method, &[])
        });
        // What was marked before stays marked.
        *self.runtime().app.clipboard.borrow_mut() = kept;
        copied.map(|_| AutoValue::Bool(true))
    }

    /// Insert or Delete: whole rows or columns shift the sheet's axis, other ranges shift cells along the
    /// requested direction, or, with Shift omitted, the way the range's shape says (wider than tall:
    /// vertically; taller than wide: horizontally).
    fn shift_range(&self, target: &ObjectRef, call: &Call<'_>, insert: bool) -> Reply {
        let max_args = if insert { 2 } else { 1 };
        if call.args.len() > max_args {
            return Err(geometry::bad_count());
        }
        // CopyOrigin: xlFormatFromLeftOrAbove (0, the default) or xlFormatFromRightOrBelow (1).
        let from_after = if insert {
            match call.arg(1) {
                AutoValue::Missing | AutoValue::Empty => false,
                other => match geometry::integer(other)? {
                    0 => false,
                    1 => true,
                    _ => {
                        return Err(AutoError::excel(
                            1004,
                            "Application-defined or object-defined error",
                        ));
                    }
                },
            }
        } else {
            false
        };
        if let Some(other) =
            Some(call.arg(0)).filter(|a| !a.is_missing() && !matches!(a, AutoValue::Empty))
        {
            if ![
                XL_SHIFT_DOWN,
                XL_SHIFT_TO_RIGHT,
                XL_SHIFT_UP,
                XL_SHIFT_TO_LEFT,
            ]
            .contains(&geometry::integer(other)?)
            {
                return Err(AutoError::excel(
                    1004,
                    "Application-defined or object-defined error",
                ));
            }
        }
        let shift = match call.arg(0) {
            AutoValue::Missing | AutoValue::Empty => None,
            other => Some(geometry::integer(other)?),
        };
        // Marked cells go into the room that Insert makes for them.
        let clip = if insert { self.clip_to_insert(call)? } else { None };
        let room = std::cell::Cell::new(None);
        let widened = |area: GridArea| match &clip {
            Some(clip) => clip.room_at(area),
            None => Ok(area),
        };
        let guard = |session: &HostSession, area: GridArea| self.guard_shift(session, widened(area)?, insert);
        self.mutate_range_guarded(target, call, super::OWNER, guard, |session, range| {
            let area = widened(range.areas()[0])?;
            room.set(Some(area));
            let sheet = area.sheet();
            let (first, last) = (area.first(), area.last());
            let whole_rows = first.column() == 1 && last.column() == MAX_COLUMNS;
            let whole_columns = first.row() == 1 && last.row() == MAX_ROWS;
            let change = if insert {
                AxisChange::Insert
            } else {
                AxisChange::Delete
            };
            let axis_edit = |axis, first, count| {
                AxisEdit::new(sheet, axis, change, first, count)
                    .map(SessionCommand::EditAxis)
                    .map_err(|_| {
                        AutoError::excel(1004, "Application-defined or object-defined error")
                    })
            };
            // The whole sheet is every row: deleting it clears every cell and adjusts references as Excel does.
            if (whole_rows || whole_columns) && from_after {
                return Err(AutoError::not_modelled(
                    "Range.Insert CopyOrigin xlFormatFromRightOrBelow on whole rows or columns",
                    OWNER,
                ));
            }
            if whole_rows {
                return axis_edit(Axis::Rows, first.row(), area.row_count());
            }
            if whole_columns {
                return axis_edit(Axis::Columns, first.column(), area.column_count());
            }
            let (vertical, horizontal) = if insert {
                (XL_SHIFT_DOWN, XL_SHIFT_TO_RIGHT)
            } else {
                (XL_SHIFT_UP, XL_SHIFT_TO_LEFT)
            };
            let down = match shift {
                Some(s) if s == vertical => true,
                Some(s) if s == horizontal => false,
                Some(_) => {
                    return Err(AutoError::excel(
                        1004,
                        "Application-defined or object-defined error",
                    ));
                }
                None => {
                    area.column_count() >= area.row_count()
                        || area.column_count() == 1 && area.row_count() == 1
                }
            };
            if !from_after && let Some(change) = Self::table_shift(session, area, shift, insert) {
                return Ok(SessionCommand::Command(WorkbookCommand::Table { revision: session.host().revision().get(), change }));
            }
            Ok(SessionCommand::Command(WorkbookCommand::ShiftCells {
                area,
                down,
                insert,
                from_after,
            }))
        })?;
        if let (Some(clip), Some(room)) = (clip, room.get()) {
            self.fill_room(target, call, clip, room)?;
        }
        Ok(AutoValue::Bool(true))
    }

    /// Inserting or deleting cells over the whole width of a table's data rows is a change of its rows, and over its
    /// whole height one of its columns, whichever way the shape of the cells points.
    fn table_shift(session: &HostSession, area: GridArea, shift: Option<i64>, insert: bool) -> Option<crate::TableChange> {
        let (first, last) = (area.first(), area.last());
        let definitions = session.host().model().definitions();
        let table = definitions.tables().iter().find(|table| table.area.contains(first) && table.area.contains(last))?;
        let (top, bottom) = (table.area.first(), table.area.last());
        let across = shift.is_some_and(|shift| shift == if insert { XL_SHIFT_TO_RIGHT } else { XL_SHIFT_TO_LEFT });
        let data = top.row() + table.header_rows..=bottom.row() - table.totals_rows;
        let (part, cells) = (table.part.clone(), area);
        if !across && (first.column(), last.column()) == (top.column(), bottom.column()) && data.contains(&first.row()) && data.contains(&last.row()) {
            return Some(crate::TableChange::ShiftRow { part, cells, insert });
        }
        let down = shift.is_some() && !across;
        let height = (first.row(), last.row()) == (top.row(), bottom.row());
        (!down && height && (first.column(), last.column()) != (top.column(), bottom.column())).then_some(match insert {
            true => crate::TableChange::InsertColumn { part, cells },
            false => crate::TableChange::DeleteColumn { part, cells },
        })
    }

    /// The marked cells that `Range.Insert` puts in: those of the last Copy or Cut, while they are marked.
    fn clip_to_insert(&self, call: &Call<'_>) -> Result<Option<InsertedClip>, AutoError> {
        let runtime = self.runtime();
        let clipboard = runtime.app.clipboard.borrow();
        let Some((clip, marked)) = clipboard.as_ref().and_then(|clip| Some((clip, clip.marked()?))) else {
            return Ok(None);
        };
        let snapshots = clip.snapshots();
        let [_] = &*snapshots else {
            return Err(AutoError::not_modelled(format!("{} of cells copied from several areas", call.label()), OWNER));
        };
        // The rows of whole columns that hold nothing are not among the copied cells.
        let corner = |row, column| CellKey::new(marked.sheet, row, column).expect("a marked cell");
        let area = GridArea::new(corner(marked.top, marked.left), corner(marked.bottom, marked.right)).expect("one sheet");
        let cut = clip.is_cut();
        if cut && (marked.workbook != self.metadata()?.workbook || !(whole_rows(area) || whole_columns(area))) {
            return Err(AutoError::not_modelled(
                format!("{} of cut cells that are not whole rows or columns of this workbook", call.label()), OWNER,
            ));
        }
        Ok(Some(InsertedClip { snapshots: std::rc::Rc::clone(&snapshots), area, cut }))
    }

    /// Puts the marked cells into the room made for them. The rows or columns of a Cut leave their old place.
    fn fill_room(&self, target: &ObjectRef, call: &Call<'_>, clip: InsertedClip, room: GridArea) -> Result<(), AutoError> {
        if !clip.cut {
            self.mutate(target, call, |session, _| {
                self.guard_area(session, room)?;
                crate::prepare_paste_oriented(
                    session.host(), crate::PasteSource::Snapshot { snapshot: &clip.snapshots[0], cut: false },
                    super::clipboard::pasted_part(clip.snapshots[0].area(), room), crate::PasteMode::All, false,
                )
                .map(|plan| SessionCommand::Command(WorkbookCommand::Paste(plan)))
                .map_err(|why| AutoError::excel(1004, format!("{} failed: {why}", call.label())))
            })?;
            return Ok(());
        }
        let (rows, axis) = if whole_rows(room) { (true, Axis::Rows) } else { (false, Axis::Columns) };
        let place = |area: GridArea| if rows { (area.first().row(), area.row_count()) } else { (area.first().column(), area.column_count()) };
        let ((mut from, count), (to, _)) = (place(clip.area), place(room));
        // The room pushed the cells behind it along.
        if clip.area.sheet() == room.sheet() && from >= to {
            from += count;
        }
        let failed = |_| AutoError::excel(1004, "Insert method of Range class failed");
        let whole = |sheet, from: u32, breadth: u32| {
            let cell = |row, column| CellKey::new(sheet, row, column).map_err(failed);
            if rows {
                GridArea::new(cell(from, 1)?, cell(from + count - 1, breadth)?)
            } else {
                GridArea::new(cell(1, from)?, cell(breadth, from + count - 1)?)
            }
            .map_err(failed)
        };
        let source = whole(clip.area.sheet(), from, if rows { MAX_COLUMNS } else { MAX_ROWS })?;
        self.mutate(target, call, |session, _| {
            self.guard_shift(session, source, false)?;
            // Only the part of the rows or columns that holds something moves.
            let breadth = session.host().used_extent(source.sheet())
                .map_or(1, |used| if rows { used.last().column() } else { used.last().row() });
            Ok(SessionCommand::Copy {
                from: whole(source.sheet(), from, breadth)?,
                to: whole(room.sheet(), to, breadth)?,
                cut: true,
            })
        })?;
        self.mutate(target, call, |_, _| {
            AxisEdit::new(source.sheet(), axis, AxisChange::Delete, from, count).map(SessionCommand::EditAxis)
                .map_err(|_| AutoError::excel(1004, "Insert method of Range class failed"))
        })?;
        self.runtime().execute_app(self.actor(), crate::runtime::AppCommand::ClearMark)?;
        Ok(())
    }
}

fn whole_rows(area: GridArea) -> bool {
    area.first().column() == 1 && area.last().column() == MAX_COLUMNS
}

fn whole_columns(area: GridArea) -> bool {
    area.first().row() == 1 && area.last().row() == MAX_ROWS
}

/// The marked cells that an Insert puts in.
struct InsertedClip {
    snapshots: std::rc::Rc<[crate::CopySnapshot]>,
    area: GridArea,
    cut: bool,
}

impl InsertedClip {
    /// The cells an Insert at `at` moves away for these: as many as were copied, or a multiple of them where the range
    /// has one. Whole rows and columns make room for whole rows and columns.
    fn room_at(&self, at: GridArea) -> Result<GridArea, AutoError> {
        let failed = |_| AutoError::excel(1004, "Insert method of Range class failed");
        let (rows, columns) = (whole_rows(self.area), whole_columns(self.area));
        // Copied cells fill whole rows and columns that hold them a whole number of times.
        let fills = |whole: u32, copied: u32| !self.cut && whole.is_multiple_of(copied);
        if !rows && whole_rows(at) && !fills(MAX_COLUMNS, self.area.column_count())
            || !columns && whole_columns(at) && !fills(MAX_ROWS, self.area.row_count())
        {
            return Err(AutoError::not_modelled("Range.Insert of whole rows or columns while other cells are marked for copying", OWNER));
        }
        let several = |wanted: u32, copied: u32| if !self.cut && wanted.is_multiple_of(copied) { wanted } else { copied };
        let (top, height) = if columns { (1, MAX_ROWS) } else { (at.first().row(), several(at.row_count(), self.area.row_count())) };
        let (left, width) = if rows { (1, MAX_COLUMNS) } else { (at.first().column(), several(at.column_count(), self.area.column_count())) };
        GridArea::new(
            CellKey::new(at.sheet(), top, left).map_err(failed)?,
            CellKey::new(at.sheet(), top + height - 1, left + width - 1).map_err(failed)?,
        )
        .map_err(failed)
    }
}

impl WorkbookAutomation {
    /// Range.Sort uses up to three range keys, Order, Header, MatchCase and the normal sort order.
    /// Excel widens a single cell to its current region.
    fn range_sort(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 16 {
            return Err(geometry::bad_count());
        }
        let refuse = |what: &str| Err(AutoError::not_modelled(format!("Range.Sort {what}"), OWNER));
        let given = |index: usize| !call.arg(index).is_missing();
        let number = |index: usize, default: i64| -> Result<i64, AutoError> {
            if given(index) {
                geometry::integer(call.arg(index))
            } else {
                Ok(default)
            }
        };
        if given(3) || given(15) {
            return refuse("Type and SubField1");
        }
        // Excel reserves 1 for normal order. Custom list n uses n + 1.
        let mut custom: Vec<String> = Vec::new();
        match number(8, 1)? {
            1 => {}
            invalid if invalid < 1 => {
                return Err(AutoError::excel(1004, "Sort method of Range class failed"));
            }
            list @ 2..=5 => custom = super::sort_object::BUILT_IN_ORDERS[list as usize - 2].split(',').map(str::to_owned).collect(),
            _ => return refuse("custom order"),
        }
        let bad = || AutoError::excel(1004, "Application-defined or object-defined error");
        // xlGuess 0, xlYes 1, xlNo 2; xlPinYin 1, xlStroke 2; DataOption 0 or 1.
        // Excel 16.0.20625 sorts rows for xlTopToBottom (1) and columns for xlLeftToRight (2).
        let header = number(7, 2)?;
        let orientation = number(10, 1)?;
        let method = number(11, 1)?;
        let (order_a, order_b, order_c) = (number(1, 1)?, number(4, 1)?, number(6, 1)?);
        if !(0..=2).contains(&header)
            || !(1..=2).contains(&orientation)
            || !(1..=2).contains(&method)
            || ![number(12, 0)?, number(13, 0)?, number(14, 0)?]
                .iter()
                .all(|d| (0..=1).contains(d))
            || ![order_a, order_b, order_c]
                .iter()
                .all(|o| (1..=2).contains(o))
        {
            return Err(bad());
        }
        if orientation == 2 {
            return refuse("left-to-right orientation");
        }
        if method != 1 || number(12, 0)? != 0 || number(13, 0)? != 0 || number(14, 0)? != 0 {
            return refuse("SortMethod and DataOption");
        }
        let case_sensitive = match call.arg(9) {
            AutoValue::Missing | AutoValue::Empty => false,
            AutoValue::Bool(value) => *value,
            _ => return Err(geometry::type_mismatch()),
        };
        let mut keys = Vec::new();
        for (key, order) in [(0usize, 1usize), (2, 4), (5, 6)] {
            let key = call.arg(key);
            if key.is_missing() {
                continue;
            }
            let AutoValue::Object(ObjectRef {
                key:
                    ObjectKey::Range(held)
                    | ObjectKey::RangeView {
                        reference: held, ..
                    },
                ..
            }) = key
            else {
                return refuse("with a key that is not a Range");
            };
            let descending = match number(order, 1)? {
                1 => false,
                2 => true,
                _ => {
                    return Err(AutoError::excel(
                        1004,
                        "Application-defined or object-defined error",
                    ));
                }
            };
            keys.push((held.clone(), descending));
        }
        // Protection's rule for a Sort is met below, on the area it widens to.
        self.mutate_range_guarded(target, call, super::OWNER, |_, _| Ok(()), |session, range| {
            let mut area = range.areas()[0];
            // Sorting one cell sorts its current region, as Excel does.
            if area.cell_count() == 1 {
                area = crate::filter::current_region(session.host().model(), area.first());
                if area.cell_count() == 1 {
                    return Err(AutoError::excel(
                        1004,
                        "Application-defined or object-defined error",
                    ));
                }
            }
            // The region a one-cell Sort widened to is written too. Protection lets a Sort through only with
            // AllowSorting and unlocked cells, or UserInterfaceOnly (ww24/b case 1, dc-l74t0).
            self.guard_edit_as(session, area.sheet(), crate::ProtectedEdit::Sort(area), || {
                AutoError::excel(1004, "Sort method of Range class failed")
            })?;
            let header = match header {
                0 => guess_sort_header(session.host(), area)?,
                1 => true,
                _ => false,
            };
            let mut sort_keys = Vec::new();
            for (held, descending) in &keys {
                let key = self.resolve(&mut Access::Session(session, false), held)?;
                let column = key.areas()[0].first().column();
                if key.areas()[0].sheet() != area.sheet()
                    || column < area.first().column()
                    || column > area.last().column()
                {
                    return Err(AutoError::excel(
                        1004,
                        "Application-defined or object-defined error",
                    ));
                }
                sort_keys.push(SortKey {
                    column,
                    descending: *descending,
                });
            }
            // Without a key the first column is it.
            if sort_keys.is_empty() {
                sort_keys.push(SortKey { column: area.first().column(), descending: order_a == 2 });
            }
            Ok(SessionCommand::Command(WorkbookCommand::SortRowsWithOptions {
                area,
                keys: sort_keys,
                header,
                revision: session.host().revision().get(),
                options: SortOptions {
                    case_sensitive,
                    custom_orders: if custom.is_empty() { Vec::new() } else { vec![custom.clone()] },
                },
            }))
        })?;
        Ok(AutoValue::Bool(true))
    }
}

/// The Range.Sort xlGuess cases measured in Excel 16.0.20625 use the whole range.
pub(super) fn guess_sort_header(host: &crate::HostState, area: GridArea) -> Result<bool, AutoError> {
    use crate::ProjectedValue::{Calculated, Empty, FileCached, Literal, NotModeled, Stale};
    use std::borrow::Cow;

    let rows = area.row_count() as usize;
    if rows < 2 {
        return Ok(false);
    }
    let refuse = |detail: &str| {
        AutoError::not_modelled(format!("Range.Sort Header xlGuess {detail}"), OWNER)
    };
    if area.cell_count() > crate::COPY_LIMIT {
        return Err(refuse("above the sort range limit"));
    }
    let cells = (area.first().column()..=area.last().column())
        .flat_map(|column| {
            (area.first().row()..=area.last().row()).map(move |row| {
                CellKey::new(area.sheet(), row, column).expect("cell in sort range")
            })
        })
        .collect();
    let page = crate::project(host, &crate::ProjectionRequest { cells })
        .map_err(|why| refuse(&why.to_string()))?;
    let columns = page.cells().chunks_exact(rows);
    // A formatted first row can mark a header even when its values have the same types.
    let formatted_header = columns.clone().all(|column| {
        let first = host.cell_style(column[0].at());
        let body = host.cell_style(column[1].at());
        first != body
            && column[2..]
                .iter()
                .all(|cell| host.cell_style(cell.at()) == body)
    });
    if formatted_header {
        return Ok(true);
    }
    fn displayed(cell: &crate::ProjectedCell) -> Option<Cow<'_, CalcValue>> {
        match cell.value() {
            Empty => Some(Cow::Owned(CalcValue::empty())),
            Literal(value) | Calculated { value, .. } => Some(Cow::Borrowed(value)),
            FileCached(cache) => Some(Cow::Owned(cache.value().to_value())),
            Stale(stale) => stale.displayed_value().map(Cow::Owned),
            NotModeled { .. } => None,
        }
    }
    let missing = || refuse("with cells lacking displayed values");
    let mut header = false;
    for column in columns {
        let text_above = displayed(&column[0]).ok_or_else(missing)?.as_text().is_some();
        let mut has_number = false;
        let mut numeric_body = true;
        for cell in &column[1..] {
            let value = displayed(cell).ok_or_else(missing)?;
            let number = value.as_number().is_some();
            has_number |= number;
            numeric_body &= number || value.is_empty();
        }
        // Text over a numeric column can mark a header even when sorting by a different key.
        header |= text_above && has_number && numeric_body;
    }
    Ok(header)
}
