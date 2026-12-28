//! Copying and arranging drawing objects: Copy, Cut and Duplicate of charts, pictures and shapes, and `Worksheet.Paste` of what they left (dc-3zb90). What is
//! copied is [`crate::ObjectCopy`], which the page's own copy uses too. Cells that are copied take its place.
use super::drawing_facts::DRAWING_CLASSES;
use super::*;
use InvokeKind::{Get, Method, Put};
use super::report::report;
use calc_object_model::{Handler, ReportItem};

const OWNER: &str = "dc-oxh8w.43";

/// What the last Copy, Cut or CopyPicture of an object or of cells left.
pub(crate) enum CopiedObjects {
    /// Objects, and the workbook they were in.
    Objects { workbook: u64, copy: crate::ObjectCopy },
    /// A picture, of this many points in width and height.
    Picture { bytes: Arc<[u8]>, size: (f64, f64) },
}

fn class_of(call: &Call<'_>) -> &'static str {
    calc_object_model::Descriptor::get().ty(call.interface).name.trim_start_matches('_')
}

fn no_args(call: &Call<'_>) -> Result<(), AutoError> {
    if call.args.is_empty() { Ok(()) } else { Err(geometry::bad_count()) }
}

fn failed(call: &Call<'_>, why: impl std::fmt::Display) -> AutoError {
    AutoError::not_modelled(format!("{}: {why}", call.label()), OWNER)
}

fn out_of_range() -> AutoError {
    AutoError::excel(-2147024809, "The specified value is out of range.")
}

/// The objects of a sheet in the order they were made, by what tells them apart.
fn present(session: &HostSession, sheet: SheetId) -> Vec<ReportItem> {
    let definitions = session.host().model().definitions();
    let charts = definitions.charts(sheet).iter().map(|chart| ReportItem::ChartShape(chart.part.clone()));
    charts.chain(definitions.shapes(sheet).iter().map(|shape| ReportItem::Shape(shape.id))).collect()
}

impl WorkbookAutomation {
    pub(super) fn register_object_clipboard(handlers: &mut Handlers<Self>) {
        let descriptor = calc_object_model::Descriptor::get();
        let copying: [(&str, Handler<Self>); 3] = [
            ("Copy", |m, t, c| m.copy_object(t, c, false)),
            ("Cut", |m, t, c| m.copy_object(t, c, true)),
            ("Duplicate", Self::duplicate_object),
        ];
        handlers.on("Range", "CopyPicture", Method, Self::copy_cells_picture);
        for class in ["Shape", "Picture", "GroupObject"] {
            handlers.on(class, "CopyPicture", Method, |m, t, c| {
                // The picture of a chart comes from the chart itself.
                if Self::chart_token(t).is_ok() { m.copy_chart_picture(t, c) } else { m.copy_shape_picture(t, c) }
            });
        }
        handlers.on("Chart", "Paste", Method, Self::paste_in_chart);
        for class in ["ChartObject", "Chart"] {
            handlers.on(class, "CopyPicture", Method, Self::copy_chart_picture);
        }
        for class in DRAWING_CLASSES.into_iter().chain(["Shape", "ChartArea"]) {
            for (member, handler) in copying {
                let described = descriptor.id(class)
                    .is_some_and(|id| descriptor.member(descriptor.default_interface(id), member, Method).is_some());
                // `Shape.Duplicate` of a shape is with the other changes of shapes.
                if described && (class, member) != ("Shape", "Duplicate") {
                    handlers.on(class, member, Method, handler);
                }
            }
        }
        handlers.on("ShapeRange", "Duplicate", Method, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let mut new = Vec::new();
            for shape in m.ranged(t)? {
                let AutoValue::Object(copy) = m.invoke_named(&shape, "Duplicate", Method, &[])? else { continue };
                new.push(Self::report_key(&copy)?.2.clone());
            }
            Ok(report(workbook, sheet, "ShapeRange", ReportItem::ShapeRange(new)))
        });
        handlers.on("ShapeRange", "Ungroup", Method, |m, t, c| match m.ranged(t)?.as_slice() {
            [shape] => m.invoke_named(shape, "Ungroup", Method, &c.args),
            _ => Err(failed(c, "several groups")),
        });
        handlers.on("ShapeRange", "Align", Method, |m, t, c| {
            // MsoAlignCmd: left, center, right, then top, middle, bottom.
            let how = usize::try_from(geometry::integer(c.arg(0))?).ok().filter(|how| *how < 6).ok_or_else(out_of_range)?;
            Self::between_shapes(c)?;
            let (start, size) = if how < 3 { ("Left", "Width") } else { ("Top", "Height") };
            let held = m.sides(t, start, size)?;
            if held.len() < 2 {
                return Err(out_of_range());
            }
            let low = held.iter().map(|own| own.1).fold(f64::INFINITY, f64::min);
            let high = held.iter().map(|own| own.1 + own.2).fold(f64::NEG_INFINITY, f64::max);
            for (shape, _, own) in &held {
                let share = (how % 3) as f64 / 2.0;
                m.invoke_named(shape, start, Put, &[AutoValue::R4((low + (high - low - own) * share) as f32)])?;
            }
            Ok(AutoValue::Empty)
        });
        handlers.on("ShapeRange", "Distribute", Method, |m, t, c| {
            // MsoDistributeCmd: the same space between neighbours; the first and the last stay.
            let (start, size) = match geometry::integer(c.arg(0))? {
                0 => ("Left", "Width"),
                1 => ("Top", "Height"),
                _ => return Err(out_of_range()),
            };
            Self::between_shapes(c)?;
            let mut held = m.sides(t, start, size)?;
            if held.len() < 3 {
                return Err(out_of_range());
            }
            held.sort_by(|one, other| one.1.total_cmp(&other.1));
            let (first, last) = (&held[0], &held[held.len() - 1]);
            let space = (last.1 + last.2 - first.1 - held.iter().map(|own| own.2).sum::<f64>()) / (held.len() - 1) as f64;
            let mut at = first.1;
            for (shape, _, own) in &held[..held.len() - 1] {
                m.invoke_named(shape, start, Put, &[AutoValue::R4(at as f32)])?;
                at += own + space;
            }
            Ok(AutoValue::Empty)
        });
    }

    /// Excel arranges shapes among themselves only, also where the last argument asks for the page.
    fn between_shapes(call: &Call<'_>) -> Result<(), AutoError> {
        match call.args.len() {
            2 => geometry::integer(call.arg(1)).map(|_| ()),
            _ => Err(geometry::bad_count()),
        }
    }

    /// Each shape of a range with where it starts and how long it is, in points.
    fn sides(&self, target: &ObjectRef, start: &str, size: &str) -> Result<Vec<(ObjectRef, f64, f64)>, AutoError> {
        self.ranged(target)?.into_iter().map(|shape| {
            let side = |member: &str| super::report_draw::number(&self.invoke_named(&shape, member, Get, &[])?);
            let (start, size) = (side(start)?, side(size)?);
            Ok((shape, start, size))
        }).collect()
    }

    /// The object as the clipboard would hold it.
    fn object_copy(&self, target: &ObjectRef, call: &Call<'_>) -> Result<(u64, SheetId, crate::ObjectCopy), AutoError> {
        no_args(call)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let copy = self.read_host(target, |session, sheet, item| {
            let definitions = session.host().model().definitions();
            let name = match item {
                ReportItem::Shape(id) => Self::shape_of(session, sheet, *id)?.name,
                ReportItem::FormControl(id) => Self::control_of(session, sheet, *id)?.name.clone(),
                _ => {
                    let part = Self::chart_token(target)?;
                    let chart = definitions.charts(sheet).iter().find(|chart| chart.part == part);
                    chart.ok_or_else(|| AutoError::excel(424, "Object required"))?.name.clone()
                }
            };
            session.copy_objects(sheet, &[name]).map_err(|why| failed(call, why))
        })?;
        Ok((workbook, sheet, copy))
    }

    fn copy_object(&self, target: &ObjectRef, call: &Call<'_>, cut: bool) -> Reply {
        let (workbook, _, copy) = self.object_copy(target, call)?;
        if cut {
            self.invoke_named(target, "Delete", Method, &[])?;
        }
        self.runtime().execute_app(self.actor(), AppCommand::ClearMark)?;
        *self.runtime().app.copied_objects.borrow_mut() = Some(CopiedObjects::Objects { workbook, copy });
        let class = calc_object_model::Descriptor::get().ty(target.interface).name.as_str();
        Ok(if matches!(class, "Shape" | "ChartObject") { AutoValue::Empty } else { AutoValue::Bool(true) })
    }

    /// Whether the picture looks as on the screen, and its pixels to an inch. A picture that Excel would keep as lines and
    /// text gets twice the pixels of the screen, so that it can be made larger.
    fn picture_look(call: &Call<'_>, printer: bool) -> Result<(bool, u32), AutoError> {
        let choice = |index: usize, by_default: i64| match call.arg(index) {
            AutoValue::Missing => Ok(by_default),
            given => geometry::integer(given),
        };
        let failed = || AutoError::excel(1004, format!("CopyPicture method of {} class failed", class_of(call)));
        // XlPictureAppearance: xlScreen, xlPrinter. XlCopyPictureFormat: xlPicture, xlBitmap.
        let screen = match choice(0, if printer { 2 } else { 1 })? { 1 => true, 2 => false, _ => return Err(failed()) };
        let dpi = match choice(1, -4147)? { -4147 => 192, 2 => 96, _ => return Err(failed()) };
        if call.args.len() > 3 { Err(geometry::bad_count()) } else { Ok((screen, dpi)) }
    }

    fn hold_picture(&self, bytes: Vec<u8>, size: (f64, f64)) -> Reply {
        self.runtime().execute_app(self.actor(), AppCommand::ClearMark)?;
        *self.runtime().app.copied_objects.borrow_mut() = Some(CopiedObjects::Picture { bytes: bytes.into(), size });
        Ok(AutoValue::Bool(true))
    }

    /// `Shape.CopyPicture(Appearance, Format)`.
    fn copy_shape_picture(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (screen, dpi) = Self::picture_look(call, false)?;
        let painter = crate::page_export::cell_painter().ok_or_else(|| failed(call, "this program cannot draw shapes"))?;
        let ReportItem::Shape(id) = Self::report_key(target)?.2 else { return Err(failed(call, "a picture of this object is not made yet")) };
        let bytes = self.read_host(target, |session, sheet, _| {
            let cells = GridArea::cell(CellKey::new(sheet, 1, 1).map_err(|_| busy())?);
            let picture = crate::page_export::CellPicture { sheet, cells, object: Some(crate::page_export::PagedObject::Shape(id)), screen, dpi };
            painter(session, &picture).map_err(|why| AutoError::excel(1004, format!("CopyPicture method of {} class failed: {why}", class_of(call))))
        })?;
        let pixels = |at: usize| bytes.get(at..at + 4).map_or(0, |four| u32::from_be_bytes([four[0], four[1], four[2], four[3]]));
        let points = |pixels: u32| f64::from(pixels) * 72.0 / f64::from(dpi);
        // The width and the height of a PNG file stand after its first 16 bytes.
        let size = (points(pixels(16)), points(pixels(20)));
        self.hold_picture(bytes, size)
    }

    /// `Range.CopyPicture(Appearance, Format)`.
    fn copy_cells_picture(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (screen, dpi) = Self::picture_look(call, false)?;
        let painter = crate::page_export::cell_painter().ok_or_else(|| failed(call, "this program cannot draw cells"))?;
        let mut drawn = None;
        self.with_range(target, |access, _, range, _| {
            let session = Self::session_of(access, call)?;
            let [cells] = range.areas() else { return Err(AutoError::excel(1004, "CopyPicture method of Range class failed")) };
            let (cells, host) = (*cells, session.host());
            let corner = |row: u32, column: u32| host.cell_corner(cells.sheet(), row, column);
            let (from, to) = (corner(cells.first().row(), cells.first().column()), corner(cells.last().row() + 1, cells.last().column() + 1));
            let picture = crate::page_export::CellPicture { sheet: cells.sheet(), cells, object: None, screen, dpi };
            let bytes = painter(session, &picture).map_err(|why| AutoError::excel(1004, format!("CopyPicture method of Range class failed: {why}")))?;
            // One pixel more than the cells: the line at their end.
            drawn = Some((bytes, (to.0 - from.0 + 0.75, to.1 - from.1 + 0.75)));
            Ok(AutoValue::Empty)
        })?;
        let (bytes, size) = drawn.ok_or_else(busy)?;
        self.hold_picture(bytes, size)
    }

    /// `ChartObject.CopyPicture` and `Chart.CopyPicture`.
    fn copy_chart_picture(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        Self::picture_look(call, true)?;
        let exporter = crate::chart::chart_exporter().ok_or_else(|| failed(call, "this program cannot draw charts"))?;
        let part = Self::chart_token(target)?;
        let (view, [_, _, width, height]) = self.read_host(target, |session, sheet, _| {
            let view = session.host().chart_view_by_part(sheet, &part, false).ok_or_else(|| AutoError::excel(424, "Object required"))?;
            Ok((view, Self::chart_rectangle(session, sheet, &part)?))
        })?;
        let pixels = |points: f64| (points * 96.0 / 72.0).round().max(1.0) as u32;
        let bytes = exporter(&view, pixels(width), pixels(height), crate::chart::ExportFormat::Png)
            .map_err(|why| AutoError::excel(1004, format!("CopyPicture method of {} class failed: {why}", class_of(call))))?;
        self.hold_picture(bytes, (width, height))
    }

    /// `Chart.Paste` of a picture: it lies in the chart's upper left corner, made smaller where the chart is.
    fn paste_in_chart(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let runtime = self.runtime();
        let held = runtime.app.copied_objects.borrow();
        let Some(CopiedObjects::Picture { bytes, size }) = held.as_ref() else {
            return Err(failed(call, "only a picture made by CopyPicture is put into a chart yet"));
        };
        let part = Self::chart_token(target)?;
        let [_, _, width, height] = self.read_host(target, |session, sheet, _| Self::chart_rectangle(session, sheet, &part))?;
        let scale = (width / size.0).min(height / size.1).min(1.0);
        let size = (size.0 * scale, size.1 * scale);
        let share = |part: f64, whole: f64| (part / whole * 1_000_000.0).round() as i64;
        self.change_chart(target, call, |chart| {
            let id = chart.shapes.iter().map(|held| held.shape.id).max().unwrap_or(1) + 1;
            let anchor = calc_doc_model::ChartAnchor::Absolute { x: 0, y: 0, width: 0, height: 0 };
            let place = [0.0, 0.0, size.0, size.1];
            let shape = crate::shapes::picture(id, "chart".into(), anchor, place, "image/png".into(), bytes.clone());
            let to = calc_doc_model::ChartShapeEnd::Corner(share(size.0, width), share(size.1, height));
            chart.shapes.push(calc_doc_model::ChartShape { from: (0, 0), to, shape, made: true });
            Ok(())
        })
    }

    fn duplicate_object(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (workbook, sheet, copy) = self.object_copy(target, call)?;
        let new = self.place_objects(target, call, sheet, &copy, None)?;
        let item = new.into_iter().next().ok_or_else(|| failed(call, "nothing was copied"))?;
        Ok(match (calc_object_model::Descriptor::get().ty(target.interface).name.as_str(), item) {
            // A `Shape`, also for `ChartObject.Duplicate` (Excel 16.0.20729).
            ("Shape", item) | (_, item @ ReportItem::ChartShape(_)) => report(workbook, sheet, "Shape", item),
            (class, item) => report(workbook, sheet, class, item),
        })
    }

    /// Puts the copied objects on `sheet`, with their corner at `at`, and tells which they are.
    fn place_objects(
        &self, target: &ObjectRef, call: &Call<'_>, sheet: SheetId, copy: &crate::ObjectCopy, at: Option<CellKey>,
    ) -> Result<Vec<ReportItem>, AutoError> {
        let list = || {
            let mut found = Vec::new();
            self.with_target(target, |access, _| {
                if let Access::Session(session, _) = access {
                    found = present(session, sheet);
                }
                Ok(AutoValue::Empty)
            })?;
            Ok::<_, AutoError>(found)
        };
        let before = list()?;
        self.drawing_edits(call, |session| {
            self.guard_drawing_objects(session, sheet).map_err(|_| super::protection::protected_command())?;
            session.prepare_paste_objects(copy, sheet, at).map_err(|why| failed(call, why))
        })?;
        let after = list()?;
        Ok(after.into_iter().filter(|item| !before.contains(item)).collect())
    }

    /// `Worksheet.Paste` while objects are what was copied last. They go to `at`, or to the active cell, and the last of
    /// them is selected. `None` when no objects were copied.
    pub(super) fn paste_objects(&self, target: &ObjectRef, call: &Call<'_>, at: Option<CellKey>) -> Option<Reply> {
        let runtime = self.runtime();
        let held = runtime.app.copied_objects.borrow();
        let held = held.as_ref()?;
        let paste = || {
            let mut place = None;
            self.with_target(target, |access, _| {
                if let Access::Session(session, _) = access {
                    let sheet = Self::worksheet_sheet(target)?;
                    let selection = if Self::session_active_sheet(session) == Some(sheet) {
                        session.selection()
                    } else {
                        session.selection_on(sheet)
                    };
                    let cell = at.or(selection.active);
                    place = Some((self.workbook_identity()?, sheet, cell));
                }
                Ok(AutoValue::Empty)
            })?;
            let (workbook, sheet, cell) = place.ok_or_else(|| failed(call, "the workbook is busy"))?;
            let new = match held {
                CopiedObjects::Objects { workbook: from, .. } if workbook != *from => {
                    return Err(failed(call, "an object of another workbook"));
                }
                CopiedObjects::Objects { copy, .. } => self.place_objects(target, call, sheet, copy, cell)?,
                CopiedObjects::Picture { bytes, size } => {
                    let corner = self.read_host(target, |session, sheet, _| {
                        Ok(cell.map_or((0.0, 0.0), |at| session.host().cell_corner(sheet, at.row(), at.column())))
                    })?;
                    let id = self.put_picture(target, call, corner, *size, "image/png", bytes.clone(), None, true)?;
                    vec![ReportItem::Shape(id)]
                }
            };
            if let Some(item) = new.into_iter().next_back()
                && let AutoValue::Object(shape) = report(workbook, sheet, "Shape", item)
            {
                // On a sheet that is not shown nothing can be selected.
                let _ = self.invoke_named(&shape, "Select", Method, &[]);
            }
            Ok(AutoValue::Empty)
        };
        Some(paste())
    }
}
