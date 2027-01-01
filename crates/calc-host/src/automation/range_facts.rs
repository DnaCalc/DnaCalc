//! What a Range tells about its cells beside their values: `CurrentRegion`, `HasFormula`, `SpecialCells`, the cells a
//! formula reads, where the range stands on the sheet, its name (dc-jiaqa). Each member answers from the rule the rest
//! of the program uses: Go To Special, the trace arrows, the geometry of the grid.
use super::*;
use crate::{HostState, SpecialKind, SpecialLimits, SpecialRefusal, ValueKinds};
use std::collections::BTreeSet;

pub(super) const RANGES: &str = "dc-jiaqa";
/// The most cells one blank or difference search compares one by one: a whole column with a value at its end.
const SEARCHED_CELLS: u64 = 4_000_000;

pub(super) fn failed(class: &str, member: &str) -> AutoError {
    AutoError::excel(1004, format!("{member} method of {class} class failed"))
}

pub(super) fn cannot_get(class: &str, member: &str) -> AutoError {
    AutoError::excel(1004, format!("Unable to get the {member} property of the {class} class"))
}

pub(super) fn no_cells() -> AutoError {
    AutoError::excel(1004, "No cells were found.")
}

fn union_of(areas: Vec<GridArea>) -> Result<ReferenceLike, AutoError> {
    ReferenceLike::from_areas(areas).map_err(|_| no_cells())
}

/// The areas without the cells an earlier one already has.
fn disjoint(areas: impl IntoIterator<Item = GridArea>) -> Vec<GridArea> {
    let mut result: Vec<GridArea> = Vec::new();
    for area in areas {
        let mut added = vec![area];
        for prior in &result {
            added = added.into_iter().flat_map(|area| area.subtract(*prior)).collect();
        }
        result.extend(added);
    }
    result
}

impl WorkbookAutomation {
    pub(super) fn register_range_facts(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        handlers.on("Range", "CurrentRegion", Get, |m, t, c| {
            m.found_range(t, c, |model, session, range| {
                let at = range.areas()[0].first();
                model.guard_edit_as(session, at.sheet(), crate::ProtectedEdit::Sheet, super::protection::protected_command)?;
                Ok(ReferenceLike::area(crate::filter::current_region_of(session.host(), at)))
            })
        });
        handlers.on("Range", "CurrentArray", Get, |m, t, c| {
            m.found_range(t, c, |_, session, range| {
                crate::current_array(session.host(), range.areas()[0].first()).map(ReferenceLike::area).ok_or_else(no_cells)
            })
        });
        handlers.on("Range", "SpillParent", Get, |m, t, c| {
            m.found_range(t, c, |_, session, range| {
                let at = range.areas()[0].first();
                let owner = session.host().spill_owner(at).or_else(|| session.host().spill_area(at).map(|_| at));
                owner.map(ReferenceLike::cell).ok_or_else(no_cells)
            })
        });
        handlers.on("Range", "SpillingToRange", Get, |m, t, c| {
            m.found_range(t, c, |_, session, range| {
                session.host().spill_area(range.areas()[0].first()).map(ReferenceLike::area).ok_or_else(no_cells)
            })
        });
        handlers.on("Range", "HasFormula", Get, |m, t, c| m.share_of_cells(t, c, formula_cells));
        handlers.on("Range", "HasArray", Get, |m, t, c| m.share_of_cells(t, c, array_cells));
        handlers.on("Range", "HasSpill", Get, |m, t, c| m.share_of_cells(t, c, spill_cells));
        handlers.on("Range", "CountLarge", Get, |m, t, c| {
            m.with_range(t, |_, _, range, axis| {
                no_args(c)?;
                // VBA has it as a LongLong; a Double holds every count a sheet can give.
                let count = geometry::count(range, axis);
                Ok(i32::try_from(count).map_or(AutoValue::R8(count as f64), AutoValue::I4))
            })
        });
        handlers.on("Range", "AddressLocal", Get, Self::range_address);
        handlers.on("Range", "Next", Get, |m, t, c| m.beside(t, c, true));
        handlers.on("Range", "Previous", Get, |m, t, c| m.beside(t, c, false));
        handlers.on("Range", "SpecialCells", Method, Self::range_special_cells);
        handlers.on("Range", "RowDifferences", Method, |m, t, c| m.differences(t, c, SpecialKind::RowDifferences));
        handlers.on("Range", "ColumnDifferences", Method, |m, t, c| m.differences(t, c, SpecialKind::ColumnDifferences));
        for (member, reads, all) in [
            ("DirectPrecedents", true, false),
            ("Precedents", true, true),
            ("DirectDependents", false, false),
            ("Dependents", false, true),
        ] {
            let handler: calc_object_model::Handler<Self> = match (reads, all) {
                (true, false) => |m, t, c| m.traced(t, c, true, false),
                (true, true) => |m, t, c| m.traced(t, c, true, true),
                (false, false) => |m, t, c| m.traced(t, c, false, false),
                (false, true) => |m, t, c| m.traced(t, c, false, true),
            };
            handlers.on("Range", member, Get, handler);
        }
        handlers.on("Range", "Left", Get, |m, t, c| m.place(t, c, 0));
        handlers.on("Range", "Top", Get, |m, t, c| m.place(t, c, 1));
        handlers.on("Range", "Width", Get, |m, t, c| m.place(t, c, 2));
        handlers.on("Range", "Height", Get, |m, t, c| m.place(t, c, 3));
        handlers.on("Range", "Name", Get, Self::range_name);
        handlers.on("Range", "Name", Put, Self::put_range_name);
        handlers.on("Range", "AllowEdit", Get, |m, t, c| {
            no_args(c)?;
            m.with_range(t, |access, _, range, _| {
                let session = Self::session_of(access, c)?;
                let free = range.areas().iter().try_fold(true, |free, area| {
                    let edit = crate::ProtectedEdit::Cells(std::slice::from_ref(area));
                    let refused = session.host().protection_refuses_for(area.sheet(), crate::Editor::Person, edit)
                        .map_err(|why| AutoError::not_modelled(why, RANGES))?;
                    Ok(free && !refused)
                })?;
                Ok(AutoValue::Bool(free))
            })
        });
    }

    /// The session of a call that has one: a worksheet function has only the values it was given.
    pub(super) fn session_of<'a>(access: &'a Access<'_>, call: &Call<'_>) -> Result<&'a HostSession, AutoError> {
        match access {
            Access::Session(session, _) => Ok(session),
            Access::Invocation(_) => {
                Err(AutoError::not_modelled(format!("{} inside a worksheet function", call.label()), RANGES))
            }
        }
    }

    /// A Range member without arguments that answers another range.
    pub(super) fn found_range(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        find: impl Fn(&Self, &HostSession, &ReferenceLike) -> Result<ReferenceLike, AutoError>,
    ) -> Reply {
        no_args(call)?;
        self.find_range(target, call, find)
    }

    fn find_range(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        find: impl Fn(&Self, &HostSession, &ReferenceLike) -> Result<ReferenceLike, AutoError>,
    ) -> Reply {
        self.with_range(target, |access, _, range, _| {
            let found = find(self, Self::session_of(access, call)?, range)?;
            self.acquire(access, &found, RangeAxis::Cells)
        })
    }

    /// True when every cell of the range is counted by `count`, False when none is, Null for a mixture.
    fn share_of_cells(&self, target: &ObjectRef, call: &Call<'_>, count: fn(&HostState, GridArea) -> u64) -> Reply {
        no_args(call)?;
        self.with_range(target, |access, _, range, _| {
            let host = Self::session_of(access, call)?.host();
            let all: u64 = range.areas().iter().map(|area| area.cell_count()).sum();
            let counted: u64 = range.areas().iter().map(|area| count(host, *area)).sum();
            Ok(match counted {
                0 => AutoValue::Bool(false),
                some if some >= all => AutoValue::Bool(true),
                _ => AutoValue::Null,
            })
        })
    }

    /// The cell Tab goes to, or Shift+Tab.
    fn beside(&self, target: &ObjectRef, call: &Call<'_>, next: bool) -> Reply {
        self.found_range(target, call, |_, _, range| {
            let at = range.areas()[0].first();
            let column = if next { at.column() + 1 } else { at.column() - 1 };
            CellKey::new(at.sheet(), at.row(), column)
                .map(ReferenceLike::cell)
                .map_err(|_| AutoError::excel(1004, "Application-defined or object-defined error"))
        })
    }

    /// Go To Special's search for a macro.
    pub(super) fn special_areas(
        session: &HostSession,
        areas: &[GridArea],
        at: CellKey,
        kind: SpecialKind,
    ) -> Result<Vec<GridArea>, AutoError> {
        let limits = SpecialLimits::<()> { areas: 1_048_576, cells: SEARCHED_CELLS, meter: &mut |_| Ok(()) };
        crate::special_cells(session.host(), areas, at, kind, limits).map_err(|why| match why {
            SpecialRefusal::None => no_cells(),
            SpecialRefusal::TooMany | SpecialRefusal::TooLarge => {
                AutoError::not_modelled("SpecialCells of more than 4,000,000 cells", RANGES)
            }
            SpecialRefusal::Unavailable(what) => AutoError::not_modelled(what, RANGES),
            SpecialRefusal::Failed(why) => AutoError::not_modelled(format!("SpecialCells: {why}"), RANGES),
            SpecialRefusal::Stopped(()) => unreachable!("the meter never stops"),
        })
    }

    /// `Range.SpecialCells(Type, Value)`.
    fn range_special_cells(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 || call.arg(0).is_missing() {
            return Err(geometry::bad_count());
        }
        // XlSpecialCellsValue: numbers 1, text 2, logicals 4, errors 16, added together.
        let kinds = match call.arg(1) {
            AutoValue::Missing | AutoValue::Empty => 23,
            value => geometry::integer(value)?,
        };
        let kinds = ValueKinds {
            numbers: kinds & 1 != 0,
            text: kinds & 2 != 0,
            logicals: kinds & 4 != 0,
            errors: kinds & 16 != 0,
        };
        let kind = match geometry::integer(call.arg(0))? {
            2 => Some(SpecialKind::Constants(kinds)),
            -4123 => Some(SpecialKind::Formulas(kinds)),
            4 => Some(SpecialKind::Blanks),
            12 => Some(SpecialKind::Visible),
            -4144 => Some(SpecialKind::Notes),
            -4172 => Some(SpecialKind::ConditionalFormats { same: false }),
            -4173 => Some(SpecialKind::ConditionalFormats { same: true }),
            -4174 => Some(SpecialKind::DataValidation { same: false }),
            -4175 => Some(SpecialKind::DataValidation { same: true }),
            11 => None,
            _ => return Err(cannot_get("Range", "SpecialCells")),
        };
        self.find_range(target, call, |model, session, range| {
            // On a protected sheet SpecialCells is 1004 though it only reads; UserInterfaceOnly lets a macro use it
            // (Excel 16.0.20625, mvf1 protection matrix: constants, last cell and visible cells; dc-irelq).
            let sheet = range.sheet();
            model.guard_edit_as(session, sheet, crate::ProtectedEdit::Sheet, super::protection::protected_command)?;
            let at = range.areas()[0].first();
            let Some(kind) = kind else {
                // The last cell is the sheet's, whatever the range.
                return session.host().last_cell(sheet).map(ReferenceLike::area).ok_or_else(geometry::type_mismatch);
            };
            // Outside the used range nothing is hidden or empty for Excel, but one selected cell asks about the sheet.
            let areas = match (range.areas(), kind) {
                ([one], SpecialKind::Visible) if one.cell_count() == 1 => vec![GridArea::full_sheet(sheet)],
                (areas, _) => areas.to_vec(),
            };
            Self::special_areas(session, &areas, at, kind).and_then(union_of)
        })
    }

    /// `Range.RowDifferences(Comparison)` and `ColumnDifferences`.
    fn differences(&self, target: &ObjectRef, call: &Call<'_>, kind: SpecialKind) -> Reply {
        let [AutoValue::Object(ObjectRef {
            key: ObjectKey::Range(held) | ObjectKey::RangeView { reference: held, .. },
            ..
        })] = call.args.as_slice()
        else {
            return Err(geometry::type_mismatch());
        };
        self.with_range(target, |access, _, range, _| {
            let compared = self.resolve(access, held)?.areas()[0].first();
            let session = Self::session_of(access, call)?;
            let found = Self::special_areas(session, range.areas(), compared, kind).and_then(union_of)?;
            self.acquire(access, &found, RangeAxis::Cells)
        })
    }

    /// The cells the range's formulas read, or the formulas that read the range: on its own sheet, as Excel's members
    /// answer; `all` follows them to the end.
    fn traced(&self, target: &ObjectRef, call: &Call<'_>, reads: bool, all: bool) -> Reply {
        self.found_range(target, call, |_, session, range| {
            let host = session.host();
            let sheet = range.sheet();
            let step = |areas: &[GridArea]| -> Vec<GridArea> {
                let mut found = Vec::new();
                for area in areas {
                    if reads {
                        // A spilled cell reads what its formula in the first cell reads.
                        for at in formula_keys(host, *area).into_iter().chain(host.spills_outside(*area)) {
                            found.extend(host.precedents(at).unwrap_or_default().into_iter().filter(|a| a.sheet() == sheet));
                        }
                    } else {
                        let mut cells = BTreeSet::new();
                        for at in host.dependency_readers(*area).filter(|at| at.sheet() == sheet) {
                            match host.spill_area(at) {
                                Some(filled) => found.push(filled),
                                None => drop(cells.insert((at.row(), at.column()))),
                            }
                        }
                        found.extend(crate::rectangles(sheet, &cells));
                    }
                }
                found
            };
            let mut found: Vec<GridArea> = Vec::new();
            let mut last = disjoint(range.areas().iter().copied());
            loop {
                let mut fresh = disjoint(step(&last));
                for prior in &found {
                    fresh = fresh.into_iter().flat_map(|area| area.subtract(*prior)).collect();
                }
                if fresh.is_empty() {
                    break;
                }
                found.extend(fresh.iter().copied());
                last = fresh;
                if !all {
                    break;
                }
            }
            // Results that spill count with all their cells (Excel 16.0.20729: E2:F4,F6:F7).
            const JOINED: u64 = 100_000;
            if found.iter().all(|area| area.cell_count() == 1) || !reads && found.iter().map(|area| area.cell_count()).sum::<u64>() <= JOINED {
                let cells: BTreeSet<_> = found.iter().flat_map(|area| {
                    (area.first().row()..=area.last().row())
                        .flat_map(|row| (area.first().column()..=area.last().column()).map(move |column| (row, column)))
                }).collect();
                found = crate::rectangles(sheet, &cells);
            } else if reads {
                found = joined(found);
            }
            union_of(found)
        })
    }

    /// `Left`, `Top`, `Width` and `Height` in points; those of the first area, as Excel answers.
    fn place(&self, target: &ObjectRef, call: &Call<'_>, side: u8) -> Reply {
        no_args(call)?;
        self.with_range(target, |access, _, range, _| {
            let area = range.areas()[0];
            let sheet = area.sheet();
            // A worksheet function asks where its own cell is, as PyXLL's `plot` does. The items 42 to 45 of GET.CELL are
            // the sides of a cell from the window's corner, so the first cell's own place takes the scrolling out.
            if let Access::Invocation(context) = access {
                let mut edge = |item: f64, at: CellKey| {
                    let operands = [CalcValue::number(item), CalcValue::reference(ReferenceLike::cell(at))];
                    context.information(calc_xll_values::XLF_GET_CELL, &operands, Some(sheet)).ok()?.as_number()
                };
                let (low, high) = if side.is_multiple_of(2) { (42.0, 44.0) } else { (43.0, 45.0) };
                let length = if side < 2 {
                    CellKey::new(sheet, 1, 1).ok().and_then(|corner| Some(edge(low, area.first())? - edge(low, corner)?))
                } else {
                    edge(high, area.last()).and_then(|end| Some(end - edge(low, area.first())?))
                };
                return length.map(AutoValue::R8).ok_or_else(|| {
                    AutoError::not_modelled(format!("{} inside a worksheet function", call.label()), RANGES)
                });
            }
            let host = Self::session_of(access, call)?.host();
            let length = |axis, first, last| run_points(host, sheet, axis, first, last);
            let (first, last) = (area.first(), area.last());
            Ok(AutoValue::R8(match side {
                0 => length(crate::Axis::Columns, 1, first.column() - 1),
                1 => length(crate::Axis::Rows, 1, first.row() - 1),
                2 => length(crate::Axis::Columns, first.column(), last.column()),
                _ => length(crate::Axis::Rows, first.row(), last.row()),
            }))
        })
    }

    /// `Range.Name`: the Name that stands for exactly this range.
    fn range_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_range(target, |access, meta, range, _| {
            let session = Self::session_of(access, call)?;
            let names = session.host().model().definitions().name_table();
            let origin = CellKey::new(range.sheet(), 1, 1).expect("A1 is a cell");
            let mut found: Vec<_> = names.nodes()
                .filter(|node| {
                    let ReferenceTarget::Area(area) = session.host().resolve_reference_text(origin, &node.definition().formula)
                    else { return false };
                    range.areas() == [area]
                })
                .map(|node| (node.definition().name.to_lowercase(), node.id()))
                .collect();
            found.sort();
            let (_, id) = found.first().ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))?;
            Ok(AutoValue::Object(object("Name", ObjectKey::Name { workbook: meta.workbook, id: *id })))
        })
    }

    /// `Range.Name = "Rate"`: the name is defined, or changed, to stand for this range.
    fn put_range_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [AutoValue::Text(text)] = call.args.as_slice() else {
            return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
        };
        let name = text.to_string_lossy();
        let formula = self.with_range(target, |_, meta, range, _| {
            Ok(AutoValue::text(&format!("={}", super::application::qualified_address(&sheet_name(meta, range.sheet())?, range.areas()))))
        })?;
        let book = self.metadata()?.workbook;
        self.define_name(&object("Names", ObjectKey::Names(book)), call, &name, &formula.as_text().unwrap_or_default())?;
        Ok(AutoValue::Empty)
    }
}

/// The areas with neighbours that share a whole side made one, in the place of the first of them (Excel 16.0.20729:
/// D3:F4,A2:C4 for a formula that reads F3:F4, which reads D3:D4 and E3:E4, and these A2:A4, B2:B4 and C2:C4).
fn joined(areas: Vec<GridArea>) -> Vec<GridArea> {
    // Each is compared with all before it.
    if areas.len() > 1_000 {
        return areas;
    }
    let mut out: Vec<GridArea> = Vec::new();
    for mut area in areas {
        let mut place = out.len();
        while let Some(at) = out.iter().position(|other| {
            let (a, b, c, d) = (area.first(), area.last(), other.first(), other.last());
            (a.column(), b.column()) == (c.column(), d.column()) && (b.row() + 1 == c.row() || d.row() + 1 == a.row())
                || (a.row(), b.row()) == (c.row(), d.row()) && (b.column() + 1 == c.column() || d.column() + 1 == a.column())
        }) {
            let other = out.remove(at);
            area = GridArea::new(other.first().min(area.first()), other.last().max(area.last())).expect("one sheet");
            place = place.min(at);
        }
        out.insert(place, area);
    }
    out
}

/// The cells of the area with a formula of their own.
fn formula_keys(host: &HostState, area: GridArea) -> Vec<CellKey> {
    host.model().cells(area).into_iter().flatten()
        .filter(|(_, input)| matches!(input, crate::CellInput::Formula(_)))
        .map(|(at, _)| at)
        .collect()
}

fn shared(area: GridArea, other: GridArea) -> u64 {
    area.intersection(other).map_or(0, |both| both.cell_count())
}

pub(super) fn legacy_arrays(host: &HostState, area: GridArea) -> impl Iterator<Item = GridArea> + '_ {
    host.model().definitions().arrays_meeting(area)
        .filter(|array| array.kind() == calc_doc_model::ArrayKind::Legacy).map(|array| array.area())
}

fn formula_cells(host: &HostState, area: GridArea) -> u64 {
    if area.cell_count() == 1 {
        return u64::from(host.holds_formula(area.first()));
    }
    let arrays: Vec<_> = legacy_arrays(host, area).collect();
    let tables: Vec<_> = host.model().definitions().data_tables().iter().map(|table| table.area()).collect();
    let single = formula_keys(host, area).into_iter()
        .filter(|at| !arrays.iter().chain(&tables).any(|member| member.contains(*at))).count() as u64;
    single + arrays.iter().chain(&tables).map(|member| shared(area, *member)).sum::<u64>()
}

fn array_cells(host: &HostState, area: GridArea) -> u64 {
    legacy_arrays(host, area).map(|array| shared(area, array)).sum()
}

fn spill_cells(host: &HostState, area: GridArea) -> u64 {
    host.engine.standing_spills().map(|spill| shared(area, spill.area())).sum()
}

/// The size in points of a run of rows or columns, visiting only those that have a format of their own.
pub(super) fn run_points(host: &crate::HostState, sheet: calc_value::SheetId, axis: crate::Axis, first: u32, last: u32) -> f64 {
    if first > last {
        return 0.0;
    }
    let layouts = host.model().definitions().visible_axis_layouts_for(sheet);
    let size = |format| match axis {
        crate::Axis::Rows => host.row_points_of(sheet, format),
        crate::Axis::Columns => host.column_points_of(sheet, format),
    };
    let (mut own, mut count) = (0.0, 0u32);
    for (_, format) in layouts.bands(sheet, axis).skip_while(|(index, _)| *index < first).take_while(|(index, _)| *index <= last) {
        own += size(format);
        count += 1;
    }
    let rest = last - first + 1 - count;
    own + if rest == 0 { 0.0 } else { f64::from(rest) * size(layouts.get(sheet, axis, 0)) }
}
