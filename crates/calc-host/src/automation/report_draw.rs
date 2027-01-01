//! Charts and drawings of the report objects (dc-piw0.2, dc-piw0.3): `ChartObjects`, `Chart`,
//! `Shapes`, `Shape` and the Office members reached from a shape. See `report.rs` for the rules
//! (descriptor-registered handlers, command context writes, uniform refusals).

use super::report::{report, text_arg};
use super::*;
use crate::chart_source;
use crate::{ChartSeriesSource, Points, ShapeChange, WorkbookCommand};
use calc_doc_model::{ChartAnchor, ChartData, FormControl, Shape, ShapeColour, ShapeFill, ShapeKind, ShapeLine};
use calc_fml::CalcEnvironment;
use calc_object_model::ReportItem;

const CHARTS: &str = "dc-piw0";
const SHAPES: &str = "dc-zjsg";
const EMU_PER_POINT: f64 = 12_700.0;

fn single(value: f64) -> AutoValue {
    AutoValue::R4(value as f32)
}

pub(super) fn number(value: &AutoValue) -> Result<f64, AutoError> {
    match value {
        AutoValue::I2(v) => Ok(f64::from(*v)),
        AutoValue::I4(v) => Ok(f64::from(*v)),
        AutoValue::R4(v) => Ok(f64::from(*v)),
        AutoValue::R8(v) => Ok(*v),
        _ => Err(geometry::type_mismatch()),
    }
}

fn drawing_visible_argument(call: &Call<'_>) -> Result<bool, AutoError> {
    let [value] = call.args.as_slice() else {
        return Err(geometry::bad_count());
    };
    if let AutoValue::Bool(visible) = value {
        return Ok(*visible);
    }
    match number(value)? {
        0.0 => Ok(false),
        value if value == -1.0 || value > 0.0 => Ok(true),
        _ => Err(AutoError::excel(0x8007_0057_u32 as i32, "The specified value is out of range.")),
    }
}

/// What a value of `Shape.Adjustments` counts.
enum AdjustUnit {
    Share,
    Degrees,
}

/// Which side of a rectangle a Left/Top/Width/Height member is.
#[derive(Clone, Copy)]
pub(super) enum Side {
    Left,
    Top,
    Width,
    Height,
}

fn rectangle_with(side: Side, value: f64) -> [Option<Points>; 4] {
    let mut out = [None; 4];
    out[side as usize] = Some(Points::new(value));
    out
}

fn rgb_to_colour(value: i64) -> Result<ShapeColour, AutoError> {
    if !(0..=0xFF_FFFF).contains(&value) {
        return Err(geometry::type_mismatch());
    }
    let (r, g, b) = (value & 0xFF, (value >> 8) & 0xFF, (value >> 16) & 0xFF);
    Ok(ShapeColour::Rgb(((r << 16) | (g << 8) | b) as u32))
}

fn colour_to_rgb(hex: u32) -> i64 {
    let v = i64::from(hex);
    ((v >> 16) & 0xFF) | (v & 0xFF00) | ((v & 0xFF) << 16)
}

/// The list that a recorded macro writes as text: `={1,2.5}`, `={"a","b"}` or one number alone.
fn written_list(text: &str) -> Option<Vec<AutoValue>> {
    let text = text.trim();
    let equals = text.starts_with('=');
    let text = text.strip_prefix('=').unwrap_or(text).trim();
    let number = |text: &str| text.trim().parse::<f64>().ok().filter(|number| number.is_finite()).map(AutoValue::R8);
    // `="FO 1"` is a list of one text; without the equals sign the quotation marks are an error (Excel 16.0.20729).
    let Some(mut rest) = text.strip_prefix('{').and_then(|text| text.strip_suffix('}')) else {
        return written_text(text).filter(|_| equals).map(|text| vec![AutoValue::text(&text)]);
    };
    let mut list = Vec::new();
    loop {
        rest = rest.trim_start();
        let after = if let Some(quoted) = rest.strip_prefix('"') {
            let mut item = String::new();
            let mut letters = quoted.char_indices().peekable();
            let end = loop {
                match letters.next()? {
                    (at, '"') if letters.peek().is_none_or(|(_, next)| *next != '"') => break at + 1,
                    (_, '"') => item.push(letters.next()?.1),
                    (_, letter) => item.push(letter),
                }
            };
            list.push(AutoValue::text(&item));
            quoted[end..].trim_start()
        } else {
            let end = rest.find([',', ';', '\\']).unwrap_or(rest.len());
            list.push(number(&rest[..end])?);
            &rest[end..]
        };
        if after.is_empty() {
            return Some(list);
        }
        rest = after.strip_prefix([',', ';'])?;
    }
}

/// The text that `text` is as a constant of a formula: `"FO 1"`.
pub(super) fn written_text(text: &str) -> Option<String> {
    let inside = text.strip_prefix('"')?.strip_suffix('"')?;
    let doubled = inside.replace("\"\"", "");
    (!doubled.contains('"')).then(|| inside.replace("\"\"", "\""))
}

/// The areas of a reference as text: several stand in brackets with commas between them.
fn written_areas(text: &str) -> Vec<String> {
    let text = text.trim().trim_start_matches('=').trim();
    let Some(inside) = text.strip_prefix('(').and_then(|text| text.strip_suffix(')')) else { return vec![text.to_owned()] };
    let mut areas = vec![String::new()];
    let mut quoted = false;
    for letter in inside.chars() {
        quoted ^= letter == '\'';
        if letter == ',' && !quoted {
            areas.push(String::new());
        } else {
            areas.last_mut().expect("one area at least").push(letter);
        }
    }
    areas.iter().map(|area| area.trim().to_owned()).collect()
}

pub(super) fn literal_series_source(
    array: &AutoArray,
    values: bool,
    environment: &CalcEnvironment,
) -> Result<ChartSeriesSource, AutoError> {
    let unsupported = || {
        AutoError::not_modelled(
            "Series.Values/XValues literal shape or element type",
            CHARTS,
        )
    };
    // The values of a range one row or one column wide are a list too.
    let list = match array.shape {
        calc_object_model::AutoArrayShape::Vector { .. } => true,
        calc_object_model::AutoArrayShape::Matrix { rows, columns, .. } => rows == 1 || columns == 1,
    };
    if !list || array.values.is_empty()
    {
        return Err(unsupported());
    }
    let numeric = values
        || array
            .values
            .iter()
            .all(|point| !matches!(point, AutoValue::Text(_)));
    let cache = array
        .values
        .iter()
        .map(|point| {
            let text = match point {
                AutoValue::Text(text) if values => {
                    let units = text.utf16_code_units();
                    let numeric_text = match calc_func::read_number_text(units, environment) {
                        Ok(number) => number.is_some(),
                        Err(()) if environment.profile.is_none() => {
                            // Without a locale, treat any digit as a possible numeric entry.
                            char::decode_utf16(units.iter().copied())
                                .any(|character| character.map_or(true, char::is_numeric))
                        }
                        Err(()) => true,
                    };
                    if numeric_text {
                        return Err(AutoError::not_modelled(
                            "Series.Values literal numeric text",
                            "dc-1qf59",
                        ));
                    }
                    // Q17 measured nonnumeric text in Values as numeric zero.
                    "0".to_owned()
                }
                AutoValue::Text(text) => {
                    String::from_utf16(text.utf16_code_units()).map_err(|_| unsupported())?
                }
                point if numeric => number(point)
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(unsupported)?
                    .to_string(),
                _ => return Err(unsupported()),
            };
            Ok(Some(text))
        })
        .collect::<Result<Vec<_>, AutoError>>()?;
    Ok(ChartSeriesSource::Literal(calc_doc_model::ChartData {
        formula: None,
        cache,
        numeric,
    }))
}

/// Marks the key of a series as its place in the chart and not its own number.
const BY_PLACE: u32 = 1 << 31;

/// The objects in a group, those of the groups in it among them.
fn within(shape: &calc_doc_model::Shape) -> Vec<&calc_doc_model::Shape> {
    shape.children.iter().flat_map(|child| std::iter::once(child).chain(within(child))).collect()
}

impl WorkbookAutomation {
    // --- charts ---------------------------------------------------------------------------------

    /// The chart part a chart-valued report object denotes.
    pub(super) fn chart_token(target: &ObjectRef) -> Result<String, AutoError> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::ChartSheet, .. } => Err(AutoError::not_modelled(
                "the plot of this imported chart sheet",
                "dc-zjsg",
            )),
            ObjectKey::Report { item, .. } => item.chart_part().map(str::to_owned).ok_or_else(geometry::type_mismatch),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// The same object of the chart that took the place of `target`'s: a chart of a file gets another part when it
    /// becomes one of another kind, and a macro goes on with the object it has. `None` where nothing changed.
    pub(super) fn of_renewed_chart(&self, target: &ObjectRef) -> Option<ObjectRef> {
        let runtime = self.runtime();
        let renewed = runtime.app.renewed_charts.borrow();
        let ObjectKey::Report { workbook, sheet, item } = &target.key else { return None };
        let mut part = renewed.get(&(*workbook, item.chart_part()?.to_owned()))?;
        // An undo brings the first one back.
        if self.real_chart(target, |_| ()).is_ok() {
            return None;
        }
        while let Some(next) = renewed.get(&(*workbook, part.clone())) {
            part = next;
        }
        let mut item = item.clone();
        item.chart_part_mut()?.clone_from(part);
        Some(ObjectRef { key: ObjectKey::Report { workbook: *workbook, sheet: *sheet, item }, ..target.clone() })
    }

    fn charts_of(session: &HostSession, sheet: SheetId) -> Vec<calc_doc_model::Chart> {
        let host = session.host();
        host.model().definitions().charts(sheet).iter().map(|chart| host.current_chart(sheet, chart).into_owned()).collect()
    }

    /// A read of the chart the object denotes; a chart that is gone is Excel's "Object required".
    pub(super) fn real_chart<T>(
        &self,
        target: &ObjectRef,
        read: impl Fn(&calc_doc_model::Chart) -> T,
    ) -> Result<T, AutoError> {
        self.real_chart_in(target, |_, _, chart| read(chart))
    }

    fn real_chart_in<T>(
        &self,
        target: &ObjectRef,
        read: impl Fn(&crate::HostState, SheetId, &calc_doc_model::Chart) -> T,
    ) -> Result<T, AutoError> {
        let part = Self::chart_token(target)?;
        self.read_host(target, |s, sheet, _| {
            s.host()
                .model()
                .definitions()
                .charts(sheet)
                .iter()
                .find(|c| c.part == part)
                .map(|chart| read(s.host(), sheet, &s.host().current_chart(sheet, chart)))
                .ok_or_else(|| AutoError::excel(424, "Object required"))
        })
    }

    pub(super) fn chart_objects_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.read_host(target, |s, sheet, _| {
            Ok(AutoValue::I4(Self::charts_of(s, sheet).len() as i32))
        })
    }
    /// `ChartObjects(Index)` by place or name. Excel's errors (dc-piw0 Q3): an index out of range
    /// is 1004, a name that is not there -2147024809.
    pub(super) fn chart_objects_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let (workbook, _, _) = Self::report_key(target)?;
        self.read_host(target, |s, sheet, _| {
            let charts = Self::charts_of(s, sheet);
            let found = match call.arg(0) {
                AutoValue::Text(name) => charts
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(&name.to_string_lossy()))
                    .ok_or_else(|| {
                        AutoError::excel(
                            -2147024809,
                            "The item with the specified name wasn't found.",
                        )
                    })?,
                other => usize::try_from(geometry::integer(other)? - 1)
                    .ok()
                    .and_then(|n| charts.get(n))
                    .ok_or_else(|| {
                        AutoError::excel(1004, "Application-defined or object-defined error")
                    })?,
            };
            Ok(report(
                workbook,
                sheet,
                "ChartObject",
                ReportItem::ChartObject(found.part.clone()),
            ))
        })
    }
    /// The chart made last on the sheet: the one a creating command just added.
    fn newest_chart(&self, target: &ObjectRef) -> Result<String, AutoError> {
        self.read_host(target, |s, sheet, _| {
            Self::charts_of(s, sheet)
                .last()
                .map(|c| c.part.clone())
                .ok_or_else(|| AutoError::excel(1004, ""))
        })
    }
    /// `ChartObjects.Add(Left, Top, Width, Height)`: a chart without data, saved as Excel saves an
    /// empty chart (a column chart with its legend, no title).
    pub(super) fn chart_objects_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 4 {
            return Err(geometry::bad_count());
        }
        let (workbook, sheet, _) = Self::report_key(target)?;
        let mut place = [0.0; 4];
        for (i, slot) in place.iter_mut().enumerate() {
            *slot = number(call.arg(i))?;
        }
        let place = super::drawing_facts::turned(place);
        self.command(call, |s| {
            // Excel numbers the new chart's series from the count of its automatic source (Q18).
            let unique_start =
                Self::selection_data(s, sheet).map_or(0, |area| Self::automatic_series(s, area));
            Ok(WorkbookCommand::ChartCreateEmpty {
                sheet,
                revision: s.host().revision().get(),
                kind: "column".into(),
                place: place.map(Points::new),
                title: None,
                legend: true,
                unique_start,
            })
        })?;
        let part = self.newest_chart(target)?;
        Ok(report(
            workbook,
            sheet,
            "ChartObject",
            ReportItem::ChartObject(part),
        ))
    }
    pub(super) fn chart_object_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::text(
            &self.real_chart(target, |c| c.name.clone())?,
        ))
    }
    pub(super) fn chart_object_put_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let name = text_arg(call.args.last().ok_or_else(geometry::bad_count)?)?;
        self.chart_frame(target, call, Some(name), None)
    }
    pub(super) fn chart_frame(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        name: Option<String>,
        side: Option<(Side, f64)>,
    ) -> Reply {
        let part = Self::chart_token(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.command(call, |s| {
            let mut rect = Self::chart_rectangle(s, sheet, &part)?;
            if let Some((side, value)) = side {
                rect[side as usize] = value;
            }
            Ok(WorkbookCommand::ChartFrame {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                name: name.clone(),
                place: side.map(|_| rect.map(Points::new)),
            })
        })?;
        if matches!(side, Some((Side::Width | Side::Height, _))) {
            self.with_write(|session| {
                session.notify_document_event(crate::DocumentEvent::Chart { sheet, part: part.clone(), event: crate::ChartEvent::Resize });
                Ok(AutoValue::Empty)
            })?;
        }
        Ok(AutoValue::Empty)
    }
    /// A chart's rectangle in points (left, top, width, height) from its anchor.
    pub(super) fn chart_rectangle(
        session: &HostSession,
        sheet: SheetId,
        part: &str,
    ) -> Result<[f64; 4], AutoError> {
        let host = session.host();
        let chart = host
            .model()
            .definitions()
            .charts(sheet)
            .iter()
            .find(|c| c.part == part)
            .ok_or_else(|| AutoError::excel(424, "Object required"))?;
        let corner = |p: &calc_doc_model::DrawingPoint| {
            (
                host.column_left(sheet, p.column) + p.column_offset as f64 / EMU_PER_POINT,
                host.row_top(sheet, p.row) + p.row_offset as f64 / EMU_PER_POINT,
            )
        };
        let anchor = host.current_anchor(sheet, &chart.anchor, chart.edit_as.as_deref(), chart.made);
        Ok(match anchor.unwrap_or_else(|| chart.anchor.clone()) {
            ChartAnchor::TwoCell { from, to } => {
                let (l, t) = corner(&from);
                let (r, b) = corner(&to);
                [l, t, r - l, b - t]
            }
            ChartAnchor::OneCell {
                from,
                width,
                height,
            } => {
                let (l, t) = corner(&from);
                [
                    l,
                    t,
                    width as f64 / EMU_PER_POINT,
                    height as f64 / EMU_PER_POINT,
                ]
            }
            ChartAnchor::Absolute {
                x,
                y,
                width,
                height,
            } => [
                x as f64 / EMU_PER_POINT,
                y as f64 / EMU_PER_POINT,
                width as f64 / EMU_PER_POINT,
                height as f64 / EMU_PER_POINT,
            ],
        })
    }
    /// `ChartObject.Left` and the others are Doubles holding a Single (dc-piw0 Q2: 50.7 reads
    /// back 50.7000007629395).
    fn chart_side(&self, target: &ObjectRef, call: &Call<'_>, side: Side) -> Reply {
        no_args(call)?;
        let part = Self::chart_token(target)?;
        self.read_host(target, |s, sheet, _| {
            Ok(AutoValue::R8(f64::from(
                Self::chart_rectangle(s, sheet, &part)?[side as usize] as f32,
            )))
        })
    }
    fn chart_put_side(&self, target: &ObjectRef, call: &Call<'_>, side: Side) -> Reply {
        let value = number(call.args.last().ok_or_else(geometry::bad_count)?)?;
        self.chart_frame(target, call, None, Some((side, value)))
    }
    pub(super) fn chart_object_left(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.chart_side(t, c, Side::Left)
    }
    pub(super) fn chart_object_top(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.chart_side(t, c, Side::Top)
    }
    pub(super) fn chart_object_width(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.chart_side(t, c, Side::Width)
    }
    pub(super) fn chart_object_height(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.chart_side(t, c, Side::Height)
    }
    pub(super) fn chart_object_put_left(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.chart_put_side(t, c, Side::Left)
    }
    pub(super) fn chart_object_put_top(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.chart_put_side(t, c, Side::Top)
    }
    pub(super) fn chart_object_put_width(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.chart_put_side(t, c, Side::Width)
    }
    pub(super) fn chart_object_put_height(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.chart_put_side(t, c, Side::Height)
    }
    pub(super) fn chart_object_chart(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(workbook, sheet, "Chart", ReportItem::Chart(part)))
    }
    pub(super) fn chart_object_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::Bool(self.real_chart(target, |c| !c.hidden)?))
    }
    pub(super) fn chart_object_put_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        self.set_chart_frame_visible(target, call, geometry::boolean(value)?)
    }

    fn set_chart_frame_visible(&self, target: &ObjectRef, call: &Call<'_>, visible: bool) -> Reply {
        let part = Self::chart_token(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let was_selected = !visible
                && session.selected_chart().is_some_and(|(s, p)| s == sheet && p == part);
            let receipt = session.execute(crate::SessionCommand::Command(
                WorkbookCommand::ChartFrameVisible {
                    sheet,
                    revision: session.host().revision().get(),
                    part: part.clone(),
                    visible,
                },
            ));
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(
                    format!("{}: {error:?}", call.label()),
                    "dc-oxh8w.3",
                ));
            }
            if was_selected && session.set_selected_chart(None) {
                self.runtime().announce_selection(self.actor(), meta.workbook);
                session.notify_active_chart(None, false);
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }
    pub(super) fn chart_object_select(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        if !call.arg(0).is_missing() && !geometry::boolean(call.arg(0))? {
            return Err(AutoError::not_modelled("ChartObject.Select Replace:=False", "dc-oxh8w.3"));
        }
        self.select_embedded_chart(target, false, None)
    }

    pub(super) fn chart_object_activate(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.select_embedded_chart(target, true, None)
    }

    /// The chart, as the source of an event.
    pub fn event_chart(&self, sheet: SheetId, part: &str) -> Result<ObjectRef, AutoError> {
        match report(self.workbook_identity()?, sheet, "Chart", ReportItem::Chart(part.to_owned())) {
            AutoValue::Object(chart) => Ok(chart),
            _ => unreachable!("a chart is an object"),
        }
    }

    /// Makes the chart of `target` the active one. `chosen` is the part of it that is selected then, and how its `Select`
    /// event names that; without it the chart object is.
    pub(super) fn select_embedded_chart(&self, target: &ObjectRef, activate: bool, chosen: Option<(&ObjectRef, Option<[i32; 3]>)>) -> Reply {
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let element = chosen.and_then(|(_, element)| element);
        // The handlers find it selected.
        let choose = || *self.runtime().app.selected_drawing.borrow_mut() = chosen.map(|(object, _)| (workbook, sheet, object.clone()));
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            let chart = session
                .host()
                .model()
                .definitions()
                .charts(sheet)
                .iter()
                .find(|chart| chart.part == part)
                .ok_or_else(|| AutoError::excel(424, "Object required"))?;
            if chart.hidden {
                return Err(AutoError::Status(0x8007_0057_u32 as i32));
            }
            if Self::session_active_sheet(session) != Some(sheet) {
                if !activate {
                    return Ok(AutoValue::Bool(true));
                }
                self.activate_in_session(session, sheet, "ChartObject", "Activate")?;
            }
            choose();
            if session.set_selected_chart(Some((sheet, part.clone()))) {
                self.runtime().announce_selection(self.actor(), workbook);
                self.context_changed(session);
            }
            session.notify_active_chart(element, true);
            Ok(if activate { AutoValue::Empty } else { AutoValue::Bool(true) })
        })
    }

    pub(super) fn chart_select(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        let (_, sheet, _) = Self::report_key(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            if !meta.chart_sheets.contains(&sheet) {
                return Err(AutoError::excel(1004, "Select method of Chart class failed"));
            }
            self.activate_in_session(session, sheet, "Chart", "Select")?;
            Ok(AutoValue::Empty)
        })
    }
    pub(super) fn chart_activate(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.with_write(|session| {
            let meta = self.metadata()?;
            self.validate(target, &meta)?;
            if !meta.chart_sheets.contains(&sheet) {
                return Err(AutoError::excel(
                    1004,
                    "Activate method of Chart class failed",
                ));
            }
            // As for a worksheet: a hidden sheet stays where it is.
            if Self::visible_sheet(session, sheet) {
                self.activate_in_session(session, sheet, "Chart", "Activate")?;
            }
            Ok(AutoValue::Empty)
        })
    }

    /// How the chart's series run, when it has any that name cells: true along rows (Q22).
    fn chart_orientation(session: &HostSession, sheet: SheetId, part: &str) -> Option<bool> {
        let chart = Self::charts_of(session, sheet)
            .into_iter()
            .find(|c| c.part == part)?;
        session
            .host()
            .chart_source_of(sheet, &chart)
            .map(|(rows, _)| rows)
    }
    /// `Chart.PlotBy` (Q22): xlRows (1) or xlColumns (2), as the chart's series run. A chart without series
    /// reads 0 when it was added over an automatic source (a cell with data selected) and xlRows (1) when none.
    pub(super) fn chart_plot_by(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::I4(self.plot_by_state(target)?))
    }
    fn plot_by_state(&self, target: &ObjectRef) -> Result<i32, AutoError> {
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        self.read_host(target, |s, _, _| {
            let chart = Self::charts_of(s, sheet)
                .into_iter()
                .find(|c| c.part == part)
                .ok_or_else(|| AutoError::excel(424, "Object required"))?;
            Ok(match s.host().chart_source_of(sheet, &chart) {
                Some((true, _)) => 1,
                Some((false, _)) => 2,
                None if chart.unique_next > 0 => 0,
                // The series the file has were taken away since it was opened (Excel 16.0.20729).
                None if s.host().loaded().model().definitions().charts(sheet).iter().any(|held| held.part == part && held.plots.iter().any(|plot| !plot.series.is_empty())) => 2,
                None => 1,
            })
        })
    }
    /// `Chart.PlotBy = value`: the chart's own source plotted the other way; a value that is not xlRows or xlColumns,
    /// or a chart that has no series and no orientation yet (PlotBy 0), fails the member (Q22 c07d). A chart without series
    /// that reads xlRows keeps it.
    pub(super) fn chart_put_plot_by(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let value = geometry::integer(call.args.last().ok_or_else(geometry::bad_count)?)?;
        let failed = || AutoError::excel(-2147467259, "Method 'PlotBy' of object '_Chart' failed");
        if !matches!(value, 1 | 2) {
            return Err(failed());
        }
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        let current = self.plot_by_state(target)?;
        let source = self.read_host(target, |s, _, _| {
            let chart = Self::charts_of(s, sheet)
                .into_iter()
                .find(|c| c.part == part)
                .ok_or_else(|| AutoError::excel(424, "Object required"))?;
            Ok(s.host()
                .chart_source_of(sheet, &chart)
                .map(|(_, area)| area))
        })?;
        let Some(area) = source else {
            return if current == 0 {
                Err(failed())
            } else {
                Ok(AutoValue::Empty)
            };
        };
        if i64::from(current) == value {
            return Ok(AutoValue::Empty);
        }
        self.command(call, |s| {
            let layout = chart_source::source_layout(s.host(), area, Some(value == 1), None);
            Ok(WorkbookCommand::ChartSource {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                area,
                rows: layout.rows,
                headers: layout.headers,
                categories: layout.categories,
            })
        })
    }
    pub(super) fn chart_type(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let kind = self
            .real_chart(target, |c| {
                let mut kinds = c.plots.iter().filter(|plot| !plot.series.is_empty() || c.plots.len() == 1).map(|plot| {
                    super::chart_groups::plot_type(plot, plot.series.iter().any(|series| super::chart_groups::marks(plot, series)))
                });
                let first = kinds.next()??;
                // Series of more than one type make a combination (xlCombination).
                Some(if kinds.all(|kind| kind == Some(first)) { first } else { -4111 })
            })?
            .ok_or_else(|| AutoError::not_modelled("Chart.ChartType of this chart", CHARTS))?;
        Ok(AutoValue::I4(kind))
    }
    pub(super) fn chart_put_type(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let xl = geometry::integer(call.args.last().ok_or_else(geometry::bad_count)?)?;
        // Excel: a value that is no XlChartType fails the member and leaves the type (Q3).
        if !is_xl_chart_type(xl) {
            return Err(AutoError::excel(
                -2147467259,
                "Method 'ChartType' of object '_Chart' failed",
            ));
        }
        let kinds = [(53, "column-percent"), (59, "bar-percent"), (63, "line-stacked"), (64, "line-percent"), (77, "area-percent"),
            (15, "bubble"), (-4151, "radar"), (81, "radar-markers"), (82, "radar-filled")];
        let kinds: Vec<_> = kinds.into_iter().chain(IN_SPACE).collect();
        if matches!(xl, 88 | 89) {
            // High, low and closing prices, with the opening ones before them for the second.
            if self.real_chart(target, |chart| chart.plots.iter().map(|plot| plot.series.len()).sum::<usize>())? as i64 != xl - 85 {
                return Err(AutoError::excel(-2147467259, "Method 'ChartType' of object '_Chart' failed"));
            }
            return self.design_chart(target, call, &[crate::ChartDesign::Kind("stock".into())]);
        }
        if matches!(xl, 92..=112) {
            // Columns and bars in space whose pillars are cylinders, cones or pyramids.
            let whole = [54, 55, 56, 60, 61, 62, -4100][(xl as usize - 92) % 7];
            let shape = ["cylinder", "cone", "pyramid"][(xl as usize - 92) / 7];
            self.invoke_named(target, "ChartType", InvokeKind::Put, &[AutoValue::I4(whole)])?;
            return self.change_chart(target, call, |chart| {
                chart.plots.iter_mut().for_each(|plot| drop(plot.settings.insert("shape".into(), shape.into())));
                // Unlike a chart of boxes, one of these is seen in perspective (Excel 16.0.20729).
                chart.settings.insert("view3D/rAngAx".into(), "0".into());
                Ok(())
            });
        }
        if matches!(xl, 69 | 70 | 80) {
            // The slices stand apart.
            let whole = match xl { 69 => 5, 70 => -4102, _ => -4120 };
            self.invoke_named(target, "ChartType", InvokeKind::Put, &[AutoValue::I4(whole)])?;
            return self.change_chart(target, call, |chart| {
                for series in chart.plots.iter_mut().flat_map(|plot| &mut plot.series) {
                    series.exploded = vec![(None, 25)];
                }
                Ok(())
            });
        }
        if matches!(xl, 68 | 71) && !self.real_chart(target, |chart| chart.looks.titled || chart.title.is_some() || chart.title_formula.is_some())? {
            // The name of its one series does not become the title, as it does for a pie alone (Excel 16.0.20729).
            self.change_chart(target, call, |chart| {
                chart.auto_title_deleted = true;
                Ok(())
            })?;
        }
        if let Some((_, kind)) = kinds.iter().find(|(known, _)| *known == xl) {
            return self.design_chart(target, call, &[crate::ChartDesign::Kind((*kind).into())]);
        }
        if matches!(xl, 72..=75) {
            // The points of a scatter chart, with lines between them.
            if !self.real_chart(target, |chart| chart.plots.iter().all(|plot| plot.kind == "scatterChart"))? {
                self.invoke_named(target, "ChartType", InvokeKind::Put, &[AutoValue::I4(-4169)])?;
            }
            return self.change_chart(target, call, |chart| {
                for series in chart.plots.iter_mut().filter(|plot| plot.kind == "scatterChart").flat_map(|plot| &mut plot.series) {
                    series.smooth = matches!(xl, 72 | 73);
                    (series.line.none, series.paint.no_line) = (false, false);
                    let width = series.line.width.or(series.paint.width).unwrap_or(38_100);
                    (series.line.width, series.paint.width) = (Some(width), Some(width));
                    let symbol = if matches!(xl, 73 | 75) { "none" } else { "auto" };
                    let marker = series.marker.get_or_insert_with(Default::default);
                    if (marker.symbol.as_deref() == Some("none")) != (symbol == "none") {
                        marker.symbol = Some(symbol.into());
                    }
                }
                Ok(())
            });
        }
        // Line charts with a mark at each point: the plain kind, then the marks.
        let marked = match xl {
            65 => Some((4, true)),
            66 => Some((63, true)),
            67 => Some((64, true)),
            4 if self.real_chart(target, |c| c.plots.first().is_some_and(|plot| plot.kind == "lineChart"))? => Some((4, false)),
            _ => None,
        };
        let xl = match marked {
            Some((plain, true)) => {
                self.invoke_named(target, "ChartType", InvokeKind::Put, &[AutoValue::I4(plain)])?;
                return self.design_chart(target, call, &[crate::ChartDesign::Markers(true)]);
            }
            Some((plain, false)) => {
                self.design_chart(target, call, &[crate::ChartDesign::Markers(false)])?;
                i64::from(plain)
            }
            None => xl,
        };
        let (kind, stacked) = chart_kind(xl)?;
        // Between bars, slices and points, and for a chart of several plots, the chart is made anew from its cells.
        let family = |kind: &str| match kind {
            "pie" | "doughnut" | "pieChart" | "doughnutChart" => 1,
            "scatter" | "scatterChart" => 2,
            "column" | "bar" | "line" | "area" | "barChart" | "lineChart" | "areaChart" => 0,
            _ => 3,
        };
        let apart = self.real_chart(target, |c| {
            !matches!(c.plots.as_slice(), [plot] if family(&plot.kind) == family(kind)) || family(kind) == 1 && c.plots[0].series.len() > 1
        })?;
        if apart {
            let kind = if stacked { format!("{kind}-stacked") } else { kind.to_owned() };
            return self.design_chart(target, call, &[crate::ChartDesign::Kind(kind)]);
        }
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        self.command(call, |s| {
            Ok(WorkbookCommand::ChartType {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                plot: 0,
                kind: kind.into(),
                stacked,
            })
        })
    }
    /// Whether the chart shows a title: one it holds, or the automatic title of a chart with a
    /// single series that has not had its title removed.
    pub(super) fn shows_title(c: &calc_doc_model::Chart) -> bool {
        crate::chart_design::shows_title(c)
    }
    pub(super) fn chart_plot_visible_only(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.real_chart(target, |chart| {
            if chart.plots.iter().any(|plot| plot.kind.starts_with("cx:")) {
                return Err(AutoError::not_modelled("Chart.PlotVisibleOnly for ChartEx", "dc-oxh8w.3"));
            }
            Ok(AutoValue::Bool(chart.plot_visible_only))
        })?
    }
    pub(super) fn chart_put_plot_visible_only(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        let visible_only = geometry::boolean(value)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        self.command(call, |s| {
            Ok(WorkbookCommand::ChartPlotVisibleOnly {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                visible_only,
            })
        })
    }
    pub(super) fn chart_has_title(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::Bool(self.real_chart(target, Self::shows_title)?))
    }
    pub(super) fn chart_put_has_title(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let on = geometry::boolean(call.args.last().ok_or_else(geometry::bad_count)?)?;
        if on == self.real_chart(target, Self::shows_title)? {
            return Ok(AutoValue::Empty);
        }
        // Switching a title on shows "Chart Title" until ChartTitle.Text sets another.
        let title = on.then(|| "Chart Title".to_owned());
        self.chart_properties(target, call, Some(title), None)
    }
    fn chart_properties(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        title: Option<Option<String>>,
        legend: Option<bool>,
    ) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        self.command(call, |s| {
            Ok(WorkbookCommand::ChartProperties {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                set_title: title.is_some(),
                title: title.clone().flatten(),
                legend,
            })
        })
    }
    pub(super) fn chart_title(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(
            workbook,
            sheet,
            "ChartTitle",
            ReportItem::ChartTitle(part),
        ))
    }
    pub(super) fn chart_has_legend(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::Bool(
            self.real_chart(target, |c| c.legend.is_some())?,
        ))
    }
    pub(super) fn chart_put_has_legend(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let on = geometry::boolean(call.args.last().ok_or_else(geometry::bad_count)?)?;
        self.chart_properties(target, call, None, Some(on))
    }
    /// Excel: a chart without a title has no `ChartTitle` to read or write (dc-piw0 Q3).
    fn no_title() -> AutoError {
        AutoError::excel(-2147024809, "This object has no title.")
    }
    pub(super) fn chart_title_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let chart = self.real_chart(target, |c| c.clone())?;
        // An automatic title is a series' name, or "Chart Title".
        let text = match chart.title.clone() {
            // The cell it shows may say something else than the file saved, which may have saved no text.
            saved if chart.title_formula.is_some() => {
                Some(self.read_host(target, |s, _, _| Ok(s.host().shown_chart_title(sheet, &chart)))?.or(saved).unwrap_or_default())
            }
            Some(title) => Some(title),
            None if Self::shows_title(&chart) => {
                Some(match chart.title_series() {
                    Some(series) => self.read_host(target, |s, _, _| {
                        Ok(s.host().series_display_name(sheet, series, 0))
                    })?,
                    None => "Chart Title".to_owned(),
                })
            }
            None => None,
        };
        text.map(|t| AutoValue::text(&t)).ok_or_else(Self::no_title)
    }
    pub(super) fn chart_title_put_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let text = text_arg(call.args.last().ok_or_else(geometry::bad_count)?)?;
        if !self.real_chart(target, Self::shows_title)? {
            return Err(Self::no_title());
        }
        if text.chars().count() > 255 {
            return Err(AutoError::excel(
                -2147467259,
                "Method 'Text' of object 'ChartTitle' failed",
            ));
        }
        // A recorded macro lets a title show a cell with `=Sheet1!R1C1`. A text that names no cell leaves
        // the title empty (Excel 16.0.20729).
        if text.starts_with('=') {
            if self.link_title(target, call, &text).is_ok() {
                return Ok(AutoValue::Empty);
            }
            return self.chart_properties(target, call, Some(Some(String::new())), None);
        }
        self.chart_properties(target, call, Some(Some(text)), None)
    }
    /// `Chart.SetSourceData(Source, PlotBy)`: the chart's series become those of the range, in
    /// rows when PlotBy is xlRows (1) and in columns when xlColumns (2). Without PlotBy Excel
    /// plots along the side the data leaves fewer points for (`source_by_rows`), a table's range
    /// by columns (dc-piw0 Q6, Q21), a square source on a chart that has series in the orientation they have (Q22). The label rows and columns of the source become series
    /// names and categories (`source_blocks`). A single empty cell leaves the chart without series.
    pub(super) fn chart_set_source(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let part = Self::chart_token(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let failed = || {
            AutoError::excel(
                -2147417848,
                "Method 'SetSourceData' of object '_Chart' failed",
            )
        };
        if !matches!(call.arg(0), AutoValue::Object(_)) {
            return Err(failed());
        }
        let range = self.source_range(target, call.arg(0), sheet)?;
        if range.area_count() != 1 {
            return Err(AutoError::excel(1004, ""));
        }
        let area = range.areas()[0];
        let explicit = match call.arg(1) {
            AutoValue::Missing => None,
            other => Some(geometry::integer(other)? == 1),
        };
        self.command(call, |s| {
            let kept = Self::chart_orientation(s, sheet, &part);
            // A chart from a file keeps the side its series run along (Excel 16.0.20729).
            let from_file = Self::charts_of(s, sheet).iter().any(|chart| chart.part == part && crate::chart::from_file(s.host(), chart));
            let explicit = explicit.or(kept.filter(|_| from_file));
            let layout = chart_source::source_layout(s.host(), area, explicit, kept);
            Ok(WorkbookCommand::ChartSource {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                area,
                rows: layout.rows,
                headers: layout.headers,
                categories: layout.categories,
            })
        })
    }
    // --- series ---------------------------------------------------------------------------------

    pub(super) fn chart_series_collection(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        self.real_chart(target, |_| ())?;
        let collection = report(
            workbook,
            sheet,
            "SeriesCollection",
            ReportItem::SeriesCollection(part),
        );
        if call.arg(0).is_missing() {
            return Ok(collection);
        }
        let AutoValue::Object(collection) = collection else {
            return Err(geometry::type_mismatch());
        };
        self.series_item(&collection, call)
    }
    fn collection_series(
        &self,
        target: &ObjectRef,
        full: bool,
    ) -> Result<Vec<(usize, calc_doc_model::ChartSeries)>, AutoError> {
        // A chart group's collection holds its own.
        let group = match &target.key {
            ObjectKey::Report { item: ReportItem::ChartGroup(_, plot), .. } => Some(*plot as usize),
            _ => None,
        };
        self.real_chart_in(target, |host, sheet, chart| {
            let origin = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
            let layouts = host.chart_source_layouts(chart.plot_visible_only);
            let held: Vec<_> = chart.plots.iter().enumerate().flat_map(|(at, plot)| plot.series.iter().map(move |series| (at, series))).collect();
            chart.series_order().into_iter().map(|place| (place, held[place]))
                .filter(|(_, (at, _))| group.is_none_or(|group| group == *at))
                .map(|(place, (_, series))| (place, series))
                .filter(|(_, series)| {
                    (full || !series.filtered)
                        && host.series_source_visible(series, origin, layouts.as_ref())
                })
                .map(|(place, series)| (place, series.clone()))
                .collect()
        })
    }

    pub(super) fn series_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::I4(self.collection_series(target, false)?.len() as i32))
    }

    /// `SeriesCollection(Index or Name)`: out of range is 1004 "Parameter not valid" (Q3).
    pub(super) fn series_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.series_collection_item(target, call, false)
    }

    pub(super) fn chart_full_series_collection(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        if !call.arg(0).is_missing() {
            return self.full_series_item(target, call);
        }
        self.real_chart(target, |_| ())?;
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        if Descriptor::get().id("FullSeriesCollection").is_none() {
            return Err(AutoError::not_modelled(
                "Chart.FullSeriesCollection without Index (awaiting FullSeriesCollection descriptor)",
                "dc-oxh8w.3",
            ));
        }
        Ok(report(workbook, sheet, "FullSeriesCollection", ReportItem::FullSeriesCollection(part)))
    }

    pub(super) fn full_series_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::I4(self.collection_series(target, true)?.len() as i32))
    }

    pub(super) fn full_series_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.series_collection_item(target, call, true)
    }

    fn series_collection_item(&self, target: &ObjectRef, call: &Call<'_>, full: bool) -> Reply {
        let [index] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let series = self.collection_series(target, full)?;
        let place = match index {
            AutoValue::Text(name) => {
                let name = name.to_string_lossy();
                let order = self.real_chart(target, |chart| chart.series_order())?;
                let numbers: Vec<_> = series.iter().map(|(place, _)| order.iter().position(|at| at == place).unwrap_or(*place)).collect();
                let place = self.read_host(target, |s, _, _| {
                    Ok(series.iter().zip(&numbers).find(|((_, series), number)| {
                        s.host().series_display_name(sheet, series, **number) == name
                    }).map(|((place, _), _)| *place))
                })?;
                if full && place.is_none() {
                    return Err(AutoError::Status(0x8002_0003_u32 as i32));
                }
                place
            }
            value => usize::try_from(geometry::integer(value)?).ok()
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| series.get(index).map(|(place, _)| *place)),
        }.ok_or_else(|| AutoError::excel(1004, "Parameter not valid"))?;
        let key = self.real_chart(target, |chart| Self::series_key(chart, place))?;
        Ok(report(workbook, sheet, "Series", ReportItem::Series(part, key)))
    }
    pub(super) fn series_is_filtered(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (_, series) = self.series_at(target)?;
        Ok(AutoValue::Bool(series.filtered))
    }
    pub(super) fn series_put_is_filtered(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else {
            return Err(geometry::bad_count());
        };
        let filtered = geometry::boolean(value)?;
        let (place, _) = self.series_at(target)?;
        let part = Self::chart_token(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.command(call, |s| {
            Ok(WorkbookCommand::ChartSeriesFiltered {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                series_place: place as u32,
                filtered,
            })
        })
    }
    /// A sheet name as Excel writes it in a formula: quoted only when it has to be.
    fn excel_reference(canonical: &str) -> String {
        crate::chart::excel_reference(canonical)
    }
    /// What a macro holds a series by: its own number in the chart (`c:idx`), which stays when the series moves to
    /// another plot. In a chart whose file gives two series one number, the place says which.
    pub(super) fn series_key(chart: &calc_doc_model::Chart, place: usize) -> u32 {
        let index = |at: usize| chart.plots.iter().flat_map(|plot| &plot.series).nth(at).map(|series| series.index);
        match index(place) {
            Some(own) if own < BY_PLACE && chart.plots.iter().flat_map(|plot| &plot.series).filter(|series| series.index == own).count() == 1 => own,
            _ => BY_PLACE | place as u32,
        }
    }

    /// The place, counted over all plots, of the series a macro holds by `key`.
    pub(super) fn series_place(chart: &calc_doc_model::Chart, key: u32) -> Result<usize, AutoError> {
        let gone = || AutoError::excel(424, "Object required");
        let mut series = chart.plots.iter().flat_map(|plot| &plot.series);
        if key & BY_PLACE != 0 {
            let place = (key & !BY_PLACE) as usize;
            return series.nth(place).map(|_| place).ok_or_else(gone);
        }
        series.position(|series| series.index == key).ok_or_else(gone)
    }

    /// The key of the series an object denotes or belongs to.
    pub(super) fn held_series(target: &ObjectRef) -> Result<u32, AutoError> {
        let ObjectKey::Report {
            item:
                ReportItem::Series(_, place)
                | ReportItem::DataLabels(_, place)
                | ReportItem::DataLabel(_, place, _)
                | ReportItem::SeriesInterior(_, place)
                | ReportItem::SeriesBorder(_, place)
                | ReportItem::Points(_, place)
                | ReportItem::Point(_, place, _)
                | ReportItem::Trendlines(_, place)
                | ReportItem::Trendline(_, place, _)
                | ReportItem::ErrorBars(_, place)
                | ReportItem::ChartPaint(_, calc_object_model::Paint::Series(place) | calc_object_model::Paint::Point(place, _), _),
            ..
        } = &target.key
        else {
            return Err(geometry::type_mismatch());
        };
        Ok(*place)
    }

    pub(super) fn series_location(
        chart: &calc_doc_model::Chart,
        mut place: usize,
    ) -> Result<(usize, usize), AutoError> {
        for (index, plot) in chart.plots.iter().enumerate() {
            if place < plot.series.len() {
                return Ok((index, place));
            }
            place -= plot.series.len();
        }
        Err(AutoError::excel(424, "Object required"))
    }

    pub(super) fn series_at(
        &self,
        target: &ObjectRef,
    ) -> Result<(usize, calc_doc_model::ChartSeries), AutoError> {
        let key = Self::held_series(target)?;
        self.real_chart(target, |chart| {
            let place = Self::series_place(chart, key)?;
            let (plot, index) = Self::series_location(chart, place)?;
            Ok((place, chart.plots[plot].series[index].clone()))
        })?
    }
    /// The number, from zero, that Excel gives the series at `place` among the chart's series.
    pub(super) fn series_number(&self, target: &ObjectRef, place: usize) -> Result<usize, AutoError> {
        self.real_chart(target, |chart| chart.series_order().into_iter().position(|at| at == place).unwrap_or(place))
    }
    pub(super) fn series_name_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (place, series) = self.series_at(target)?;
        let place = self.series_number(target, place)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let name = self.read_host(target, |s, _, _| {
            Ok(s.host().series_display_name(sheet, &series, place))
        })?;
        Ok(AutoValue::text(&name))
    }
    /// The kind of the plot that a series is drawn in.
    fn series_kind(&self, target: &ObjectRef) -> Result<String, AutoError> {
        let key = Self::held_series(target)?;
        self.real_chart_in(target, |_, _, chart| {
            let (plot, _) = Self::series_location(chart, Self::series_place(chart, key)?)?;
            Ok(chart.plots[plot].kind.clone())
        })?
    }
    /// `Series.Formula`.
    pub(super) fn series_formula(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (place, series) = self.series_at(target)?;
        let place = self.series_number(target, place)?;
        let mut formula = crate::chart::series_formula(&series, place + 1);
        // A bubble series names its sizes too. Without any, Excel 16.0.20729 writes one lone bracket.
        if self.series_kind(target)? == "bubbleChart" {
            let sizes = crate::chart::sizes_text(&series);
            formula.truncate(formula.len() - 1);
            formula = format!("{formula},{})", if sizes.is_empty() { "{" } else { &sizes });
        }
        Ok(AutoValue::text(&formula))
    }
    /// `Series.Values` / `Series.XValues`: the points the series reads now (cells' values), as a
    /// one-dimensional, 1-based array; a series without the data answers Empty.
    fn series_points(&self, target: &ObjectRef, call: &Call<'_>, values: bool) -> Reply {
        no_args(call)?;
        let key = Self::held_series(target)?;
        let result = self.real_chart_in(target, |host, sheet, chart| {
            let place = Self::series_place(chart, key)?;
            let (plot, index) = Self::series_location(chart, place)?;
            let series = &chart.plots[plot].series[index];
            let origin = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
            let layouts = host.chart_source_layouts(chart.plot_visible_only);
            let read = |data: &Option<ChartData>| data.as_ref().map(|data| host.chart_data_values(data, origin, layouts.as_ref()).0);
            // As Range.Value2 does: a program must not take a result that is missing for an empty cell.
            let own = if values { &series.values } else { &series.categories };
            if let Some(formula) = own.as_ref().and_then(|data| data.formula.as_deref()) && host.chart_reads_refused(formula, origin) {
                return Err(AutoError::not_modelled("a chart series over a cell whose formula DNA Calc could not calculate", "dc-oxh8w.3"));
            }
            if values {
                return Ok(read(&series.values));
            }
            // A series without names has those of the first one, or its points are counted: in text along X values
            // (Excel 16.0.20729).
            let along = matches!(chart.plots[plot].kind.as_str(), "scatterChart" | "bubbleChart");
            let count = read(&series.values).map_or(0, |points| points.len());
            let counted = || (1..=count).map(|at| Some(if along { CalcValue::text(calc_value::ExcelText::from_interop_assignment(&at.to_string())) } else { CalcValue::number(at as f64) })).collect();
            let shared = || chart.plots[plot].series.first().filter(|_| !along).and_then(|first| read(&first.categories)).map(|mut names| {
                names.resize(count, None);
                names
            });
            // Numbers that stand in the formula itself are texts here (Excel 16.0.20729).
            let written = || {
                let data = series.categories.as_ref().filter(|data| data.formula.is_none() && data.numeric)?;
                Some(data.cache.iter().map(|point| point.as_ref().map(|point| CalcValue::text(calc_value::ExcelText::from_interop_assignment(point)))).collect())
            };
            // Names in several lines of cells are one text for each point, the outermost name first.
            let joined = || {
                let (leaves, outer) = host.category_levels(series, origin, layouts.as_ref()).filter(|_| !along)?;
                Some(leaves.values.iter().enumerate().map(|(at, leaf)| {
                    let above = outer.iter().rev().filter_map(|level| level.get(at).cloned().flatten());
                    let names: Vec<_> = above.chain(leaf.as_ref().map(crate::chart::text_of)).collect();
                    (!names.is_empty()).then(|| CalcValue::text(calc_value::ExcelText::from_interop_assignment(&names.join(" "))))
                }).collect())
            };
            Ok(Some(written().or_else(joined).or_else(|| read(&series.categories)).or_else(shared).unwrap_or_else(counted)))
        })??;
        let points = result.unwrap_or_default();
        let values = points
            .iter()
            .map(|p| match p {
                None => Ok(AutoValue::Empty),
                Some(v) => auto_value(v),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(AutoValue::Array(Box::new(AutoArray::vector(1, values))))
    }
    pub(super) fn series_values_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.series_points(target, call, true)
    }
    pub(super) fn series_xvalues_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.series_points(target, call, false)
    }
    /// Replace the series source through the same chart edit as the chart controls.
    fn series_points_put(&self, target: &ObjectRef, call: &Call<'_>, values: bool) -> Reply {
        let (place, _) = self.series_at(target)?;
        let part = Self::chart_token(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let arg = call.args.last().ok_or_else(geometry::bad_count)?;
        let literal = |array: &AutoArray| {
            self.read_host(target, |session, _, _| literal_series_source(array, values, &session.host().entry_environment()))
        };
        let (reference, source) = match arg {
            AutoValue::Object(_) => {
                let range = self.source_range(target, arg, sheet)?;
                if range.area_count() != 1 {
                    return Err(AutoError::excel(1004, ""));
                }
                (Some(range.areas()[0]), None)
            }
            AutoValue::Text(text) => {
                let text = text.to_string_lossy();
                match written_list(&text) {
                    // None at all.
                    None if text.is_empty() && values => (None, Some(ChartSeriesSource::Literal(ChartData::default()))),
                    None if text.is_empty() => (None, Some(ChartSeriesSource::Reference(String::new()))),
                    Some(mut list) => {
                        // A text among the values counts as nothing, also one that reads as a number.
                        for text in list.iter_mut().filter(|item| values && matches!(item, AutoValue::Text(_))) {
                            *text = AutoValue::R8(0.0);
                        }
                        (None, Some(literal(&AutoArray::vector(1, list))?))
                    }
                    None => {
                        let areas = written_areas(&text);
                        // `J1:J3` without its sheet is an error (Excel 16.0.20729).
                        if areas.iter().any(|area| !area.contains('!')) {
                            return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
                        }
                        let areas = areas
                            .into_iter()
                            .map(|area| Ok(self.reference_in_a1(&format!("={area}"))?.trim_start_matches('=').to_owned()))
                            .collect::<Result<Vec<_>, AutoError>>()?;
                        let text = if let [area] = areas.as_slice() { format!("={area}") } else { format!("=({})", areas.join(",")) };
                        (None, Some(ChartSeriesSource::Reference(text)))
                    }
                }
            }
            AutoValue::Array(array) => (None, Some(literal(array)?)),
            // `Values = 5`
            AutoValue::I2(_) | AutoValue::I4(_) | AutoValue::R4(_) | AutoValue::R8(_) => {
                (None, Some(literal(&AutoArray::vector(1, vec![arg.clone()]))?))
            }
            _ => {
                return Err(AutoError::not_modelled(
                    "Series.Values/XValues put of this type",
                    CHARTS,
                ));
            }
        };
        self.command(call, |s| {
            let source = match (&reference, &source) {
                (Some(area), _) => {
                    let name = s
                        .host()
                        .model()
                        .sheet_by_id(area.sheet())
                        .map(|x| x.name().text().to_string_lossy())
                        .ok_or_else(geometry::type_mismatch)?;
                    let qualifier = format!("'{}'!", name.replace('\'', "''"));
                    let cells = geometry::address(&ReferenceLike::area(*area), AddressOptions::default(), None)?;
                    ChartSeriesSource::Reference(format!("{qualifier}{cells}"))
                }
                (None, Some(ChartSeriesSource::Reference(text))) if !text.is_empty() => {
                    let origin = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
                    let found = |cells: &str| matches!(s.host().resolve_reference_text(origin, cells), crate::ReferenceTarget::Area(_));
                    if !written_areas(text).iter().all(|cells| found(cells)) {
                        return Err(AutoError::excel(1004, ""));
                    }
                    ChartSeriesSource::Reference(text.clone())
                }
                (None, Some(source)) => source.clone(),
                _ => return Err(geometry::type_mismatch()),
            };
            let chart = Self::charts_of(s, sheet)
                .into_iter()
                .find(|c| c.part == part)
                .ok_or_else(|| AutoError::excel(424, "Object required"))?;
            let (plot, index) = Self::series_location(&chart, place)?;
            let series_index = chart.plots[plot].series[index].index;
            let (categories, values) = if values {
                (None, Some(source))
            } else {
                (Some(source), None)
            };
            Ok(WorkbookCommand::ChartSeries {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                plot: plot as u32,
                series: Some(series_index),
                name: None,
                categories,
                values,
                remove: false,
            })
        })
    }
    pub(super) fn series_values_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.series_points_put(target, call, true)
    }
    pub(super) fn series_xvalues_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.series_points_put(target, call, false)
    }
    pub(super) fn series_plot_order(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let key = Self::held_series(target)?;
        self.real_chart_in(target, |host, sheet, chart| {
            let place = Self::series_place(chart, key)?;
            let (plot, index) = Self::series_location(chart, place)?;
            let series = &chart.plots[plot].series;
            let origin = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
            let layouts = host.chart_source_layouts(chart.plot_visible_only);
            let shown = |entry: &calc_doc_model::ChartSeries| {
                !entry.filtered && host.series_source_visible(entry, origin, layouts.as_ref())
            };
            // Excel numbers visible series within each chart group and gives filtered series zero.
            let order = if shown(&series[index]) {
                1 + series[..index].iter().filter(|entry| shown(entry)).count()
            } else { 0 };
            Ok(AutoValue::I4(order as i32))
        })?
    }

    /// Which of a plot's series count for `PlotOrder`: those that a filter or a hidden column leaves out do not.
    fn counted_series(host: &crate::HostState, sheet: SheetId, chart: &calc_doc_model::Chart, plot: usize) -> Vec<bool> {
        let origin = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
        let layouts = host.chart_source_layouts(chart.plot_visible_only);
        chart.plots[plot].series.iter()
            .map(|entry| !entry.filtered && host.series_source_visible(entry, origin, layouts.as_ref())).collect()
    }

    /// Moves the series so that it is the `rank`th of those that count in its plot.
    fn move_series_to(&self, target: &ObjectRef, call: &Call<'_>, rank: usize) -> Reply {
        let key = Self::held_series(target)?;
        let counted = self.real_chart_in(target, |host, sheet, chart| {
            let (plot, _) = Self::series_location(chart, Self::series_place(chart, key)?)?;
            Ok::<_, AutoError>(Self::counted_series(host, sheet, chart, plot))
        })??;
        self.change_chart(target, call, |chart| {
            let (plot, from) = Self::series_location(chart, Self::series_place(chart, key)?)?;
            let others = counted.iter().enumerate().filter(|(at, _)| *at != from);
            // Behind the ones that come before it, which moved up when it left.
            let to = others.enumerate().filter(|(_, (_, counts))| **counts).map(|(at, _)| at + 1)
                .take(rank - 1).last().unwrap_or(0);
            if to != from {
                chart.move_series(plot, from, to);
            }
            Ok(())
        })
    }

    /// `Series.PlotOrder`: the place among the series of the same chart group (Excel 16.0.20729, EventQuestions `po_*`).
    pub(super) fn series_put_plot_order(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let rank = usize::try_from(super::geometry::integer(super::chart_parts::one(call)?)?).unwrap_or(0);
        let key = Self::held_series(target)?;
        let count = self.real_chart_in(target, |host, sheet, chart| {
            let (plot, _) = Self::series_location(chart, Self::series_place(chart, key)?)?;
            Ok::<_, AutoError>(Self::counted_series(host, sheet, chart, plot).into_iter().filter(|counts| *counts).count())
        })??;
        if !(1..=count).contains(&rank) {
            return Err(AutoError::excel(1004, "Parameter not valid"));
        }
        self.move_series_to(target, call, rank)
    }

    /// The number a `SERIES` formula gives counts the series of every group; one past the last is the last.
    pub(super) fn series_renumber(&self, target: &ObjectRef, call: &Call<'_>, number: usize) -> Reply {
        let key = Self::held_series(target)?;
        let rank = self.real_chart_in(target, |host, sheet, chart| {
            let own = Self::series_place(chart, key)?;
            let (plot, _) = Self::series_location(chart, own)?;
            let first = chart.plots[..plot].iter().map(|plot| plot.series.len()).sum::<usize>();
            let counted = Self::counted_series(host, sheet, chart, plot);
            let others = chart.series_order().into_iter().filter(|place| *place != own);
            Ok::<_, AutoError>(1 + others.take(number - 1)
                .filter(|place| place.checked_sub(first).is_some_and(|at| counted.get(at) == Some(&true))).count())
        })??;
        self.move_series_to(target, call, rank)
    }

    // --- ActiveX controls and embedded objects ---------------------------------------------------

    /// The worksheet's ActiveX controls and embedded objects, from the bottom of the drawing. The project of an open
    /// workbook answers for its running controls before these members do (calc-vba `calcforms::ole_member`).
    fn ole_objects_of(session: &HostSession, sheet: SheetId) -> Vec<&Shape> {
        let host = session.host();
        let shapes = host.shapes(sheet);
        // An embedded object and its hidden shape in the drawing have one identifier.
        let mut seen = std::collections::BTreeSet::new();
        host.drawing_order(sheet)
            .into_iter()
            .filter_map(|item| match item {
                crate::DrawingItem::Shape(id) if seen.insert(id) => shapes.iter().find(|shape| {
                    shape.id == id && (shape.control.is_some() || matches!(shape.kept.as_deref(), Some("ActiveX control" | "OLE object")))
                }),
                _ => None,
            })
            .collect()
    }
    fn is_ole_object(target: &ObjectRef, shape: &Shape) -> bool {
        match &target.key {
            ObjectKey::Report { item: ReportItem::OleObject(name), .. } => shape.name.eq_ignore_ascii_case(name),
            ObjectKey::Report { item: ReportItem::PlacedControl(id), .. } => shape.id == *id,
            _ => false,
        }
    }
    /// What `OLEObjects` gives for `shape`.
    pub(super) fn ole_item(shape: &Shape) -> ReportItem {
        let by_number = shape.control.is_some() || shape.made && shape.kept.is_some();
        if by_number { ReportItem::PlacedControl(shape.id) } else { ReportItem::OleObject(shape.name.clone()) }
    }
    pub(super) fn ole_object<T>(&self, target: &ObjectRef, read: impl Fn(usize, &Shape) -> T) -> Result<T, AutoError> {
        self.read_host(target, |session, sheet, _| {
            let objects = Self::ole_objects_of(session, sheet);
            let at = objects.iter().position(|shape| Self::is_ole_object(target, shape));
            at.map(|at| read(at, objects[at])).ok_or_else(|| AutoError::excel(424, "Object required"))
        })
    }
    /// The same object as a member of `Shapes`.
    pub(super) fn ole_shape(&self, target: &ObjectRef) -> Result<ObjectRef, AutoError> {
        let id = self.ole_object(target, |_, shape| shape.id)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let AutoValue::Object(shape) = report(workbook, sheet, "Shape", ReportItem::Shape(id)) else {
            return Err(geometry::type_mismatch());
        };
        Ok(shape)
    }
    pub(super) fn ole_objects_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.read_host(target, |session, sheet, _| Ok(AutoValue::I4(Self::ole_objects_of(session, sheet).len() as i32)))
    }
    /// `OLEObjects(Index)` by place or name; 1004 for one that is not there.
    pub(super) fn ole_objects_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let (workbook, _, _) = Self::report_key(target)?;
        self.read_host(target, |session, sheet, _| {
            let objects = Self::ole_objects_of(session, sheet);
            let found = match call.arg(0) {
                AutoValue::Text(name) => {
                    let name = name.to_string_lossy();
                    objects.iter().find(|shape| shape.name.eq_ignore_ascii_case(&name))
                }
                other => usize::try_from(geometry::integer(other)? - 1).ok().and_then(|at| objects.get(at)),
            };
            let found = found
                .ok_or_else(|| AutoError::excel(1004, "Unable to get the OLEObjects property of the Worksheet class"))?;
            Ok(report(workbook, sheet, "OLEObject", Self::ole_item(found)))
        })
    }
    pub(super) fn ole_object_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.ole_object(target, |_, shape| AutoValue::text(&shape.name))
    }
    pub(super) fn ole_object_index(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.ole_object(target, |at, _| AutoValue::I4(at as i32 + 1))
    }
    pub(super) fn ole_object_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.ole_object(target, |_, shape| AutoValue::Bool(!shape.hidden))
    }
    pub(super) fn ole_object_top_left_cell(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.shape_top_left_cell(&self.ole_shape(target)?, call)
    }
    /// Excel gives the place of these objects as a Double, and a shape's as a Single.
    pub(super) fn ole_object_left(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.shape_left(&self.ole_shape(target)?, call).map(double)
    }
    pub(super) fn ole_object_top(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.shape_top(&self.ole_shape(target)?, call).map(double)
    }
    pub(super) fn ole_object_width(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.shape_width(&self.ole_shape(target)?, call).map(double)
    }
    pub(super) fn ole_object_height(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.shape_height(&self.ole_shape(target)?, call).map(double)
    }

    // --- shapes ---------------------------------------------------------------------------------

    pub(super) fn shape_id_of(target: &ObjectRef) -> Result<u32, AutoError> {
        match &target.key {
            ObjectKey::Report {
                item:
                    ReportItem::Shape(id)
                    | ReportItem::TextFrame2(id)
                    | ReportItem::TextRange2(id)
                    | ReportItem::ShapeTextPart(id, _)
                    | ReportItem::FillFormat(id)
                    | ReportItem::LineFormat(id)
                    | ReportItem::ConnectorFormat(id)
                    | ReportItem::Adjustments(id)
                    | ReportItem::ColorFormat(id, _)
                | ReportItem::ShapeLook(id, _),
                ..
            } => Ok(*id),
            _ => Err(geometry::type_mismatch()),
        }
    }
    pub(super) fn shape_of(session: &HostSession, sheet: SheetId, id: u32) -> Result<Shape, AutoError> {
        fn within(shapes: &[Shape], id: u32) -> Option<&Shape> {
            shapes.iter().find_map(|shape| if shape.id == id { Some(shape) } else { within(&shape.children, id) })
        }
        within(&session.host().shapes_beside(sheet, id), id)
            .cloned()
            .ok_or_else(|| AutoError::excel(424, "Object required"))
    }
    pub(super) fn shape_command(&self, target: &ObjectRef, call: &Call<'_>, change: ShapeChange) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        self.command(call, |s| {
            Ok(WorkbookCommand::Shape {
                sheet,
                revision: s.host().revision().get(),
                change: change.clone(),
            })
        })
    }
    pub(super) fn control_of(session: &HostSession, sheet: SheetId, id: u32) -> Result<&FormControl, AutoError> {
        session.host().model().definitions().controls(sheet).iter()
            .find(|control| control.id == id)
            .ok_or_else(|| AutoError::excel(424, "Object required"))
    }

    fn control_id(target: &ObjectRef) -> Option<u32> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::FormControl(id), .. } => Some(*id),
            _ => None,
        }
    }

    /// The default Forms button name uses its ID within its drawing's 1024-ID block.
    pub(super) fn control_matches(control: &FormControl, name: &str) -> bool {
        if control.name.eq_ignore_ascii_case(name) {
            return true;
        }
        if control.kind != "Button" {
            return false;
        }
        let mut words = name.split_whitespace();
        let Some(first) = words.next() else { return false };
        let number = if first.eq_ignore_ascii_case("Button") { words.next() } else { Some(first) };
        words.next().is_none() && number.and_then(|number| number.parse::<u32>().ok()) == Some(control.id % 1024)
    }

    /// Excel's Shapes collection includes charts and Forms controls.
    pub(super) fn shapes_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.read_host(target, |s, sheet, item| Ok(AutoValue::I4(match item {
            ReportItem::ChartShapes(part) => s.host().shapes_in_chart(sheet, part).len(),
            _ => s.host().drawing_order(sheet).len() + super::note_shapes::boxes(s.host(), sheet).len(),
        } as i32)))
    }
    /// `Shapes(Index or Name)`: an index counts the drawing's objects from its bottom. Excel's errors
    /// (dc-piw0 Q3): both a name and an index that are not there are -2147024809, with different
    /// descriptions.
    pub(super) fn shapes_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let (workbook, _, _) = Self::report_key(target)?;
        self.read_host(target, |s, sheet, item| {
            if let ReportItem::ChartShapes(part) = item {
                let shapes = s.host().shapes_in_chart(sheet, part);
                let (found, why) = match call.arg(0) {
                    AutoValue::Text(name) => {
                        let name = name.to_string_lossy();
                        (shapes.iter().find(|shape| shape.name.eq_ignore_ascii_case(&name)), "The item with the specified name wasn't found.")
                    }
                    other => {
                        let at = usize::try_from(geometry::integer(other)? - 1).ok();
                        (at.and_then(|at| shapes.get(at)), "The index into the specified collection is out of bounds.")
                    }
                };
                let id = found.ok_or_else(|| AutoError::excel(-2147024809, why))?.id;
                return Ok(report(workbook, sheet, "Shape", ReportItem::Shape(id)));
            }
            let definitions = s.host().model().definitions();
            let charts = definitions.charts(sheet);
            let controls = definitions.controls(sheet);
            // Some files carry a hidden DrawingML caption shape with the control's ID.
            let shapes = || s.host().shapes(sheet).iter().filter(|shape| {
                !controls.iter().any(|control| control.id == shape.id)
            });
            let item = match call.arg(0) {
                AutoValue::Text(name) => {
                    let name = name.to_string_lossy();
                    charts
                        .iter()
                        .find(|c| c.name.eq_ignore_ascii_case(&name))
                        .map(|c| ReportItem::ChartShape(c.part.clone()))
                        .or_else(|| {
                            shapes().find(|x| x.name.eq_ignore_ascii_case(&name)).map(|x| ReportItem::Shape(x.id))
                        })
                        .or_else(|| controls.iter().find(|control| Self::control_matches(control, &name))
                            .map(|control| ReportItem::FormControl(control.id)))
                        // An object in a group is found by its name; the box of a note has the name Excel gives it.
                        .or_else(|| shapes().flat_map(within).find(|child| child.name.eq_ignore_ascii_case(&name)).map(|child| ReportItem::Shape(child.id)))
                        .or_else(|| {
                            let boxes = super::note_shapes::boxes(s.host(), sheet);
                            let at = name.get(..8).filter(|start| start.eq_ignore_ascii_case("Comment ")).and_then(|_| name[8..].parse::<usize>().ok())?;
                            boxes.get(at.checked_sub(1)?).map(|cell| ReportItem::Note(*cell, calc_object_model::NotePart::Box))
                        })
                        .ok_or_else(|| {
                            AutoError::excel(
                                -2147024809,
                                "The item with the specified name wasn't found.",
                            )
                        })?
                }
                other => {
                    let n = usize::try_from(geometry::integer(other)? - 1).ok();
                    n.and_then(|n| s.host().drawing_order(sheet).get(n).copied())
                    .map(|item| match item {
                        crate::DrawingItem::Chart(at) => ReportItem::ChartShape(charts[at].part.clone()),
                        crate::DrawingItem::Shape(id) => ReportItem::Shape(id),
                        crate::DrawingItem::Control(id) => ReportItem::FormControl(id),
                    })
                    // The boxes of the notes are counted after what is drawn.
                    .or_else(|| {
                        let at = n?.checked_sub(s.host().drawing_order(sheet).len())?;
                        let boxes = super::note_shapes::boxes(s.host(), sheet);
                        boxes.get(at).map(|cell| ReportItem::Note(*cell, calc_object_model::NotePart::Box))
                    })
                    .ok_or_else(|| {
                        AutoError::excel(
                            -2147024809,
                            "The index into the specified collection is out of bounds.",
                        )
                    })?
                }
            };
            Ok(report(workbook, sheet, "Shape", item))
        })
    }
    /// `Shapes.AddChart2(Style, Type, Left, Top, Width, Height, NewLayout)`: a chart with a title
    /// and no legend, over the data region of the selection when it holds data (Q6). Without a
    /// place Excel uses the visible window's: 520.8749, 169.125, 360 by 216 on the measured
    /// machine (Q2; window-dependent, so only a default here).
    /// `Shapes.AddChart2`, or `AddChart` with its look of before Excel 2013: no title, the legend at the right.
    pub(super) fn shapes_add_chart2(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let old = call.member.name == "AddChart";
        let first = usize::from(!old);
        let (workbook, sheet, item) = Self::report_key(target)?;
        if matches!(item, ReportItem::ChartShapes(_)) {
            return Err(AutoError::not_modelled(format!("{} in a chart", call.label()), SHAPES));
        }
        let xl = match call.arg(first) {
            AutoValue::Missing => -1,
            other => geometry::integer(other)?,
        };
        // The kinds that the chart commands do not make at once are made of columns or lines first.
        let (kind, stacked, then) = match chart_kind(if xl == -1 { 51 } else { xl }) {
            Ok((kind, stacked)) => (kind, stacked, None),
            Err(_) if matches!(xl, 53 | 59 | 63..=67 | 77 | 81 | 82 | -4151) => ("column", false, Some(xl)),
            Err(_) if matches!(xl, 69 | 70 | 80) || IN_SPACE.iter().any(|(known, _)| *known == xl) => ("column", false, Some(xl)),
            Err(_) if matches!(xl, 72..=75) => ("scatter", false, Some(xl)),
            Err(error) => return Err(error),
        };
        let kind = if stacked { format!("{kind}-stacked") } else { kind.to_owned() };
        let defaults = [520.8749, 169.125, 360.0, 216.0];
        let mut place = defaults;
        for (i, slot) in place.iter_mut().enumerate() {
            if !call.arg(first + 1 + i).is_missing() {
                *slot = number(call.arg(first + 1 + i))?;
            }
        }
        let mut data = None;
        self.command(call, |s| {
            data = Self::selection_data(s, sheet);
            Ok(WorkbookCommand::ChartCreateEmpty {
                sheet,
                revision: s.host().revision().get(),
                kind: kind.clone(),
                place: place.map(Points::new),
                title: (!old).then(|| "Chart Title".into()),
                legend: data.is_some(),
                unique_start: 0,
            })
        })?;
        let part = self.newest_chart(target)?;
        if let Some(area) = data {
            self.command(call, |s| {
                let layout = chart_source::source_layout(s.host(), area, None, None);
                Ok(WorkbookCommand::ChartSource {
                    sheet,
                    revision: s.host().revision().get(),
                    part: part.clone(),
                    area,
                    rows: layout.rows,
                    headers: layout.headers,
                    categories: layout.categories,
                })
            })?;
        }
        let AutoValue::Object(chart) = report(workbook, sheet, "Chart", ReportItem::Chart(part.clone())) else { return Err(busy()) };
        if let Some(kind) = then {
            self.invoke_named(&chart, "ChartType", InvokeKind::Put, &[AutoValue::I4(kind as i32)])?;
        }
        let style = if old { 2 } else if call.arg(0).is_missing() { -1 } else { geometry::integer(call.arg(0))? };
        self.style_new_chart(&chart, call, style)?;
        Ok(report(
            workbook,
            sheet,
            "Shape",
            ReportItem::ChartShape(part),
        ))
    }
    /// How many series Excel's automatic source gives a chart made over `area` (Q18): a region of text
    /// alone is one series; otherwise the data rows or columns, a label row or column left out.
    pub(super) fn automatic_series(session: &HostSession, area: GridArea) -> u32 {
        let model = session.host().model();
        let all_text = (0..area.row_count()).all(|r| {
            (0..area.column_count()).all(|c| {
                CellKey::new(
                    area.sheet(),
                    area.first().row() + r,
                    area.first().column() + c,
                )
                .ok()
                .and_then(|at| model.cell(at))
                .is_none_or(|cell| matches!(cell, crate::CellInput::Text(_)))
            })
        });
        if all_text {
            return 1;
        }
        let layout = chart_source::source_layout(session.host(), area, None, None);
        if layout.rows {
            area.row_count() - u32::from(layout.categories)
        } else {
            area.column_count() - u32::from(layout.categories)
        }
    }
    /// The data a chart made from the selection plots.
    pub(super) fn selection_data(session: &HostSession, sheet: SheetId) -> Option<GridArea> {
        let selection = session.selection();
        // A workbook nobody selected in has its first cell selected, as Excel opens one.
        let area = match selection.areas.first() {
            Some(area) => *area,
            None => GridArea::cell(selection.active.unwrap_or(CellKey::new(sheet, 1, 1).ok()?)),
        };
        (area.sheet() == sheet).then(|| chart_source::data_region(session.host(), area)).flatten()
    }
    fn add_shape(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        kind: ShapeKind,
        geometry_name: &str,
        rect: [f64; 4],
        flips: (bool, bool),
        base_name: Option<&str>,
    ) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let [left, top, width, height] = rect;
        // Excel: a negative size is 1004 and makes no shape; zero is accepted (dc-piw0 Q2).
        if width < 0.0 || height < 0.0 {
            return Err(AutoError::excel(
                1004,
                "The specified value is out of range.",
            ));
        }
        let mut id = None;
        self.command(call, |s| {
            let (own, next) = Self::next_shape(s, target)?;
            id = Some(own);
            Ok(WorkbookCommand::Shape {
                sheet,
                revision: s.host().revision().get(),
                change: Self::on_drawing(target, ShapeChange::Add {
                    kind,
                    geometry: geometry_name.into(),
                    left: Points::new(left),
                    top: Points::new(top),
                    width: Points::new(width),
                    height: Points::new(height),
                    flips,
                    name: base_name.map(|name| format!("{name} {}", next - 1)),
                }),
            })
        })?;
        let id = id.ok_or_else(busy)?;
        Ok(report(workbook, sheet, "Shape", ReportItem::Shape(id)))
    }
    /// What the next shape of the drawing `target` goes by, and its number in that drawing.
    pub(super) fn next_shape(session: &HostSession, target: &ObjectRef) -> Result<(u32, u32), AutoError> {
        let (_, sheet, item) = Self::report_key(target)?;
        let ReportItem::ChartShapes(part) = item else {
            let next = session.host().next_drawing_id(sheet);
            return Ok((next, next));
        };
        let next = session.host().next_in_chart(sheet, &part);
        let own = crate::chart_shapes::id_in(&part, next).ok_or_else(|| AutoError::not_modelled("a shape in this chart", SHAPES))?;
        Ok((own, next))
    }

    /// The number of the next shape beside the shape `id`.
    pub(super) fn next_beside(session: &HostSession, sheet: SheetId, id: u32) -> Result<u32, AutoError> {
        match crate::chart_shapes::place_of(id) {
            None => Ok(session.host().next_drawing_id(sheet)),
            Some((part, _)) => crate::chart_shapes::id_in(&part, session.host().next_in_chart(sheet, &part))
                .ok_or_else(|| AutoError::not_modelled("a shape in this chart", SHAPES)),
        }
    }

    /// The change that puts an object on the drawing `target`: a sheet's or a chart's.
    pub(super) fn on_drawing(target: &ObjectRef, change: ShapeChange) -> ShapeChange {
        match &target.key {
            ObjectKey::Report { item: ReportItem::ChartShapes(part), .. } => ShapeChange::InChart { part: part.clone(), change: Box::new(change) },
            _ => change,
        }
    }

    fn rect_args(call: &Call<'_>, first: usize) -> Result<[f64; 4], AutoError> {
        if call.args.len() != first + 4 {
            return Err(geometry::bad_count());
        }
        let mut rect = [0.0; 4];
        for (i, slot) in rect.iter_mut().enumerate() {
            *slot = number(call.arg(first + i))?;
        }
        Ok(rect)
    }
    /// `Shapes.AddShape(Type, Left, Top, Width, Height)`.
    pub(super) fn shapes_add_shape(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let rect = Self::rect_args(call, 1)?;
        let asked = geometry::integer(call.arg(0))?;
        let Some((_, geometry_name, name)) = super::drawing_facts::AUTO_SHAPES.iter().find(|(number, _, _)| *number == asked) else {
            return Err(AutoError::excel(1004, "The specified value is out of range."));
        };
        self.add_shape(
            target,
            call,
            ShapeKind::Shape,
            geometry_name,
            rect,
            (false, false),
            Some(name),
        )
    }
    /// `Shapes.AddTextbox(Orientation, Left, Top, Width, Height)`: horizontal text boxes.
    pub(super) fn shapes_add_textbox(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let rect = Self::rect_args(call, 1)?;
        if geometry::integer(call.arg(0))? != 1 {
            return Err(AutoError::not_modelled(
                "Shapes.AddTextbox vertical orientation",
                SHAPES,
            ));
        }
        self.add_shape(
            target,
            call,
            ShapeKind::TextBox,
            "rect",
            rect,
            (false, false),
            None,
        )
    }
    /// A line from (x1, y1) to (x2, y2): its rectangle is the corners', flipped as drawn.
    fn line_rect(a: [f64; 4]) -> ([f64; 4], (bool, bool)) {
        let [x1, y1, x2, y2] = a;
        (
            [x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs()],
            (x1 > x2, y1 > y2),
        )
    }
    /// `Shapes.AddLine(BeginX, BeginY, EndX, EndY)`.
    pub(super) fn shapes_add_line(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (rect, flips) = Self::line_rect(Self::rect_args(call, 0)?);
        self.add_shape(target, call, ShapeKind::Connector, "line", rect, flips, None)
    }
    /// `Shapes.AddConnector(Type, BeginX, BeginY, EndX, EndY)`: straight, elbow and curved.
    /// The adjust handles are dc-zjsg.5.
    pub(super) fn shapes_add_connector(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (rect, flips) = Self::line_rect(Self::rect_args(call, 1)?);
        // Excel names the straight one "Straight Arrow Connector N" and saves `straightConnector1` (Q0, Q1), and the
        // elbow "Elbow Connector N"; the curved one is by the same rule.
        let (geometry_name, name) = match geometry::integer(call.arg(0))? {
            1 => ("straightConnector1", None),
            2 => ("bentConnector3", Some("Elbow Connector")),
            3 => ("curvedConnector3", Some("Curved Connector")),
            _ => return Err(AutoError::excel(1004, "The specified value is out of range.")),
        };
        self.add_shape(
            target,
            call,
            ShapeKind::Connector,
            geometry_name,
            rect,
            flips,
            name,
        )
    }
    /// The chart part when the shape object is a chart in `Shapes`.
    fn chart_shape_part(target: &ObjectRef) -> Option<String> {
        match &target.key {
            ObjectKey::Report {
                item: ReportItem::ChartShape(part),
                ..
            } => Some(part.clone()),
            _ => None,
        }
    }
    pub(super) fn shape_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if Self::chart_shape_part(target).is_some() {
            return self.chart_object_name(target, call);
        }
        if let Some(id) = Self::control_id(target) {
            return self.read_host(target, |s, sheet, _| Ok(AutoValue::text(&Self::control_of(s, sheet, id)?.name)));
        }
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            Ok(AutoValue::text(&Self::shape_of(s, sheet, id)?.name))
        })
    }
    pub(super) fn shape_put_name(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if Self::chart_shape_part(target).is_some() {
            return self.chart_object_put_name(target, call);
        }
        if let Some(id) = Self::control_id(target) {
            let name = text_arg(call.args.last().ok_or_else(geometry::bad_count)?)?;
            return self.change_control(target, call, id, |control| {
                control.name.clone_from(&name);
                Ok(())
            });
        }
        let id = Self::shape_id_of(target)?;
        let name = text_arg(call.args.last().ok_or_else(geometry::bad_count)?)?;
        // Excel: an empty name is out of range; a name another shape has is accepted (Q3).
        if name.is_empty() {
            return Err(AutoError::excel(
                -2147024809,
                "The specified value is out of range.",
            ));
        }
        self.shape_command(target, call, ShapeChange::Name { id, name })
    }

    pub(super) fn shape_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let hidden = if Self::chart_shape_part(target).is_some() {
            self.real_chart(target, |chart| chart.hidden)?
        } else if let Some(id) = Self::control_id(target) {
            self.read_host(target, |session, sheet, _| Ok(Self::control_of(session, sheet, id)?.hidden))?
        } else {
            let id = Self::shape_id_of(target)?;
            self.read_host(target, |session, sheet, _| {
                Ok(Self::shape_of(session, sheet, id)?.hidden)
            })?
        };
        Ok(AutoValue::I4(if hidden { 0 } else { -1 }))
    }

    pub(super) fn shape_put_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let visible = drawing_visible_argument(call)?;
        if Self::chart_shape_part(target).is_some() {
            return self.set_chart_frame_visible(target, call, visible);
        }
        if let Some(id) = Self::control_id(target) {
            let (_, sheet, _) = Self::report_key(target)?;
            return self.command(call, |session| {
                Self::control_of(session, sheet, id)?;
                Ok(WorkbookCommand::FormControlVisibility { sheet, id, visible })
            });
        }
        let id = Self::shape_id_of(target)?;
        self.shape_command(target, call, ShapeChange::Visibility { id, visible })
    }

    pub(super) fn shape_id(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if let Some(part) = Self::chart_shape_part(target) {
            return self
                .real_chart_in(target, |host, sheet, chart| host.chart_identity(sheet, chart))?
                .map(|id| AutoValue::I4(id as i32))
                .ok_or_else(|| {
                    AutoError::not_modelled(
                        format!("Shape.ID of the chart {part} the file holds"),
                        CHARTS,
                    )
                });
        }
        if let Some(id) = Self::control_id(target) {
            return self.read_host(target, |s, sheet, _| Ok(AutoValue::I4(Self::control_of(s, sheet, id)?.id as i32)));
        }
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            Ok(AutoValue::I4(Self::shape_of(s, sheet, id)?.id as i32))
        })
    }
    /// `Shape.ZOrderPosition`: the shape's index in `Shapes` (Excel 16.0.20625, dc-jfzn3).
    pub(super) fn shape_z_order_position(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::chart_shape_part(target);
        let control = Self::control_id(target);
        let shape = Self::shape_id_of(target).ok();
        self.read_host(target, |s, sheet, _| {
            if let Some((part, _)) = shape.and_then(crate::chart_shapes::place_of) {
                let at = s.host().shapes_in_chart(sheet, &part).iter().position(|held| Some(held.id) == shape);
                return at.map(|at| AutoValue::I4(at as i32 + 1)).ok_or_else(|| AutoError::excel(424, "Object required"));
            }
            let charts = s.host().model().definitions().charts(sheet);
            let at = s.host().drawing_order(sheet).into_iter().position(|item| match item {
                crate::DrawingItem::Chart(at) => part.as_deref() == Some(&*charts[at].part),
                crate::DrawingItem::Shape(id) => shape == Some(id),
                crate::DrawingItem::Control(id) => control == Some(id),
            });
            at.map(|at| AutoValue::I4(at as i32 + 1)).ok_or_else(|| AutoError::excel(424, "Object required"))
        })
    }
    pub(super) fn shape_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if Self::chart_shape_part(target).is_some() {
            return self.delete_drawing(target, call, &self.shape_name(target, &call.with(Vec::new()))?);
        }
        if let Some(id) = Self::control_id(target) {
            return self.drop_control(target, call, id);
        }
        let id = Self::shape_id_of(target)?;
        // A shape that is gone is Excel's "Object required" (424), also when deleted twice (Q3).
        self.read_host(target, |s, sheet, _| {
            Self::shape_of(s, sheet, id).map(|_| ())
        })?;
        self.shape_command(target, call, ShapeChange::Delete { id })
    }
    fn shape_side(&self, target: &ObjectRef, call: &Call<'_>, side: Side) -> Reply {
        no_args(call)?;
        self.read_host(target, |session, sheet, _| {
            let rectangle = Self::shape_rectangle(session, sheet, target)?;
            Ok(single(rectangle[side as usize]))
        })
    }

    pub(super) fn shape_rectangle(
        session: &HostSession,
        sheet: SheetId,
        target: &ObjectRef,
    ) -> Result<[f64; 4], AutoError> {
        if let Some(part) = Self::chart_shape_part(target) {
            return Self::chart_rectangle(session, sheet, &part);
        }
        let host = session.host();
        let (left, top, width, height) = if let Some(id) = Self::control_id(target) {
            host.control_rectangle(sheet, Self::control_of(session, sheet, id)?)
        } else {
            let place = host.object_rectangle(sheet, Self::shape_id_of(target)?);
            return place.ok_or_else(|| AutoError::excel(424, "Object required"));
        };
        Ok([left, top, width, height])
    }

    /// Where a running control is that code moved or sized: its drawing object is still where it was.
    pub(super) fn moved_control(&self, target: &ObjectRef) -> Result<Option<[f64; 4]>, AutoError> {
        let Ok(id) = Self::shape_id_of(target) else { return Ok(None) };
        let (_, sheet, _) = Self::report_key(target)?;
        let name = self.read_host(target, |session, sheet, _| {
            Ok(Self::shape_of(session, sheet, id).ok().filter(|shape| shape.kept.is_some()).map(|shape| shape.name))
        })?;
        Ok(name.and_then(|name| self.host.moved_control(sheet, &name)))
    }

    /// A shape in a chart lies on no cells.
    pub(super) fn not_in_chart(target: &ObjectRef, call: &Call<'_>) -> Result<(), AutoError> {
        match Self::shape_id_of(target).ok().and_then(crate::chart_shapes::place_of) {
            Some(_) => {
                let _ = call;
                Err(AutoError::excel(1004, "Application-defined or object-defined error"))
            }
            None => Ok(()),
        }
    }
    pub(super) fn shape_top_left_cell(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let moved = self.moved_control(target)?;
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled("Shape.TopLeftCell inside a worksheet invocation", SHAPES));
            };
            Self::not_in_chart(target, call)?;
            let [left, top, _, _] = moved.map_or_else(|| Self::shape_rectangle(session, sheet, target), Ok)?;
            if left < 0.0 || top < 0.0 {
                return Err(AutoError::not_modelled("Shape.TopLeftCell outside the worksheet", SHAPES));
            }
            let point = session.host().point_at(sheet, left, top);
            let cell = CellKey::new(sheet, point.row + 1, point.column + 1)
                .map_err(|_| geometry::type_mismatch())?;
            self.acquire(access, &ReferenceLike::area(GridArea::cell(cell)), RangeAxis::Cells)
        })
    }
    fn shape_put_side(&self, target: &ObjectRef, call: &Call<'_>, side: Side) -> Reply {
        if Self::chart_shape_part(target).is_some() {
            return self.chart_put_side(target, call, side);
        }
        if Self::control_id(target).is_some() {
            return self.control_put_side(target, call, side);
        }
        let id = Self::shape_id_of(target)?;
        let mut value = number(call.args.last().ok_or_else(geometry::bad_count)?)?;
        // Before the sheet's edge is at it (Excel 16.0.20729).
        if matches!(side, Side::Left | Side::Top) && crate::chart_shapes::place_of(id).is_none() {
            value = value.max(0.0);
        }
        let [left, top, mut width, mut height] = rectangle_with(side, value);
        // An object that keeps its proportions takes its other side along.
        if matches!(side, Side::Width | Side::Height) {
            let (locked, held) = self.read_host(target, |session, sheet, _| {
                Ok((Self::shape_of(session, sheet, id)?.lock_aspect, Self::shape_rectangle(session, sheet, target)?))
            })?;
            let (own, other) = if matches!(side, Side::Width) { (held[2], held[3]) } else { (held[3], held[2]) };
            if locked && own > 0.0 {
                let other = Some(Points::new(other * value / own));
                if matches!(side, Side::Width) { height = other } else { width = other }
            }
        }
        self.shape_command(
            target,
            call,
            ShapeChange::Place {
                id,
                left,
                top,
                width,
                height,
            },
        )
    }
    pub(super) fn shape_left(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_side(t, c, Side::Left)
    }
    pub(super) fn shape_top(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_side(t, c, Side::Top)
    }
    pub(super) fn shape_width(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_side(t, c, Side::Width)
    }
    pub(super) fn shape_height(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_side(t, c, Side::Height)
    }
    pub(super) fn shape_put_left(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_put_side(t, c, Side::Left)
    }
    pub(super) fn shape_put_top(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_put_side(t, c, Side::Top)
    }
    pub(super) fn shape_put_width(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_put_side(t, c, Side::Width)
    }
    pub(super) fn shape_put_height(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_put_side(t, c, Side::Height)
    }
    fn shape_child(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        interface: &str,
        make: fn(u32) -> ReportItem,
    ) -> Reply {
        no_args(call)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            Self::shape_of(s, sheet, id).map(|_| ())
        })?;
        Ok(report(workbook, sheet, interface, make(id)))
    }
    pub(super) fn shape_adjustments(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_child(t, c, "Adjustments", ReportItem::Adjustments)
    }
    /// The shape's adjust values by name, those it doesn't state as its preset has them.
    fn adjustments(&self, target: &ObjectRef) -> Result<(String, Vec<(String, i64)>), AutoError> {
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let shape = Self::shape_of(s, sheet, id)?;
            // The standard's file has no upArrow; it is a downArrow upside down.
            let geometry = shape.geometry.map(|own| if own == "upArrow" { "downArrow".to_owned() } else { own });
            // Drawn from points: nothing to adjust.
            let Some(geometry) = geometry else { return Ok((String::new(), Vec::new())) };
            let preset = calc_doc_model::preset_geometry::preset(&geometry, &shape.adjust)
                .ok_or_else(|| AutoError::not_modelled(format!("Adjustments of the preset {geometry}"), SHAPES))?;
            let values = preset.adjust.into_iter()
                .map(|(name, formula)| (name, formula.strip_prefix("val ").and_then(|value| value.parse().ok()).unwrap_or(0)));
            Ok((geometry, values.collect()))
        })
    }
    pub(super) fn adjustments_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::I4(self.adjustments(target)?.1.len() as i32))
    }
    /// The place of the asked adjust value among all of the shape, and its unit: one share is 100000 in the file, one
    /// degree 60000 (Excel 16.0.20625, a shape of each preset with angles).
    fn adjustment(&self, target: &ObjectRef, call: &Call<'_>) -> Result<(usize, Vec<(String, i64)>, AdjustUnit), AutoError> {
        let (geometry, values) = self.adjustments(target)?;
        let index = geometry::integer(call.arg(0))?;
        let at = usize::try_from(index).ok().and_then(|index| index.checked_sub(1))
            .ok_or_else(|| AutoError::excel(-2_147_024_809, "The index into the specified collection is out of bounds."))?;
        if at >= values.len() {
            return Err(AutoError::excel(5, "Invalid procedure call or argument"));
        }
        let angles: &[usize] = match geometry.as_str() {
            "arc" | "blockArc" | "pie" | "chord" => &[0, 1],
            "circularArrow" | "leftCircularArrow" | "leftRightCircularArrow" => &[1, 2, 3],
            "mathNotEqual" => &[1],
            _ => &[],
        };
        let unit = if angles.contains(&at) { AdjustUnit::Degrees } else { AdjustUnit::Share };
        Ok((at, values, unit))
    }
    pub(super) fn adjustment_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        let (at, values, unit) = self.adjustment(target, call)?;
        let value = values[at].1 as f64;
        Ok(AutoValue::R4(match unit {
            AdjustUnit::Share => value / 100_000.0,
            // From -180, which it never gives, to 180.
            AdjustUnit::Degrees => match (value / 60_000.0).rem_euclid(360.0) {
                angle if angle > 180.0 => angle - 360.0,
                angle => angle,
            },
        } as f32))
    }
    pub(super) fn adjustment_put_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 2 {
            return Err(geometry::bad_count());
        }
        let (at, mut adjust, unit) = self.adjustment(target, call)?;
        let value = number(call.arg(1))?;
        adjust[at].1 = match unit {
            AdjustUnit::Share => value * 100_000.0,
            AdjustUnit::Degrees => value.rem_euclid(360.0) * 60_000.0,
        }
        .round() as i64;
        let id = Self::shape_id_of(target)?;
        self.shape_command(target, call, ShapeChange::Adjust { id, adjust })
    }
    pub(super) fn shape_text_frame(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_child(t, c, "TextFrame2", ReportItem::TextFrame2)
    }
    pub(super) fn shape_fill(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_child(t, c, "FillFormat", ReportItem::FillFormat)
    }
    pub(super) fn shape_line(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_child(t, c, "LineFormat", ReportItem::LineFormat)
    }
    pub(super) fn shape_connector_format(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_child(t, c, "ConnectorFormat", ReportItem::ConnectorFormat)
    }
    pub(super) fn frame_text_range(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.shape_child(t, c, "TextRange2", ReportItem::TextRange2)
    }
    /// The shape's text as Excel gives it: paragraphs joined by a line feed (dc-piw0 Q8: "a" and
    /// "b" typed with vbCr read back as "a" LF "b").
    pub(super) fn range_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if let Some(part) = self.part_text(target) {
            return part;
        }
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let shape = Self::shape_of(s, sheet, id)?;
            Ok(AutoValue::text(&shape.text.unwrap_or_default().join("\n")))
        })
    }
    pub(super) fn range_put_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let id = Self::shape_id_of(target)?;
        let text = text_arg(call.args.last().ok_or_else(geometry::bad_count)?)?;
        if Self::part_of_text(target).is_some() {
            return self.put_part_text(target, call, &text);
        }
        self.shape_command(target, call, ShapeChange::Text { id, text })
    }
    fn colour_child(&self, target: &ObjectRef, call: &Call<'_>, line: bool) -> Reply {
        no_args(call)?;
        if Self::chart_paint_of(target).is_some() {
            return self.paint_next(target, call);
        }
        let (workbook, sheet, item) = Self::report_key(target)?;
        if let ReportItem::ShapeTextColour(..) = item {
            return Ok(report(workbook, sheet, "ColorFormat", item));
        }
        let id = Self::shape_id_of(target)?;
        Ok(report(
            workbook,
            sheet,
            "ColorFormat",
            ReportItem::ColorFormat(id, line),
        ))
    }
    pub(super) fn fill_colour(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.colour_child(t, c, false)
    }
    pub(super) fn line_colour(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.colour_child(t, c, true)
    }
    pub(super) fn colour_rgb(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(paint) = Self::paint_of(target) {
            return self.paint_color(target, call, paint);
        }
        if Self::chart_paint_of(target).is_some() {
            return self.chart_line_get(target, call);
        }
        if let Some(reply) = self.text_colour_member(target, call) {
            return reply;
        }
        no_args(call)?;
        if self.lacks_colour(target)? {
            return Ok(AutoValue::I4(i32::MIN));
        }
        let colour = self.look_colour(target)?;
        self.read_host(target, |s, _, _| {
            let shown = crate::shape_colour::resolve(&colour, s.host().theme_colours());
            let shown = shown.ok_or_else(|| AutoError::not_modelled("ColorFormat.RGB of a colour no theme gives", SHAPES))?;
            Ok(AutoValue::I4(colour_to_rgb(shown.rgb) as i32))
        })
    }
    pub(super) fn colour_put_rgb(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(paint) = Self::paint_of(target) {
            return self.paint_put_color(target, call, paint);
        }
        if Self::chart_paint_of(target).is_some() {
            return self.chart_line_put(target, call);
        }
        if let Some(reply) = self.text_colour_member(target, call) {
            return reply;
        }
        let colour = rgb_to_colour(geometry::integer(
            call.args.last().ok_or_else(geometry::bad_count)?,
        )?)?;
        self.put_look_colour(target, call, colour)
    }
    pub(super) fn line_weight(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if Self::chart_paint_of(target).is_some() {
            return self.chart_line_get(target, call);
        }
        no_args(call)?;
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            match Self::shape_of(s, sheet, id)?.line.weight {
                Some(w) => Ok(single(w as f64 / EMU_PER_POINT)),
                None if Self::shape_of(s, sheet, id).is_ok_and(|shape| shape.line.hidden || !Self::shape_has_outline(&shape)) => Ok(AutoValue::R4(super::shape_styles::UNSET)),
                None => Ok(single(Self::style_weight(s, &Self::shape_of(s, sheet, id)?) as f64 / EMU_PER_POINT)),
            }
        })
    }

    fn shape_has_outline(shape: &Shape) -> bool {
        shape.line.colour.is_some()
            || match &shape.style {
                Some(style) => style.line.index != 0 && style.line.colour.is_some(),
                None => matches!(shape.kind, ShapeKind::Shape | ShapeKind::Connector),
            }
    }

    pub(super) fn line_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if Self::chart_paint_of(target).is_some() {
            return self.chart_line_get(target, call);
        }
        no_args(call)?;
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |session, sheet, _| {
            let shape = Self::shape_of(session, sheet, id)?;
            let visible = !shape.line.hidden && Self::shape_has_outline(&shape);
            Ok(AutoValue::I4(if visible { -1 } else { 0 }))
        })
    }

    pub(super) fn line_put_visible(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if Self::chart_paint_of(target).is_some() {
            return self.chart_line_put(target, call);
        }
        let id = Self::shape_id_of(target)?;
        let visible = drawing_visible_argument(call)?;
        let (_, sheet, _) = Self::report_key(target)?;
        self.command(call, |session| {
            let shape = Self::shape_of(session, sheet, id)?;
            if visible && !Self::shape_has_outline(&shape) {
                return Err(AutoError::not_modelled(
                    "LineFormat.Visible without an outline colour",
                    SHAPES,
                ));
            }
            let mut line = shape.line;
            line.hidden = !visible;
            Ok(WorkbookCommand::Shape {
                sheet,
                revision: session.host().revision().get(),
                change: ShapeChange::Line { id, line },
            })
        })
    }

    pub(super) fn line_put_weight(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if Self::chart_paint_of(target).is_some() {
            return self.chart_line_put(target, call);
        }
        let id = Self::shape_id_of(target)?;
        let weight = number(call.args.last().ok_or_else(geometry::bad_count)?)?;
        if !(0.0..=1584.0).contains(&weight) {
            return Err(AutoError::excel(1004, ""));
        }
        let (_, sheet, _) = Self::report_key(target)?;
        self.command(call, |s| {
            let mut line = Self::shape_of(s, sheet, id)?.line;
            line.weight = Some((weight * EMU_PER_POINT).round() as i64);
            Ok(WorkbookCommand::Shape {
                sheet,
                revision: s.host().revision().get(),
                change: ShapeChange::Line { id, line },
            })
        })
    }
    /// `Shape.Type`: msoChart 3, msoAutoShape 1, msoTextBox 17, msoLine 9 (a line; a connector
    /// is an auto shape, Q0).
    pub(super) fn shape_type(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if Self::chart_shape_part(target).is_some() {
            return Ok(AutoValue::I4(3));
        }
        if let Some(id) = Self::control_id(target) {
            return self.read_host(target, |s, sheet, _| {
                Self::control_of(s, sheet, id)?;
                Ok(AutoValue::I4(8))
            });
        }
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let shape = Self::shape_of(s, sheet, id)?;
            Ok(AutoValue::I4(
                match (shape.kind, shape.geometry.as_deref()) {
                    (ShapeKind::TextBox, _) => 17,
                    (ShapeKind::Picture, _) if shape.media.as_ref().is_some_and(|media| media.link.is_some()) => 11,
                    // msoOLEControlObject
                    (ShapeKind::Picture, _) if shape.kept.as_deref() == Some("ActiveX control") => 12,
                    (ShapeKind::Picture, _) => 13,
                    (ShapeKind::Group, _) => 6,
                    (ShapeKind::Slicer, _) => 25,
                    (ShapeKind::Connector, Some("line")) => 9,
                    // msoFreeform
                    (ShapeKind::Shape, None) if shape.custom_geometry.is_some() => 5,
                    // msoCallout: the callouts with a line, not the speech bubbles.
                    (_, Some(preset)) if ["allout1", "allout2", "allout3"].iter().any(|end| preset.ends_with(end)) => 2,
                    _ => 1,
                },
            ))
        })
    }
    pub(super) fn shape_form_control_type(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let id = Self::control_id(target).ok_or_else(|| AutoError::not_modelled(call.label(), SHAPES))?;
        self.read_host(target, |s, sheet, _| {
            let control = Self::control_of(s, sheet, id)?;
            let kind = match control.kind.as_str() {
                "Button" => 0,
                "CheckBox" => 1,
                "Drop" => 2,
                "EditBox" => 3,
                "GBox" => 4,
                "Label" => 5,
                "List" => 6,
                "Radio" => 7,
                "Scroll" => 8,
                "Spin" => 9,
                _ => return Err(AutoError::not_modelled(call.label(), SHAPES)),
            };
            Ok(AutoValue::I4(kind))
        })
    }

    /// `Shape.AutoShapeType`: msoShapeRectangle 1, rounded rectangle 5, oval 9; -2 (mixed) for
    /// connectors, lines and charts.
    pub(super) fn shape_auto_shape_type(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if Self::chart_shape_part(target).is_some() {
            return Ok(AutoValue::I4(-2));
        }
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let shape = Self::shape_of(s, sheet, id)?;
            Ok(AutoValue::I4(
                match (shape.kind, shape.geometry.as_deref()) {
                    (ShapeKind::Connector, _) => -2,
                    // msoShapeNotPrimitive
                    (_, None) if shape.custom_geometry.is_some() => 138,
                    (_, None) => 1,
                    (_, Some(other)) => {
                        if let Some((number, _, _)) = super::drawing_facts::AUTO_SHAPES.iter().find(|(_, preset, _)| *preset == other) {
                            return Ok(AutoValue::I4(*number as i32));
                        }
                        return Err(AutoError::not_modelled(
                            format!("Shape.AutoShapeType of the preset {other}"),
                            SHAPES,
                        ));
                    }
                },
            ))
        })
    }
    /// `Shape.Connector`: msoTrue for a line or connector.
    pub(super) fn shape_connector(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if Self::chart_shape_part(target).is_some() {
            return Ok(AutoValue::I4(0));
        }
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let shape = Self::shape_of(s, sheet, id)?;
            Ok(AutoValue::I4(if shape.kind == ShapeKind::Connector {
                -1
            } else {
                0
            }))
        })
    }
    pub(super) fn shape_horizontal_flip(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let flipped = Self::shape_of(s, sheet, id)?.flip_horizontal;
            Ok(AutoValue::I4(if flipped { -1 } else { 0 }))
        })
    }
    pub(super) fn shape_vertical_flip(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let flipped = Self::shape_of(s, sheet, id)?.flip_vertical;
            Ok(AutoValue::I4(if flipped { -1 } else { 0 }))
        })
    }
    /// `Shape.ConnectionSiteCount`: a rectangle 4, an oval 8, a line 2 (Q7).
    pub(super) fn shape_site_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let shape = Self::shape_of(s, sheet, id)?;
            let geometry = shape.geometry.as_deref().unwrap_or("rect");
            crate::shapes::connection_site_count(geometry)
                .map(|n| AutoValue::I4(n as i32))
                .ok_or_else(|| {
                    AutoError::not_modelled(
                        format!("Shape.ConnectionSiteCount of the preset {geometry}"),
                        SHAPES,
                    )
                })
        })
    }
    /// `Shape.Chart` of a chart in `Shapes`.
    pub(super) fn shape_chart(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let Some(part) = Self::chart_shape_part(target) else {
            return Err(AutoError::excel(1004, "This shape does not hold a chart."));
        };
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(workbook, sheet, "Chart", ReportItem::Chart(part)))
    }
    fn connector_end_state(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        begin: bool,
        read: fn(Option<calc_doc_model::ShapeConnection>) -> Result<AutoValue, AutoError>,
    ) -> Reply {
        no_args(call)?;
        let id = Self::shape_id_of(target)?;
        self.read_host(target, |s, sheet, _| {
            let shape = Self::shape_of(s, sheet, id)?;
            read(if begin { shape.begin } else { shape.end })
        })
    }
    pub(super) fn connector_begin_connected(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.connector_end_state(t, c, true, |e| {
            Ok(AutoValue::I4(if e.is_some() { -1 } else { 0 }))
        })
    }
    pub(super) fn connector_end_connected(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.connector_end_state(t, c, false, |e| {
            Ok(AutoValue::I4(if e.is_some() { -1 } else { 0 }))
        })
    }
    pub(super) fn connector_begin_site(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.connector_end_state(t, c, true, Self::site_of)
    }
    pub(super) fn connector_end_site(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.connector_end_state(t, c, false, Self::site_of)
    }
    /// The 1-based connection site an end is glued to; an unglued end reads -1 (Excel 16.0.20729).
    fn site_of(end: Option<calc_doc_model::ShapeConnection>) -> Result<AutoValue, AutoError> {
        Ok(AutoValue::I4(end.map_or(-1, |e| e.site as i32 + 1)))
    }
    fn connector_end_shape(&self, target: &ObjectRef, call: &Call<'_>, begin: bool) -> Reply {
        no_args(call)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let id = Self::shape_id_of(target)?;
        let glued = self.read_host(target, |s, sheet, _| {
            let shape = Self::shape_of(s, sheet, id)?;
            Ok(if begin { shape.begin } else { shape.end })
        })?;
        let glued = glued
            .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))?;
        Ok(report(
            workbook,
            sheet,
            "Shape",
            ReportItem::Shape(glued.shape),
        ))
    }
    pub(super) fn connector_begin_shape(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.connector_end_shape(t, c, true)
    }
    pub(super) fn connector_end_shape_get(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.connector_end_shape(t, c, false)
    }
    fn connect(&self, target: &ObjectRef, call: &Call<'_>, begin: bool) -> Reply {
        if call.args.len() != 2 {
            return Err(geometry::bad_count());
        }
        let id = Self::shape_id_of(target)?;
        let AutoValue::Object(ObjectRef {
            key:
                ObjectKey::Report {
                    item: ReportItem::Shape(shape),
                    ..
                },
            ..
        }) = call.arg(0)
        else {
            return Err(geometry::type_mismatch());
        };
        let invalid =
            || AutoError::excel(-2147024809, "The specified parameter has an invalid value.");
        let site = u32::try_from(geometry::integer(call.arg(1))?).map_err(|_| invalid())?;
        // Excel (dc-piw0 Q3): a site the shape does not have, and the connector's own shape, are
        // an invalid parameter; a chart is a type mismatch (it is not a `ReportItem::Shape`).
        let sites = self.read_host(target, |s, sheet, _| {
            let glued = Self::shape_of(s, sheet, *shape)?;
            let geometry = glued.geometry.as_deref().unwrap_or("rect");
            crate::shapes::connection_site_count(geometry).ok_or_else(|| {
                AutoError::not_modelled(
                    format!("Connection sites of the preset {geometry}"),
                    SHAPES,
                )
            })
        })?;
        if *shape == id || site == 0 || site as usize > sites {
            return Err(invalid());
        }
        self.shape_command(
            target,
            call,
            ShapeChange::Connect {
                id,
                begin,
                shape: *shape,
                site,
            },
        )
    }
    pub(super) fn connector_begin(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.connect(t, c, true)
    }
    pub(super) fn connector_end(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.connect(t, c, false)
    }
}

/// `XlChartType` of the charts in space that DNA Calc makes, by the chart commands' kinds.
const IN_SPACE: [(i64, &str); 18] = [
    (54, "column-3d"), (55, "column-3d-stacked"), (56, "column-3d-percent"), (-4100, "column-3d-deep"), (60, "bar-3d"), (61, "bar-3d-stacked"),
    (62, "bar-3d-percent"), (-4101, "line-3d"), (-4098, "area-3d"), (78, "area-3d-stacked"), (79, "area-3d-percent"), (-4102, "pie-3d"),
    (68, "pie-of-pie"), (71, "bar-of-pie"), (83, "surface"), (84, "surface-wireframe"), (85, "contour"), (86, "contour-wireframe"),
];

/// Whether `value` is a member of `XlChartType`.
pub(super) fn is_xl_chart_type(value: i64) -> bool {
    matches!(value, 1 | 4 | 5 | 15 | 51..=123 | 140)
        || matches!(
            value,
            -4098 | -4100 | -4101 | -4102 | -4111 | -4120 | -4151 | -4152 | -4169
        )
}

/// `XlChartType` to the chart commands' kind (and whether stacked). Kinds the chart writer does not
/// save refuse naming dc-zjsg.6.
fn chart_kind(xl_type: i64) -> Result<(&'static str, bool), AutoError> {
    Ok(match xl_type {
        51 => ("column", false),
        52 => ("column", true),
        57 => ("bar", false),
        58 => ("bar", true),
        4 => ("line", false),
        1 => ("area", false),
        76 => ("area", true),
        5 => ("pie", false),
        -4120 => ("doughnut", false),
        -4169 => ("scatter", false),
        other => {
            return Err(AutoError::not_modelled(
                format!("XlChartType {other}"),
                "dc-zjsg.6",
            ));
        }
    })
}

fn double(value: AutoValue) -> AutoValue {
    match value {
        AutoValue::R4(value) => AutoValue::R8(value.into()),
        other => other,
    }
}
