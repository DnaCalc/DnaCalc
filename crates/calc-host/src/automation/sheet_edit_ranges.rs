//! `Worksheet.Protection.AllowEditRanges` (dc-3zb90): the ranges of a protected sheet that people may change, with or without
//! a password, as Review > Allow Edit Ranges makes them (`crate::edit_ranges`). A range goes by its title. Which Windows
//! users need no password is kept from the file and not told.
use super::report::report;
use super::*;
use crate::{EditRangeTo, RangePassword};
use InvokeKind::{Get, Method, Put, Putref};
use calc_doc::EditRange;
use calc_object_model::{BookPart, ReportItem};

const OWNER: &str = "dc-3zb90";

fn refused() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// An optional password; an empty one is none.
fn password(call: &Call<'_>, at: usize) -> Result<Option<String>, AutoError> {
    if call.args.len() > at + 1 {
        return Err(geometry::bad_count());
    }
    match call.arg(at) {
        AutoValue::Missing | AutoValue::Empty => Ok(None),
        given => given.as_text().ok_or_else(geometry::type_mismatch).map(|text| Some(text).filter(|text| !text.is_empty())),
    }
}

impl WorkbookAutomation {
    pub(super) fn register_sheet_edit_ranges(handlers: &mut Handlers<Self>) {
        handlers.on("Protection", "AllowEditRanges", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            m.with_target(t, |_, _| Ok(report(workbook, sheet, "AllowEditRanges", ReportItem::EditRanges)))
        });
        handlers.on("AllowEditRanges", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |session, sheet, _| Ok(AutoValue::I4(session.host().edit_ranges(sheet).len() as i32)))
        });
        for member in ["Item", "_Default"] {
            handlers.on("AllowEditRanges", member, Get, |m, t, c| {
                let [wanted] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let (workbook, _, _) = Self::report_key(t)?;
                m.read_host(t, |session, sheet, _| {
                    let ranges = session.host().edit_ranges(sheet);
                    let found = match wanted {
                        AutoValue::Text(title) => {
                            let title = title.to_string_lossy();
                            ranges.iter().find(|range| same(&range.name, &title))
                        }
                        index => usize::try_from(geometry::integer(index)? - 1).ok().and_then(|at| ranges.get(at)),
                    };
                    let range = found.ok_or_else(refused)?;
                    Ok(report(workbook, sheet, "AllowEditRange", ReportItem::EditRange(range.name.clone())))
                })
            });
        }
        // Add(Title, Range, [Password]).
        handlers.on("AllowEditRanges", "Add", Method, |m, t, c| {
            let [title, AutoValue::Object(range), ..] = c.args.as_slice() else { return Err(geometry::type_mismatch()) };
            let name = title.as_text().ok_or_else(geometry::type_mismatch)?;
            let password = password(c, 2)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let areas = m.areas_given(range, sheet)?;
            m.set_edit_range(t, None, Some(EditRangeTo { name: name.clone(), areas, password: RangePassword::Set(password) }))?;
            Ok(report(workbook, sheet, "AllowEditRange", ReportItem::EditRange(name)))
        });
        handlers.on("AllowEditRange", "Title", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::text(&m.edit_range_of(t)?.name))
        });
        handlers.on("AllowEditRange", "Title", Put, |m, t, c| {
            let [title] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let title = title.as_text().ok_or_else(geometry::type_mismatch)?;
            let held = m.edit_range_of(t)?;
            m.set_edit_range(t, Some(&held.name), Some(EditRangeTo { name: title.clone(), areas: held.areas, password: RangePassword::Kept }))?;
            // The macro's object goes on being this range.
            let (workbook, sheet, _) = Self::report_key(t)?;
            m.runtime().app.retitled_ranges.borrow_mut().push(((workbook, sheet, held.name), title));
            Ok(AutoValue::Empty)
        });
        handlers.on("AllowEditRange", "Range", Get, |m, t, c| {
            no_args(c)?;
            let held = m.edit_range_of(t)?;
            let areas = ReferenceLike::from_areas(held.areas).map_err(|_| refused())?;
            m.with_target(t, |access, _| m.acquire(access, &areas, RangeAxis::Cells))
        });
        handlers.on("AllowEditRange", "Range", Putref, |m, t, c| {
            let [AutoValue::Object(range)] = c.args.as_slice() else { return Err(geometry::type_mismatch()) };
            let areas = m.areas_given(range, Self::report_key(t)?.1)?;
            let held = m.edit_range_of(t)?;
            m.set_edit_range(t, Some(&held.name), Some(EditRangeTo { name: held.name.clone(), areas, password: RangePassword::Kept }))
        });
        handlers.on("AllowEditRange", "ChangePassword", Method, |m, t, c| {
            let password = password(c, 0)?;
            let held = m.edit_range_of(t)?;
            m.set_edit_range(t, Some(&held.name), Some(EditRangeTo { name: held.name.clone(), areas: held.areas, password: RangePassword::Set(password) }))
        });
        handlers.on("AllowEditRange", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let held = m.edit_range_of(t)?;
            m.set_edit_range(t, Some(&held.name), None)
        });
        // Opens the range until the sheet is protected again.
        handlers.on("AllowEditRange", "Unprotect", Method, |m, t, c| {
            let password = password(c, 0)?;
            let held = m.edit_range_of(t)?;
            if held.password.is_empty() {
                return Ok(AutoValue::Empty);
            }
            let password = password.ok_or_else(|| AutoError::not_modelled("The password prompt of a range that people may change", OWNER))?;
            let (_, sheet, _) = Self::report_key(t)?;
            m.with_write(|session| {
                session.unlock_range(sheet, &held.name, &password).map_err(|reason| {
                    // On an open sheet Excel says only that it failed.
                    if session.host().sheet_protection(sheet).is_some() { super::protection::protection_refusal(reason) } else { refused() }
                })?;
                Ok(AutoValue::Empty)
            })
        });
        handlers.on("AllowEditRange", "Users", Get, |m, t, c| {
            no_args(c)?;
            if m.edit_range_of(t)?.security.is_some() {
                return Err(AutoError::not_modelled("The Windows users of a range that people may change", OWNER));
            }
            let (workbook, _, _) = Self::report_key(t)?;
            let part = BookPart::Nothing("UserAccessList");
            Ok(AutoValue::Object(object("UserAccessList", ObjectKey::BookPart { workbook, part })))
        });
        handlers.on("UserAccessList", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, _| Ok(AutoValue::I4(0)))
        });
        handlers.on("UserAccessList", "DeleteAll", Method, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, _| Ok(AutoValue::Empty))
        });
    }

    /// The cells of `range` on `sheet`: Excel takes the address of a range of another sheet too.
    fn areas_given(&self, range: &ObjectRef, sheet: SheetId) -> Result<Vec<GridArea>, AutoError> {
        let mut areas = Vec::new();
        self.with_range(range, |_, _, range, _| {
            let here = |at: CellKey| CellKey::new(sheet, at.row(), at.column()).map_err(|_| refused());
            areas = range.areas().iter().map(|area| GridArea::new(here(area.first())?, here(area.last())?).map_err(|_| refused())).collect::<Result<_, _>>()?;
            Ok(AutoValue::Empty)
        })?;
        Ok(areas)
    }

    /// The range as it is now, under a title it was given since as well.
    fn edit_range_of(&self, target: &ObjectRef) -> Result<EditRange, AutoError> {
        let (workbook, sheet, item) = Self::report_key(target)?;
        let ReportItem::EditRange(mut title) = item else { return Err(geometry::type_mismatch()) };
        for ((book, on, before), now) in self.runtime().app.retitled_ranges.borrow().iter() {
            if (*book, *on) == (workbook, sheet) && same(before, &title) {
                title.clone_from(now);
            }
        }
        self.read_host(target, |session, sheet, _| {
            session.host().edit_ranges(sheet).into_iter().find(|range| same(&range.name, &title)).ok_or_else(refused)
        })
    }

    fn set_edit_range(&self, target: &ObjectRef, was: Option<&str>, to: Option<EditRangeTo>) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            session.change_edit_range(sheet, was, to.clone()).map_err(|_| refused())?;
            Ok(AutoValue::Empty)
        })
    }
}
