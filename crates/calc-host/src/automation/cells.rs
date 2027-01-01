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
        let opened = std::cell::Cell::new(None);
        self.mutate_table_pasting(target, call, true, |session, range| {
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
            // Whole columns and rows are taken as such: only the used cells are written, and their widths go along.
            let from = range.areas()[0];
            let to = super::clipboard::pasted_part("Copy", from, from, to.areas()[0])?;
            self.guard_area(session, Self::written_area(from, to, false))?;
            if cut {
                self.guard_locked(session, &range)?;
            }
            let written = Self::written_area(from, to, false);
            let mut mode = crate::PasteMode::All;
            if !cut && Self::protects_from_macros(session, to.sheet()) {
                mode = Self::mode_under_protection(session, to.sheet(), mode).unwrap_or(crate::PasteMode::Formulas);
                opened.set((mode == crate::PasteMode::All).then_some(written));
            }
            // Merged cells go along, which the plain copy of cells knows nothing of.
            let host = session.host();
            let merged = |area: GridArea| host.merged_areas(area.sheet()).iter().any(|merge| merge.intersection(area).is_some());
            let filtered = !cut && from.row_count() == 1 && crate::paste::hides_rows(host, to);
            if mode != crate::PasteMode::All || merged(from) || merged(written) || filtered {
                let failed = |why: String| super::clipboard::paste_failed(&format!("Range.{}", call.member.name), why);
                let snapshot = crate::CopySnapshot::capture(host, from).map_err(|why| failed(why.to_string()))?;
                let plan = host.prepare_range_transfer(&snapshot, to, cut, false, mode).map_err(failed)?;
                return Ok(SessionCommand::Command(WorkbookCommand::Paste(plan)));
            }
            Ok(SessionCommand::Copy { from, to, cut })
        })?;
        if let Some(area) = opened.take() {
            self.keep_unlocked(target, call, area)?;
        }
        Ok(AutoValue::Bool(true))
    }

    /// Copy with a Destination in another open workbook: that workbook pastes it.
    fn copy_to_another_book(&self, target: &ObjectRef, destination: &ObjectRef, cut: bool) -> Reply {
        let kept = self.runtime().app.clipboard.borrow_mut().take();
        let copied = self.copy_to_clipboard(target, cut).and_then(|_| {
            let mut to = destination.clone();
            to.interface = target.interface;
            if let Some(clip) = self.runtime().app.clipboard.borrow_mut().as_mut() {
                clip.go_straight();
            }
            self.invoke_named(&to, "PasteSpecial", InvokeKind::Method, &[])
        });
        // What was marked before stays marked.
        *self.runtime().app.clipboard.borrow_mut() = kept;
        copied.map(|_| AutoValue::Bool(true))
    }

    /// [`Self::mutate`] for a paste: with `fills` it puts something in cells, and a table there makes room for it and
    /// takes in the cells beside it, as after a person's paste (Excel 16.0.20625, 25 December 2026, table-edges.tsv).
    pub(super) fn mutate_table_pasting(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        fills: bool,
        intent: impl FnMut(&HostSession, Option<ReferenceLike>) -> Result<SessionCommand, AutoError>,
    ) -> Reply {
        let intent = std::cell::RefCell::new(intent);
        let paste = std::cell::RefCell::new(None);
        let pre = |session: &mut HostSession, range: Option<&ReferenceLike>| {
            if fills && !session.host().model().definitions().tables().is_empty() {
                let to = match (*intent.borrow_mut())(session, range.cloned())? {
                    SessionCommand::Command(WorkbookCommand::Paste(plan)) if plan.coordinates().is_none() => Some(plan.target()),
                    // Fewer cells than were copied, and it is pasted once from the first.
                    SessionCommand::Copy { from, to, cut: false } if to.row_count() < from.row_count() || to.column_count() < from.column_count() => {
                        let end = CellKey::new(to.sheet(), to.first().row() + from.row_count() - 1, to.first().column() + from.column_count() - 1);
                        end.ok().and_then(|end| GridArea::new(to.first(), end).ok())
                    }
                    SessionCommand::Copy { to, cut: false, .. } => Some(to),
                    _ => None,
                };
                if let Some(to) = to {
                    let ready = session.before_program_paste(to).map_err(|reason| super::mutation::refused_edit(reason, OWNER))?;
                    *paste.borrow_mut() = Some(ready);
                }
            }
            Ok(super::mutation::PreWrite::Same)
        };
        let reply = self.mutate_pre(target, call, OWNER, pre, |session, range| (*intent.borrow_mut())(session, range));
        if let Some(ready) = paste.take() {
            let mut ready = Some(ready);
            self.with_write(|session| {
                if let Some(ready) = ready.take() {
                    let progress = session.after_program_paste(ready, reply.is_ok());
                    Self::settle(session, progress, call)?;
                    self.context_changed(session);
                }
                Ok(AutoValue::Empty)
            })?;
        }
        reply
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
                && !(insert && matches!(geometry::integer(other)?, 1 | 2))
            {
                return Err(AutoError::excel(
                    1004,
                    "Application-defined or object-defined error",
                ));
            }
        }
        let shift = match call.arg(0) {
            AutoValue::Missing | AutoValue::Empty => None,
            // 1 and 2 are Excel 4's numbers.
            other => Some(match geometry::integer(other)? {
                1 if insert => XL_SHIFT_TO_RIGHT,
                2 if insert => XL_SHIFT_DOWN,
                shift => shift,
            }),
        };
        // Marked cells go into the room that Insert makes for them.
        let clip = if insert { self.clip_to_insert(call)? } else { None };
        let again = insert && clip.is_none() && self.runtime().app.clipboard.borrow().as_ref().is_some_and(|clip| clip.marked().is_some());
        let room = std::cell::Cell::new(None);
        let widened = |area: GridArea| match &clip {
            Some(clip) => clip.room_at(area),
            None => Ok(area),
        };
        let guard = |session: &HostSession, area: GridArea| self.guard_shift(session, widened(area)?, insert);
        // Several areas at once in a filtered table are refused as one of its rows is.
        self.with_range(target, |access, _, range, _| {
            let host = Self::session_of(access, call)?.host();
            let filtered = |table: &calc_doc_model::Table| table.filter.as_ref().is_some_and(|filter| !filter.columns.is_empty());
            let meets = |table: &&calc_doc_model::Table| filtered(table) && range.areas().iter().any(|area| area.intersection(table.area).is_some());
            if range.area_count() > 1 && host.model().definitions().tables().iter().any(|table| meets(&table)) {
                return Err(AutoError::excel(1004, format!("{} method of Range class failed", if insert { "Insert" } else { "Delete" })));
            }
            Ok(AutoValue::Empty)
        })?;
        if let Some(areas) = self.areas_from_the_end(target, if insert { "Insert" } else { "Delete" })? {
            for area in areas {
                self.shift_range(&area, call, insert)?;
            }
            return Ok(AutoValue::Bool(true));
        }
        self.mutate_range_guarded(target, call, super::OWNER, guard, |session, range| {
            let area = widened(range.areas()[0])?;
            let shift = clip.as_ref().map_or(shift, |clip| clip.way(range.areas()[0], shift));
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
            let place = |down: bool| -> Result<(), AutoError> {
                if let Some(clip) = clip.as_ref().filter(|clip| clip.own) {
                    clip.pushed(area, down)?;
                }
                room.set(Some((area, down)));
                Ok(())
            };
            // The whole sheet is every row: deleting it clears every cell and adjusts references as Excel does.
            if whole_rows {
                place(true)?;
                return axis_edit(Axis::Rows, first.row(), area.row_count());
            }
            if whole_columns {
                place(false)?;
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
            place(down)?;
            if !from_after && let Some(change) = Self::table_shift(session, area, shift, down, insert)? {
                if let crate::TableChange::ShiftRow { part, insert: false, .. } = &change
                    && let Some(edits) = crate::tables::shown_rows_deleted(session, part)
                {
                    let edits = edits.map_err(|reason| super::mutation::refused_edit(reason, OWNER))?;
                    return Ok(SessionCommand::Edit { edits });
                }
                return Ok(SessionCommand::Command(WorkbookCommand::Table { revision: session.host().revision().get(), change }));
            }
            Ok(SessionCommand::Command(WorkbookCommand::ShiftCells {
                area,
                down,
                insert,
                from_after,
            }))
        }).map_err(|why| match why {
            AutoError::Excel { description, .. } if description == crate::tables::says::TEARS_A_MERGE => {
                AutoError::excel(1004, format!("{} method of Range class failed", if insert { "Insert" } else { "Delete" }))
            }
            why => why,
        })?;
        if again {
            self.runtime().execute_app(self.actor(), crate::runtime::AppCommand::Unmark)?;
        }
        if let (Some(clip), Some((room, down))) = (&clip, room.get()) {
            self.fill_room(target, call, clip, room, down)?;
        } else if let Some((room, _)) = room.get().filter(|(room, _)| from_after && (whole_rows(*room) || whole_columns(*room))) {
            self.formats_from_after(target, call, room)?;
        }
        Ok(AutoValue::Bool(true))
    }

    /// Whole rows or columns inserted with `xlFormatFromRightOrBelow` take the formats of the one that now follows them.
    fn formats_from_after(&self, target: &ObjectRef, call: &Call<'_>, room: GridArea) -> Result<(), AutoError> {
        let last = room.last();
        let next = if whole_rows(room) {
            (last.row() < MAX_ROWS).then(|| (CellKey::new(room.sheet(), last.row() + 1, 1), CellKey::new(room.sheet(), last.row() + 1, MAX_COLUMNS)))
        } else {
            (last.column() < MAX_COLUMNS).then(|| (CellKey::new(room.sheet(), 1, last.column() + 1), CellKey::new(room.sheet(), MAX_ROWS, last.column() + 1)))
        };
        let Some((Ok(from), Ok(to))) = next else { return Ok(()) };
        let source = GridArea::new(from, to).map_err(|_| AutoError::excel(1004, "Insert method of Range class failed"))?;
        self.mutate(target, call, |session, _| {
            let failed = |why: String| AutoError::excel(1004, format!("Insert method of Range class failed: {why}"));
            let snapshot = crate::CopySnapshot::capture(session.host(), source).map_err(|why| failed(why.to_string()))?;
            let source = crate::PasteSource::Snapshot { snapshot: &snapshot, cut: false };
            crate::prepare_paste(session.host(), source, room, crate::PasteMode::Formats)
                .map(|plan| SessionCommand::Command(WorkbookCommand::Paste(plan)))
                .map_err(failed)
        })?;
        Ok(())
    }

    /// The areas of a range that has several, the last ones on the sheet first, so that no change moves one that is still
    /// to come. Excel refuses areas that overlap.
    fn areas_from_the_end(&self, target: &ObjectRef, member: &str) -> Result<Option<Vec<ObjectRef>>, AutoError> {
        let mut places = Vec::new();
        self.with_range(target, |_, _, range, _| {
            places = range.areas().to_vec();
            Ok(AutoValue::Empty)
        })?;
        if places.len() < 2 {
            return Ok(None);
        }
        if places.iter().enumerate().any(|(index, area)| places[..index].iter().any(|other| other.intersection(*area).is_some())) {
            return Err(AutoError::excel(1004, format!("{member} method of Range class failed")));
        }
        let AutoValue::Object(areas) = self.invoke_named(target, "Areas", InvokeKind::Get, &[])? else {
            return Err(geometry::type_mismatch());
        };
        let mut order: Vec<usize> = (0..places.len()).collect();
        order.sort_by_key(|index| std::cmp::Reverse((places[*index].first().row(), places[*index].first().column())));
        order.into_iter().map(|index| match self.invoke_named(&areas, "Item", InvokeKind::Get, &[AutoValue::I4(index as i32 + 1)])? {
            AutoValue::Object(area) => Ok(area),
            _ => Err(geometry::type_mismatch()),
        }).collect::<Result<_, _>>().map(Some)
    }

    /// Inserting or deleting cells of a table is a change of its rows or columns, whichever way the shape of the cells
    /// points: whole rows of the table go up for a part of their cells, and whole columns to the left for their data
    /// cells. A new row that is asked for by its direction takes the table's whole width. Any other shift would move a
    /// part of the table and is refused (Excel 16.0.20625, 25 December 2026, table-rows.tsv).
    fn table_shift(session: &HostSession, area: GridArea, shift: Option<i64>, down: bool, insert: bool) -> Result<Option<crate::TableChange>, AutoError> {
        let (first, last) = (area.first(), area.last());
        let model = session.host().model();
        let tables = model.definitions().tables();
        let Some(table) = tables.iter().find(|table| table.area.contains(first) && table.area.contains(last)) else {
            // A table goes along as a whole or not at all.
            let parted = tables.iter().filter(|table| table.area.intersection(area).is_some()).any(|table| {
                let (top, bottom) = (table.area.first(), table.area.last());
                let goes_down = (first.column()..=last.column()).contains(&top.column()) && bottom.column() <= last.column() && first.row() <= top.row();
                let goes_right = (first.row()..=last.row()).contains(&top.row()) && bottom.row() <= last.row() && first.column() <= top.column();
                let covered = area.contains(top) && area.contains(bottom);
                if insert { !if down { goes_down } else { goes_right } } else { !covered }
            });
            return if parted { Err(AutoError::excel(1004, crate::tables::says::MOVES_A_TABLE)) } else { Ok(None) };
        };
        let (top, bottom) = (table.area.first(), table.area.last());
        let cell = |row, column| CellKey::new(table.sheet, row, column).expect("a cell of the table");
        let data = (top.row() + table.header_rows, bottom.row() - table.totals_rows);
        let in_data = data.0 <= first.row() && last.row() <= data.1;
        let whole_width = (first.column(), last.column()) == (top.column(), bottom.column());
        let whole_height = (first.row(), last.row()) == (top.row(), bottom.row()) || (first.row(), last.row()) == data;
        let wide = area.column_count() >= area.row_count();
        let across = match shift {
            Some(shift) => shift == if insert { XL_SHIFT_TO_RIGHT } else { XL_SHIFT_TO_LEFT },
            None => !whole_width && !(wide && in_data),
        };
        let part = table.part.clone();
        if !across && in_data && (whole_width || shift.is_none() || !insert) {
            if !insert && model.table_is_empty(table) {
                return Err(AutoError::excel(1004, crate::tables::says::NO_DATA));
            }
            let cells = GridArea::new(cell(first.row(), top.column()), cell(last.row(), bottom.column())).expect("rows of the table");
            return Ok(Some(crate::TableChange::ShiftRow { part, cells, insert }));
        }
        let full = (first.row(), last.row()) == (top.row(), bottom.row());
        if across && !whole_width && (full || whole_height && !insert) {
            let cells = GridArea::new(cell(top.row(), first.column()), cell(bottom.row(), last.column())).expect("columns of the table");
            return Ok(Some(match insert {
                true => crate::TableChange::InsertColumn { part, cells },
                false => crate::TableChange::DeleteColumn { part, cells },
            }));
        }
        Err(AutoError::excel(1004, crate::tables::says::MOVES_A_TABLE))
    }

    /// The marked cells that `Range.Insert` puts in: those of the last Copy or Cut, while they are marked.
    fn clip_to_insert(&self, call: &Call<'_>) -> Result<Option<InsertedClip>, AutoError> {
        let runtime = self.runtime();
        let clipboard = runtime.app.clipboard.borrow();
        let Some((clip, marked)) = clipboard.as_ref().filter(|clip| !clip.was_inserted()).and_then(|clip| Some((clip, clip.marked()?))) else {
            return Ok(None);
        };
        let mut snapshots = clip.snapshots();
        let [_] = &*snapshots else {
            return Err(AutoError::not_modelled(format!("{} of cells copied from several areas", call.label()), OWNER));
        };
        // The rows of whole columns that hold nothing are not among the copied cells.
        let area = marked.area();
        let cut = clip.is_cut();
        let own = marked.workbook == self.metadata()?.workbook;
        if cut && !own {
            return Err(AutoError::not_modelled(format!("{} of cells cut in another workbook", call.label()), OWNER));
        }
        if let Some(now) = self.with_access(|access| Ok(Self::marked_now(Self::session_of(&access, call)?, clip)))? {
            snapshots = std::rc::Rc::from([now]);
        }
        Ok(Some(InsertedClip { snapshots, area, cut, own }))
    }

    /// Puts the marked cells into the room made for them. Cells that were cut leave their old place, which closes where
    /// they were moved along their own rows or columns.
    fn fill_room(&self, target: &ObjectRef, call: &Call<'_>, clip: &InsertedClip, room: GridArea, down: bool) -> Result<(), AutoError> {
        // The room pushed the cells behind it along.
        let source = if clip.own { clip.pushed(room, down)? } else { clip.area };
        if !clip.cut {
            self.mutate(target, call, |session, _| {
                self.guard_area(session, room)?;
                session.host().prepare_range_transfer(
                    &clip.snapshots[0], super::clipboard::pasted_part("Insert", clip.area, clip.snapshots[0].area(), room)?, false, false,
                    crate::PasteMode::All,
                )
                .map(|plan| SessionCommand::Command(WorkbookCommand::Paste(plan)))
                .map_err(|why| AutoError::excel(1004, format!("{} failed: {why}", call.label())))
            })?;
            if let Some(held) = self.runtime().app.clipboard.borrow_mut().as_mut() {
                held.inserted(source);
            }
            return Ok(());
        }
        let failed = |_| AutoError::excel(1004, "Insert method of Range class failed");
        // Only the part of whole rows or columns that holds something moves.
        let (rows, columns) = (whole_rows(room), whole_columns(room));
        let part = |area: GridArea, used: Option<GridArea>| {
            let last = CellKey::new(
                area.sheet(),
                if columns { used.map_or(1, |used| used.last().row()) } else { area.last().row() },
                if rows { used.map_or(1, |used| used.last().column()) } else { area.last().column() },
            );
            GridArea::new(area.first(), last.map_err(failed)?).map_err(failed)
        };
        self.mutate(target, call, |session, _| {
            self.guard_shift(session, source, false)?;
            let host = session.host();
            let used = host.used_extent(source.sheet());
            let (from, to) = (part(source, used)?, part(room, used)?);
            if rows || columns {
                return Ok(SessionCommand::Copy { from, to, cut: true });
            }
            let why = |why: String| AutoError::excel(1004, format!("{} failed: {why}", call.label()));
            let snapshot = crate::CopySnapshot::capture(host, from).map_err(|error| why(error.to_string()))?;
            host.prepare_range_transfer(&snapshot, to, true, false, crate::PasteMode::All)
                .map(|plan| SessionCommand::Command(WorkbookCommand::Paste(plan)))
                .map_err(why)
        })?;
        if rows || columns {
            let (axis, first, count) = if rows {
                (Axis::Rows, source.first().row(), source.row_count())
            } else {
                (Axis::Columns, source.first().column(), source.column_count())
            };
            self.mutate(target, call, |_, _| {
                AxisEdit::new(source.sheet(), axis, AxisChange::Delete, first, count).map(SessionCommand::EditAxis)
                    .map_err(|_| AutoError::excel(1004, "Insert method of Range class failed"))
            })?;
        } else if clip.along(room, down) {
            self.mutate(target, call, |_, _| {
                Ok(SessionCommand::Command(WorkbookCommand::ShiftCells { area: source, down, insert: false, from_after: false }))
            })?;
        }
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
    /// Whether they are of the workbook they go into.
    own: bool,
}

impl InsertedClip {
    /// The cells an Insert at `at` moves away for these (Excel 16.0.20729, real-macros-11). Copied cells fill `at` where
    /// it holds them a whole number of times; one row or one column of it takes as many as there are. Otherwise, and
    /// where they were cut, they go in once.
    fn room_at(&self, at: GridArea) -> Result<GridArea, AutoError> {
        let failed = |_| AutoError::excel(1004, "Insert method of Range class failed");
        let (rows, columns) = (whole_rows(self.area), whole_columns(self.area));
        let apart = |own: bool, other: bool, first: u32| own && (first != 1 || other);
        if !(rows && columns)
            && (apart(rows, whole_columns(at), at.first().column()) || apart(columns, whole_rows(at), at.first().row()))
        {
            return Err(AutoError::excel(1004, super::clipboard::NOT_THE_SAME_SIZE));
        }
        let own = (self.area.row_count(), self.area.column_count());
        let wanted = (if columns { MAX_ROWS } else { at.row_count() }, if rows { MAX_COLUMNS } else { at.column_count() });
        let fits = |wanted: u32, copied: u32| wanted == 1 || wanted.is_multiple_of(copied);
        let (height, width) = if !self.cut && fits(wanted.0, own.0) && fits(wanted.1, own.1) {
            (wanted.0.max(own.0), wanted.1.max(own.1))
        } else {
            own
        };
        if u64::from(height) * u64::from(width) > u64::from(MAX_ROWS) && !(height == MAX_ROWS && columns || width == MAX_COLUMNS && rows) {
            let cells = u64::from(height) * u64::from(width);
            return Err(AutoError::excel(1004, format!("Range.Insert failed: {}", crate::CopyRefusal::TooLarge { cells })));
        }
        let (top, left) = (at.first().row(), at.first().column());
        GridArea::new(at.first(), CellKey::new(at.sheet(), top + height - 1, left + width - 1).map_err(failed)?).map_err(failed)
    }

    /// The way that the cells at `at` go: whole rows down and whole columns to the right, whatever the macro says.
    fn way(&self, at: GridArea, said: Option<i64>) -> Option<i64> {
        if whole_columns(at) {
            Some(XL_SHIFT_TO_RIGHT)
        } else if whole_rows(at) {
            Some(XL_SHIFT_DOWN)
        } else {
            said
        }
    }

    /// Whether the cells move along their own columns, or their own rows.
    fn along(&self, room: GridArea, down: bool) -> bool {
        let (own, to) = (self.area, room);
        own.sheet() == to.sheet()
            && if down {
                (own.first().column(), own.last().column()) == (to.first().column(), to.last().column())
            } else {
                (own.first().row(), own.last().row()) == (to.first().row(), to.last().row())
            }
    }

    /// Where the marked cells stand once `room` was made.
    fn pushed(&self, room: GridArea, down: bool) -> Result<GridArea, AutoError> {
        let own = self.area;
        let bounds = |area: GridArea| {
            let (first, last) = (area.first(), area.last());
            let (rows, columns) = ((first.row(), last.row()), (first.column(), last.column()));
            if down { (rows, columns) } else { (columns, rows) }
        };
        let ((from, across), (to, over)) = (bounds(own), bounds(room));
        if own.sheet() != room.sheet() || from.1 < to.0 || across.1 < over.0 || over.1 < across.0 {
            return Ok(own);
        }
        let by = to.1 - to.0 + 1;
        // Copied cells that the room parts are not looked for again.
        if from.0 < to.0 || across.0 < over.0 || over.1 < across.1 {
            return if self.cut { Err(AutoError::not_modelled("Range.Insert of cut cells among themselves", OWNER)) } else { Ok(own) };
        }
        let moved = |at: CellKey| if down { CellKey::new(at.sheet(), at.row() + by, at.column()) } else { CellKey::new(at.sheet(), at.row(), at.column() + by) };
        let failed = |_| AutoError::excel(1004, "Insert method of Range class failed");
        // Whole rows and columns reach the end as before.
        let last = moved(own.last()).map_err(failed)?;
        GridArea::new(moved(own.first()).map_err(failed)?, last).map_err(failed)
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
            list => custom = self.custom_lists().get(list as usize - 2).cloned().ok_or_else(|| AutoError::excel(1004, "Sort method of Range class failed"))?,
        }
        let bad = || AutoError::excel(1004, "Application-defined or object-defined error");
        // xlGuess 0, xlYes 1, xlNo 2; xlPinYin 1, xlStroke 2; DataOption 0 or 1.
        // Excel 16.0.20625 sorts rows for xlTopToBottom (1) and columns for xlLeftToRight (2).
        // True is -1, which counts as 1 for the order and the header (Excel 16.0.20729).
        let header = number(7, 2)?.abs();
        let orientation = number(10, 1)?;
        let method = number(11, 1)?;
        let (order_a, order_b, order_c) = (number(1, 1)?.abs(), number(4, 1)?.abs(), number(6, 1)?.abs());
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
        if method != 1 {
            return refuse("by stroke count");
        }
        let case_sensitive = geometry::flag(call.arg(9), false)?;
        let mut keys = Vec::new();
        let mut texts_as_numbers = Vec::new();
        for (key, order, option) in [(0usize, 1usize, 12usize), (2, 4, 13), (5, 6, 14)] {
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
            let descending = match number(order, 1)?.abs() {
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
            texts_as_numbers.push(number(option, 0)? == 1);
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
            // A part of a table sorts the whole of it, and cells of which only some are a table's can't be sorted
            // (Excel 16.0.20729). Excel sorts a table's header in among its rows where the macro says there is none;
            // here the header stays.
            let mut table_header = false;
            for table in session.host().model().definitions().tables().iter().filter(|table| table.area.intersection(area).is_some()) {
                let failed = || AutoError::excel(1004, "Sort method of Range class failed");
                if table.area.intersection(area) != Some(area) {
                    return Err(failed());
                }
                let last = CellKey::new(area.sheet(), table.area.last().row() - table.totals_rows, table.area.last().column());
                area = last.ok().and_then(|last| GridArea::new(table.area.first(), last).ok()).ok_or_else(failed)?;
                table_header = table.header_rows > 0;
                break;
            }
            // The region a one-cell Sort widened to is written too. Protection lets a Sort through only with
            // AllowSorting and unlocked cells, or UserInterfaceOnly (ww24/b case 1, dc-l74t0).
            self.guard_edit_as(session, area.sheet(), crate::ProtectedEdit::Sort(area), || {
                AutoError::excel(1004, "Sort method of Range class failed")
            })?;
            if orientation == 2 {
                if !custom.is_empty() || case_sensitive {
                    return Err(AutoError::not_modelled("Range.Sort from left to right with a custom list or upper case", OWNER));
                }
                let mut rows = keys.iter().map(|(held, descending)| {
                    let key = self.resolve(&mut Access::Session(session, false), held)?;
                    Ok((key.areas()[0].first(), *descending))
                }).collect::<Result<Vec<_>, AutoError>>()?;
                if rows.is_empty() {
                    rows.push((area.first(), order_a == 2));
                }
                // Columns have no header: xlYes changes nothing (Excel 16.0.20729).
                let (edits, from) = crate::sort_columns::prepare(session.host(), area, &rows, false)
                    .map_err(|why| super::mutation::refused_edit(why, OWNER))?;
                return Ok(SessionCommand::EditFrom { edits, sources: vec![from] });
            }
            let header = table_header || match header {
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
                        "The sort reference is not valid. Make sure that it's within the data you want to sort, and the first Sort By box isn't the same or blank.",
                    ));
                }
                sort_keys.push(SortKey {
                    column,
                    descending: *descending,
                });
            }
            // A header alone is sorted already (Excel 16.0.20729).
            if header && area.row_count() == 1 {
                return Ok(SessionCommand::Edit { edits: Vec::new() });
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
                    texts_as_numbers: texts_as_numbers.clone(),
                    ..Default::default()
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

    let area = crate::actions::sortable_part(host, area, true, &[]);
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
