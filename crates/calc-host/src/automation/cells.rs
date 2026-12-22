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
        handlers.on(
            "Range",
            "AutoFill",
            InvokeKind::Method,
            Self::range_auto_fill,
        );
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

    /// AutoFill includes the source in Destination. The fill plan takes only the extension.
    fn range_auto_fill(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        if !matches!(
            call.arg(1),
            AutoValue::Missing
                | AutoValue::I2(0)
                | AutoValue::I4(0)
                | AutoValue::R4(0.0)
                | AutoValue::R8(0.0)
        ) {
            return Err(AutoError::not_modelled("Range.AutoFill Type", super::OWNER));
        }
        let AutoValue::Object(destination) = call.arg(0) else {
            return Err(geometry::type_mismatch());
        };
        let (ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, .. }) = &destination.key
        else {
            return Err(geometry::type_mismatch());
        };
        self.mutate(target, call, |session, source| {
            let source = source.ok_or_else(geometry::type_mismatch)?;
            let destination = self.resolve(&mut Access::Session(session, false), held)?;
            let layout = || {
                AutoError::not_modelled("Range.AutoFill destination layout", super::OWNER)
            };
            let ([source], [destination]) = (source.areas(), destination.areas()) else {
                return Err(layout());
            };
            if source.first() != destination.first() {
                return Err(layout());
            }
            let a = source.last();
            let b = destination.last();
            let (row, column, down) = if a.row() < b.row() && a.column() == b.column() {
                (a.row() + 1, source.first().column(), true)
            } else if a.column() < b.column() && a.row() == b.row() {
                (source.first().row(), a.column() + 1, false)
            } else {
                return Err(layout());
            };
            let first =
                CellKey::new(source.sheet(), row, column).expect("first cell of the extension");
            let extension = GridArea::new(first, b).expect("extension inside the destination");
            self.guard_area(session, extension)?;
            let plan =
                crate::prepare_fill_handle(session.host(), *source, extension, down, false, &[])
                    .map_err(|why| {
                        AutoError::not_modelled(format!("Range.AutoFill: {why}"), super::OWNER)
                    })?;
            Ok(SessionCommand::Command(WorkbookCommand::Paste(plan)))
        })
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
            self.guard_area(
                session,
                Self::written_area(range.areas()[0], to.areas()[0], false),
            )?;
            if cut {
                self.guard_locked(session, &range)?;
            }
            Ok(SessionCommand::Copy {
                from: range.areas()[0],
                to: to.areas()[0],
                cut,
            })
        })?;
        Ok(AutoValue::Bool(true))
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
        let guard = |session: &HostSession, area: GridArea| self.guard_shift(session, area, insert);
        self.mutate_range_guarded(target, call, super::OWNER, guard, |_, range| {
            let area = range.areas()[0];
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
            Ok(SessionCommand::Command(WorkbookCommand::ShiftCells {
                area,
                down,
                insert,
                from_after,
            }))
        })?;
        Ok(AutoValue::Bool(true))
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
        match number(8, 1)? {
            1 => {}
            invalid if invalid < 1 => {
                return Err(AutoError::excel(1004, "Sort method of Range class failed"));
            }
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
        if keys.is_empty() {
            return refuse("without Key1");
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
            Ok(SessionCommand::Command(WorkbookCommand::SortRowsWithOptions {
                area,
                keys: sort_keys,
                header,
                revision: session.host().revision().get(),
                options: SortOptions {
                    case_sensitive,
                    custom_orders: Vec::new(),
                },
            }))
        })?;
        Ok(AutoValue::Bool(true))
    }
}

/// The Range.Sort xlGuess cases measured in Excel 16.0.20625 use the whole range.
fn guess_sort_header(host: &crate::HostState, area: GridArea) -> Result<bool, AutoError> {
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
