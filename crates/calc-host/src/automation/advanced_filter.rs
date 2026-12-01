//! `Range.AdvancedFilter` (dc-oxh8w.71): `xlFilterCopy` copies the list's header row and the records that meet
//! the criteria range to `CopyToRange`; `Unique` leaves out a record equal to an earlier one.
//!
//! The criteria are the database functions' (Excel documents them as the same): the criteria range's first row
//! names list columns, each row below it is one alternative, a record matching when it meets every condition of
//! any row. A record is judged by calling DCOUNTA over the header and that record, through the same catalogue
//! call a worksheet function takes, so there is one criterion evaluator. `xlFilterInPlace` (hiding rows with no
//! AutoFilter) is a typed refusal owned by dc-hduqd; the header cells of `CopyToRange` choose the copied columns.
use super::*;
use crate::{HostState, SessionCommand};

const XL_FILTER_IN_PLACE: i64 = 1;
const XL_FILTER_COPY: i64 = 2;
/// Owner of the in-place filter and the column-selecting copy.
const REMAINDER: &str = "dc-hduqd";

fn error_1004() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

impl WorkbookAutomation {
    pub(super) fn register_advanced_filter(handlers: &mut Handlers<Self>) {
        handlers.on(
            "Range",
            "AdvancedFilter",
            InvokeKind::Method,
            Self::range_advanced_filter,
        );
    }

    fn range_advanced_filter(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 4 {
            return Err(geometry::bad_count());
        }
        let action = geometry::integer(call.arg(0))?;
        if action != XL_FILTER_IN_PLACE && action != XL_FILTER_COPY {
            return Err(error_1004());
        }
        let unique = match call.arg(3) {
            AutoValue::Missing | AutoValue::Empty => false,
            AutoValue::Bool(value) => *value,
            _ => return Err(geometry::type_mismatch()),
        };
        let held_of = |index: usize| -> Result<Option<calc_func::StoredReference>, AutoError> {
            match call.arg(index) {
                AutoValue::Missing | AutoValue::Empty => Ok(None),
                AutoValue::Object(ObjectRef {
                    key:
                        ObjectKey::Range(held)
                        | ObjectKey::RangeView {
                            reference: held, ..
                        },
                    ..
                }) => {
                    if !self.owns_range(held) {
                        return Err(AutoError::not_modelled(
                            "Range.AdvancedFilter across workbooks",
                            REMAINDER,
                        ));
                    }
                    Ok(Some(held.clone()))
                }
                _ => Err(geometry::type_mismatch()),
            }
        };
        let criteria = held_of(1)?;
        let copy_to = held_of(2)?;
        // In place, a CopyToRange is not read (ww24 e/ gives no answer for one; Excel's own dialog disables it).
        let copy_to = if action == XL_FILTER_IN_PLACE {
            None
        } else {
            Some(copy_to.ok_or_else(error_1004)?)
        };
        if action == XL_FILTER_IN_PLACE && unique {
            return Err(AutoError::not_modelled(
                "Range.AdvancedFilter xlFilterInPlace with Unique (no Excel answer)",
                REMAINDER,
            ));
        }
        let in_place_rows: std::cell::RefCell<
            Option<(SheetId, usize, std::collections::BTreeSet<u32>)>,
        > = Default::default();
        // The list is only read; the output block is what is written.
        let unchanged = std::cell::Cell::new(false);
        let written = self.mutate(target, call, |session, list| {
            let list = list.ok_or_else(geometry::type_mismatch)?;
            if list.area_count() != 1 {
                return Err(AutoError::not_modelled(
                    format!("{} multi-area write", call.label()),
                    "dc-1nbp.6",
                ));
            }
            let mut access = Access::Session(session, false);
            let list_area = list.areas()[0];
            let criteria = match &criteria {
                Some(held) => {
                    let resolved = self.resolve(&mut access, held)?;
                    if resolved.area_count() != 1 {
                        return Err(error_1004());
                    }
                    Some(resolved.areas()[0])
                }
                None => None,
            };
            let destination = match &copy_to {
                Some(held) => {
                    let resolved = self.resolve(&mut access, held)?;
                    if resolved.area_count() != 1 {
                        return Err(error_1004());
                    }
                    Some(resolved.areas()[0])
                }
                None => None,
            };
            if list_area.row_count() < 1 {
                return Err(error_1004());
            }
            let rows = list_area.row_count();
            let columns = list_area.column_count();
            let host = session.host();
            let cells = |area: GridArea| -> Result<Vec<CalcValue>, AutoError> {
                let value = read_session(session, area, false)?;
                Ok(match value.as_array() {
                    Some(array) => array.iter_row_major().cloned().collect(),
                    None => vec![value],
                })
            };
            let all = cells(list_area)?;
            let header: Vec<CalcValue> = all[..columns as usize].to_vec();
            let header_label = |v: &CalcValue| -> Option<String> {
                match v.core_ref() {
                    CoreRef::Text(t) => Some(t.to_string_lossy()),
                    CoreRef::Number(n) => Some(n.to_string()),
                    CoreRef::Logical(true) => Some("TRUE".into()),
                    CoreRef::Logical(false) => Some("FALSE".into()),
                    _ => None,
                }
            };
            // The header cells of CopyToRange choose and order the copied columns (Excel ww21, ww22); a lone blank
            // cell takes every column. A label the list lacks is 1004.
            let selected: Vec<usize> = match destination {
                None => (0..columns as usize).collect(),
                Some(destination) => {
                    let label_row = GridArea::new(
                        destination.first(),
                        CellKey::new(
                            destination.sheet(),
                            destination.first().row(),
                            destination.last().column(),
                        )
                        .map_err(|_| error_1004())?,
                    )
                    .map_err(|_| error_1004())?;
                    let labels = cells(label_row)?;
                    if labels.len() == 1
                        && matches!(labels[0].core_ref(), CoreRef::Empty | CoreRef::Missing)
                    {
                        (0..columns as usize).collect()
                    } else {
                        labels
                            .iter()
                            .map(|label| {
                                let Some(wanted) = header_label(label) else {
                                    // ww24 h: a blank cell among several CopyTo header cells.
                                    return Err(AutoError::excel(
                                        1004,
                                        "The extract range has a missing or invalid field name",
                                    ));
                                };
                                header
                                    .iter()
                                    .position(|h| {
                                        header_label(h).is_some_and(|name| {
                                            calc_value::workbook_names_equal(&name, &wanted)
                                        })
                                    })
                                    .ok_or_else(error_1004)
                            })
                            .collect::<Result<_, _>>()?
                    }
                }
            };
            let mut kept: Vec<usize> = Vec::new();
            let environment = host.entry_environment();
            let numeric = host.recalc_context().numeric;
            // A criteria range of labels only sets no condition; DCOUNTA needs a row below the labels.
            let criteria_values = criteria
                .filter(|area| area.row_count() >= 2)
                .map(|area| CalcValue::reference(ReferenceLike::area(area)));
            // Reject unknown or blank (computed) criteria headers instead of letting DCOUNTA
            // collapse them to Condition::Fixed and silently drop all rows (dc-y7tqj).
            if let Some(crit_area) = criteria.filter(|area| area.row_count() >= 2) {
                let crit_cells = cells(crit_area)?;
                let crit_cols = crit_area.column_count() as usize;
                let crit_rows = crit_area.row_count() as usize;
                let list_headers: Vec<Option<String>> = header.iter().map(header_label).collect();
                for c in 0..crit_cols {
                    let has_condition = (1..crit_rows).any(|r| {
                        !matches!(
                            crit_cells[r * crit_cols + c].core_ref(),
                            CoreRef::Empty | CoreRef::Missing
                        )
                    });
                    let crit_header = header_label(&crit_cells[c]);
                    let known = crit_header.as_deref().is_some_and(|ch| {
                        list_headers
                            .iter()
                            .flatten()
                            .any(|lh| calc_value::workbook_names_equal(lh, ch))
                    });
                    if (has_condition && !known) || (crit_header.is_some() && !known) {
                        return Err(AutoError::not_modelled(
                            "Range.AdvancedFilter computed or unknown criteria header",
                            REMAINDER,
                        ));
                    }
                }
            }
            for record in 1..rows as usize {
                let row = &all[record * columns as usize..(record + 1) * columns as usize];
                let matches = match &criteria_values {
                    None => true,
                    Some(criteria) => {
                        let database: Vec<CalcValue> =
                            header.iter().chain(row.iter()).cloned().collect();
                        let database = calc_value::CalcArray::new(
                            calc_value::ArrayShape {
                                rows: 2,
                                cols: columns as usize,
                            },
                            database,
                        )
                        .map(CalcValue::array)
                        .ok_or_else(error_1004)?;
                        let mut reader = SessionCells(session, false);
                        let mut services =
                            calc_func::EvalServices::with_cells(&numeric, &mut reader)
                                .with_environment(&environment);
                        let counted = worksheet_function::catalogue_call(
                            "DCOUNTA",
                            &[database, CalcValue::missing(), criteria.clone()],
                            &mut services,
                        )?;
                        match counted.core_ref() {
                            CoreRef::Number(n) => n >= 1.0,
                            // A criteria label the list lacks, or an error in the criteria: not guessed.
                            _ => {
                                return Err(AutoError::not_modelled(
                                    format!(
                                        "Range.AdvancedFilter criteria the list cannot meet: {:?}",
                                        counted.core_ref()
                                    ),
                                    REMAINDER,
                                ));
                            }
                        }
                    }
                };
                if matches {
                    kept.push(record);
                }
            }
            if unique {
                let key = |record: usize| -> Vec<String> {
                    // ww24: Unique compares only the copied columns.
                    selected
                        .iter()
                        .map(|&column| &all[record * columns as usize + column])
                        .map(|v| match v.core_ref() {
                            CoreRef::Text(t) => format!("t{}", t.to_string_lossy().to_lowercase()),
                            CoreRef::Number(n) => format!("n{}", n.to_bits()),
                            CoreRef::Logical(b) => format!("b{b}"),
                            CoreRef::Empty | CoreRef::Missing => "e".into(),
                            other => format!("{other:?}"),
                        })
                        .collect()
                };
                let mut seen = std::collections::HashSet::new();
                kept.retain(|record| seen.insert(key(*record)));
            }
            let Some(destination) = destination else {
                return self.in_place_edits(session, list_area, &kept, &in_place_rows, &unchanged);
            };
            let out_rows = kept.len() as u32 + 1;
            let out_columns = selected.len() as u32;
            let end_row = destination.first().row() + out_rows - 1;
            let end_column = destination.first().column() + out_columns - 1;
            if end_row > calc_value::MAX_ROWS || end_column > calc_value::MAX_COLUMNS {
                return Err(error_1004());
            }
            let output = GridArea::new(
                destination.first(),
                CellKey::new(destination.sheet(), end_row, end_column).map_err(|_| error_1004())?,
            )
            .map_err(|_| error_1004())?;
            self.guard_area(session, output)?;
            // Excel ww22: the extract clears whatever stands below it in its columns.
            let mut below_edit = None;
            if end_row < calc_value::MAX_ROWS {
                let below = GridArea::new(
                    CellKey::new(
                        destination.sheet(),
                        end_row + 1,
                        destination.first().column(),
                    )
                    .map_err(|_| error_1004())?,
                    CellKey::new(destination.sheet(), calc_value::MAX_ROWS, end_column)
                        .map_err(|_| error_1004())?,
                )
                .map_err(|_| error_1004())?;
                if host
                    .model()
                    .cells(below)
                    .is_some_and(|mut cells| cells.next().is_some())
                {
                    self.guard_area(session, below)?;
                    below_edit = Some(crate::CellEdit::Clear { area: below });
                }
            }
            let cell_edit =
                |at: CellKey, value: &CalcValue| -> Result<crate::CellEdit, AutoError> {
                    Ok(match value.core_ref() {
                        CoreRef::Empty | CoreRef::Missing => crate::CellEdit::Clear {
                            area: GridArea::cell(at),
                        },
                        CoreRef::Number(v) => crate::CellEdit::Set {
                            at,
                            input: calc_doc_model::CellInput::Number(
                                calc_doc_model::FiniteNumber::new(v)
                                    .ok_or_else(geometry::type_mismatch)?,
                            ),
                        },
                        CoreRef::Text(v) => crate::CellEdit::Set {
                            at,
                            input: calc_doc_model::CellInput::Text(
                                calc_doc_model::CellText::new(v.clone()).ok_or_else(|| {
                                    AutoError::not_modelled(
                                        "Range.AdvancedFilter text exceeds cell text limit",
                                        REMAINDER,
                                    )
                                })?,
                            ),
                        },
                        CoreRef::Logical(v) => crate::CellEdit::Set {
                            at,
                            input: calc_doc_model::CellInput::Logical(v),
                        },
                        CoreRef::Error(v) => crate::CellEdit::Set {
                            at,
                            input: calc_doc_model::CellInput::Error(v),
                        },
                        _ => return Err(geometry::type_mismatch()),
                    })
                };
            let sheet = destination.sheet();
            let first_row = destination.first().row();
            let first_col = destination.first().column();
            let mut edits = Vec::with_capacity((out_rows * out_columns) as usize + 1);
            edits.extend(below_edit);
            for (c, source) in selected.iter().enumerate() {
                let at = CellKey::new(sheet, first_row, first_col + c as u32)
                    .map_err(|_| error_1004())?;
                edits.push(cell_edit(at, &header[*source])?);
            }
            for (r, record) in kept.iter().enumerate() {
                for (c, source) in selected.iter().enumerate() {
                    let value = &all[record * columns as usize + source];
                    let at = CellKey::new(sheet, first_row + 1 + r as u32, first_col + c as u32)
                        .map_err(|_| error_1004())?;
                    edits.push(cell_edit(at, value)?);
                }
            }
            Ok(crate::SessionCommand::Edit { edits })
        });
        // An in-place filter that changes no row (every record meets the criteria, none was hidden) has no command to run.
        match written {
            Err(_) if unchanged.get() => {}
            other => {
                other?;
            }
        }
        if let Some(held) = in_place_rows.into_inner() {
            self.with_book_state(|state| state.in_place.insert(held.0, (held.1, held.2)));
        }
        Ok(AutoValue::Bool(true))
    }

    /// `xlFilterInPlace`: hides the list's records that missed the criteria (never the header row) and shows the ones an
    /// earlier in-place filter hid; the rows are remembered for FilterMode and ShowAllData (ww24 e/).
    fn in_place_edits(
        &self,
        session: &HostSession,
        list: GridArea,
        kept: &[usize],
        remember: &std::cell::RefCell<Option<(SheetId, usize, std::collections::BTreeSet<u32>)>>,
        unchanged: &std::cell::Cell<bool>,
    ) -> Result<SessionCommand, AutoError> {
        let sheet = list.sheet();
        self.guard_area(session, list)?;
        let kept: std::collections::BTreeSet<usize> = kept.iter().copied().collect();
        let first = list.first().row();
        let hide: std::collections::BTreeSet<u32> = (1..list.row_count() as usize)
            .filter(|record| !kept.contains(record))
            .map(|record| first + record as u32)
            .collect();
        let earlier = self
            .in_place_rows(session.host(), sheet)
            .unwrap_or_default();
        let edits = Self::row_visibility_edits(
            session.host(),
            sheet,
            hide.iter().copied().collect(),
            &earlier,
        );
        *remember.borrow_mut() = Some((sheet, Self::axis_edit_count(session.host(), sheet), hide));
        if edits.is_empty() {
            unchanged.set(true);
            return Err(error_1004());
        }
        Ok(SessionCommand::Edit { edits })
    }

    /// Edits that hide the rows in `hide` and show those of `earlier` not in it, leaving rows already so as they are.
    pub(super) fn row_visibility_edits(
        host: &HostState,
        sheet: SheetId,
        hide: Vec<u32>,
        earlier: &std::collections::BTreeSet<u32>,
    ) -> Vec<crate::CellEdit> {
        let layouts = host.model().definitions().axis_layouts();
        let mut edits = Vec::new();
        let rows = hide.iter().map(|row| (*row, true)).chain(
            earlier
                .iter()
                .filter(|r| !hide.contains(r))
                .map(|row| (*row, false)),
        );
        for (row, hidden) in rows {
            let format = layouts.get(sheet, calc_doc_model::Axis::Rows, row);
            if format.hidden() != hidden {
                if let Some(edit) = crate::AxisFormatEdit::new(
                    sheet,
                    calc_doc_model::Axis::Rows,
                    row,
                    format.with_hidden(hidden),
                ) {
                    edits.push(crate::CellEdit::AxisFormat(edit));
                }
            }
        }
        edits
    }

    fn axis_edit_count(host: &HostState, sheet: SheetId) -> usize {
        host.axis_edits
            .iter()
            .filter(|edit| edit.sheet() == sheet)
            .count()
    }

    /// The rows an in-place advanced filter hid on `sheet`, while no row has been inserted or deleted there since.
    pub(super) fn in_place_rows(
        &self,
        host: &HostState,
        sheet: SheetId,
    ) -> Option<std::collections::BTreeSet<u32>> {
        let (edits, rows) = self.with_book_state(|state| state.in_place.get(&sheet).cloned())?;
        (edits == Self::axis_edit_count(host, sheet)).then_some(rows)
    }
}
