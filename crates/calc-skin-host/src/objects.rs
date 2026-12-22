use crate::query::{QueryWork, checked_sheet, raw, render_chart_image};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use calc_doc_model::{Shape, ShapeKind, ShapePicture};
use calc_host::{ChartCorner, ChartKind, ChartPlace, HostState, LookColor};
use calc_skin::grid::{Key, Sheet};
use calc_skin::{
    ChartData, ChartObject, ChartPlotData, ChartPlotKind, ChartSeriesData, DrawingKind,
    DrawingObject, FormControlObject, ObjectColor, ObjectCorner, ObjectFrame, PictureObject,
    Refusal, SourceRef, SparklineObject, WorksheetObjects,
};
use std::collections::{BTreeMap, BTreeSet};

/// Include every repeated title strip as well as each worksheet body.
/// Only explicit ranges can exclude objects that do not extend the used area.
pub(crate) struct PrintRegions<'a> {
    pub layout: &'a calc_skin::metrics::GridMetrics,
    pub plan: &'a calc_skin::print::PrintPlan,
    pub explicit: bool,
}

impl PrintRegions<'_> {
    /// Draft and normal output both need the locations, never the linked
    /// control values or sparkline data. Unknown locations stay in scope.
    pub(crate) fn check_controls_and_sparklines(
        &self,
        host: &HostState,
        sheet: Sheet,
        meter: &mut QueryWork,
    ) -> Result<(), Refusal> {
        let id = sheet.id();
        let definitions = host.model().definitions();
        for control in definitions.controls(id) {
            meter.work(0, 1, 0)?;
            if !control.hidden && (!self.explicit || host.frame_place(id, &control.anchor, None)
                .is_none_or(|place| self.intersects(place, 0)))
            {
                return Err(crate::unavailable("dc-971p.57", "Printing worksheet controls"));
            }
        }
        for line in definitions.sparklines(id).iter().flat_map(|group| &group.sparklines) {
            meter.work(0, 1, 0)?;
            let Some(cell) = host.sparkline_cell(id, &line.cell) else {
                return Err(crate::unavailable("dc-971p.57", "Printing with unresolved sparkline locations"));
            };
            if !self.explicit || self.plan.pages.iter().flat_map(|page| &page.regions)
                .any(|region| region.area.area().is_some_and(|area| area.contains(cell)))
            {
                return Err(crate::unavailable("dc-971p.57", "Printing worksheet sparklines"));
            }
        }
        Ok(())
    }

    fn intersects(&self, place: ChartPlace, rotation: i64) -> bool {
        let degrees = rotation as f64 / 60_000.;
        let bounds = frame(place).rect(self.layout, 1.).unturned(degrees).turned_extent(degrees);
        // Keep unknown or degenerate frames, including horizontal and vertical
        // connectors. Their ink cannot be excluded from a rectangle by area.
        !(bounds.width > 0. && bounds.height > 0. && bounds.x.is_finite() && bounds.y.is_finite())
            || self.plan.pages.iter().flat_map(|page| &page.regions)
                .any(|region| bounds.intersects(self.layout, region))
    }
}

pub(crate) fn worksheet_objects(
    host: &HostState,
    sheet: Sheet,
    print: Option<&PrintRegions<'_>>,
    meter: &mut QueryWork,
) -> Result<WorksheetObjects, Refusal> {
    let id = checked_sheet(host, sheet)?;
    let loaded = host.loaded().sheet(id);
    let unread_drawings = loaded.map_or(0, |sheet| sheet.shapes().unread);
    let definitions = host.model().definitions();
    let chart_count = definitions.charts(id).len();
    meter.work(0, chart_count as u64, 0)?;

    let layers = loaded.map_or(&[][..], |sheet| sheet.shapes().layers.as_slice());
    let shape_ids: BTreeSet<_> = host.shapes(id).iter().map(|shape| shape.id).collect();
    // An object this session made lies over those the file holds.
    let layer = |is: &dyn Fn(&(u32, String)) -> bool| layers.iter().position(is).unwrap_or(layers.len()) as u32;
    let restricted = print.filter(|regions| regions.explicit);
    let (views, unread_charts) = host.charts(id);
    let charts = views
        .into_iter()
        .filter(|chart| print.is_none_or(|regions| regions.intersects(chart.place, 0)))
        .map(|chart| {
            let image = render_chart_image(&chart, None, print.is_some(), meter)?;
            // A chart keeps its name but not its id. Its frame is no drawing the reader holds.
            let layer = layer(&|(id, name)| *name == chart.name && !shape_ids.contains(id));
            let plots = chart
                .plots
                .into_iter()
                .map(|plot| ChartPlotData {
                    kind: plot_kind(plot.kind),
                    series: plot
                        .series
                        .into_iter()
                        .map(|series| ChartSeriesData {
                            name: series.name,
                            categories: series
                                .categories
                                .iter()
                                .map(|point| point.as_ref().map(raw))
                                .collect(),
                            outer_levels: series.outer_levels,
                            values: bits(series.values),
                            sizes: bits(series.sizes),
                            uses_saved_values: series.cached,
                        })
                        .collect(),
                })
                .collect();
            Ok(ChartObject {
                source: SourceRef::Object {
                    sheet,
                    name: chart.name,
                },
                frame: frame(chart.place),
                image,
                layer,
                data: ChartData { plots },
            })
        })
        .collect::<Result<_, Refusal>>()?;

    let mut drawings = Vec::new();
    for shape in host.shapes(id) {
        if print.is_some() && (!shape.prints || shape.hidden) {
            continue;
        }
        let scope = if shape.kind == ShapeKind::Picture { print } else { restricted };
        if let Some(regions) = scope
            && let Some(place) = host.frame_place(id, &shape.anchor, shape.edit_as.as_deref())
            && !regions.intersects(place, shape.rotation)
        {
            meter.work(0, 1, 0)?;
            continue;
        }
        let mut object = drawing(host, sheet, shape, meter)?;
        object.layer = layer(&|(id, _)| *id == shape.id);
        if shape.kind != ShapeKind::Picture
            && let Some(mut appearance) = crate::drawn::drawn(shape, host.theme_colours(), host.theme_line_widths())
        {
            crate::drawn::name_typeface(&mut appearance, &host.theme_typeface(None));
            meter.charge_payload(serde_json::to_vec(&appearance).map_or(0, |json| json.len() as u64))?;
            object.appearance = Some(Box::new(appearance));
        }
        drawings.push(object);
    }

    // Print preview has already checked these objects against all page regions.
    if print.is_some() {
        return Ok(WorksheetObjects {
            charts, hidden_charts: Vec::new(), drawings, sparklines: Vec::new(),
            controls: Vec::new(), hidden_controls: Vec::new(), unread_charts, unread_drawings,
        });
    }
    let sparkline_count = definitions.sparklines(id).iter().map(|group| group.sparklines.len()).sum::<usize>();
    meter.work(0, (sparkline_count + definitions.controls(id).len()) as u64, 0)?;
    let mut sparklines = Vec::new();
    for (group, views) in host.sparklines(id) {
        let kind = group.kind.as_deref().unwrap_or("line");
        let color = group
            .colour("colorSeries")
            .and_then(|color| host.sparkline_colour(color))
            .map(|color| match color {
                LookColor::Rgb(rgb) => ObjectColor::Rgb(rgb),
                LookColor::Indexed(index) => ObjectColor::Indexed(index),
            });
        for line in views {
            meter.work((line.values.len() + line.dates.len()) as u64, 0, 0)?;
            sparklines.push(SparklineObject {
                at: Key::of(line.cell),
                kind: kind.into(),
                marker_points: group.markers,
                color: color.clone(),
                values: bits(line.values),
                dates: bits(line.dates),
            });
        }
    }

    let links: BTreeMap<_, _> = host
        .form_control_links(id)
        .map(|(control, at)| (control.id, Key::of(at)))
        .collect();
    let controls = host
        .displayed_form_controls(id)
        .into_iter()
        .map(|display| {
            let view = display.view;
            let control = view.control;
            let linked_cell = links.get(&control.id).copied();
            meter.work(
                view.items.len() as u64 + u64::from(linked_cell.is_some()),
                0,
                0,
            )?;
            Ok(FormControlObject {
                id: control.id,
                name: control.name,
                kind: control.kind,
                frame: host.frame_place(id, &control.anchor, None).map(frame),
                caption: control.caption,
                linked_cell,
                linked_value: linked_cell.and(view.linked.as_ref().map(raw)),
                checked: display.checked,
                selected: display.selected,
                value: display.value,
                horizontal: control.horizontal,
                items: view.items,
                min: control.min,
                max: control.max,
                increment: control.increment,
                has_macro: control.macro_name.is_some(),
            })
        })
        .collect::<Result<_, Refusal>>()?;
    let hidden_controls = definitions.controls(id).iter().enumerate()
        .filter(|(_, control)| control.hidden)
        .map(|(index, control)| (index, control.id, control.name.clone()))
        .collect();
    let hidden_charts = definitions.charts(id).iter().enumerate()
        .filter(|(_, chart)| chart.hidden)
        .map(|(index, chart)| (index, chart.name.clone()))
        .collect();
    Ok(WorksheetObjects {
        charts,
        hidden_charts,
        drawings,
        sparklines,
        controls,
        hidden_controls,
        unread_charts,
        unread_drawings,
    })
}

fn drawing(
    host: &HostState,
    sheet: Sheet,
    shape: &Shape,
    meter: &mut QueryWork,
) -> Result<DrawingObject, Refusal> {
    meter.work(0, 1, 0)?;
    let kind = match shape.kind {
        ShapeKind::Shape => DrawingKind::Shape,
        ShapeKind::TextBox => DrawingKind::TextBox,
        ShapeKind::Picture => DrawingKind::Picture,
        ShapeKind::Connector => DrawingKind::Connector,
        ShapeKind::Group => DrawingKind::Group,
    };
    let picture = shape
        .media
        .as_ref()
        .map(|media| picture(media, meter))
        .transpose()?;
    let children = shape
        .children
        .iter()
        .map(|child| drawing(host, sheet, child, meter))
        .collect::<Result<_, _>>()?;
    Ok(DrawingObject {
        id: shape.id,
        name: shape.name.clone(),
        kind,
        frame: host
            .frame_place(sheet.id(), &shape.anchor, shape.edit_as.as_deref())
            .map(frame),
        hidden: shape.hidden,
        rotation: shape.rotation,
        flip_horizontal: shape.flip_horizontal,
        flip_vertical: shape.flip_vertical,
        geometry: shape.geometry.clone(),
        text: shape.text.clone(),
        picture,
        children,
        appearance: None,
        layer: 0,
    })
}

fn picture(picture: &ShapePicture, meter: &mut QueryWork) -> Result<PictureObject, Refusal> {
    let media = picture.image.as_ref().or(picture.svg.as_ref());
    let mut data_url = None;
    if let Ok((content_type, bytes)) = crate::picture::source(picture) {
        let prefix = format!("data:{content_type};base64,");
        meter.charge_payload(prefix.len() as u64 + 4 * (bytes.len().div_ceil(3) as u64))?;
        data_url = Some(format!("{prefix}{}", STANDARD.encode(bytes)));
    }
    Ok(PictureObject {
        description: picture.description.clone(),
        crop: picture.crop,
        content_type: media.map(|image| image.content_type.clone()),
        stored_bytes: media.map(|image| image.size),
        data_url,
    })
}

fn bits(values: Vec<Option<f64>>) -> Vec<Option<u64>> {
    values
        .into_iter()
        .map(|point| point.map(f64::to_bits))
        .collect()
}

fn frame(place: ChartPlace) -> ObjectFrame {
    let corner = |corner: ChartCorner| ObjectCorner {
        cell: Key::of(corner.cell),
        dx: corner.dx,
        dy: corner.dy,
    };
    match place {
        ChartPlace::Cells { from, to } => ObjectFrame::Cells {
            from: corner(from),
            to: corner(to),
        },
        ChartPlace::Sized {
            from,
            width,
            height,
        } => ObjectFrame::Sized {
            from: corner(from),
            width,
            height,
        },
        ChartPlace::Absolute {
            x,
            y,
            width,
            height,
        } => ObjectFrame::Absolute {
            x,
            y,
            width,
            height,
        },
    }
}

fn plot_kind(kind: ChartKind) -> ChartPlotKind {
    match kind {
        ChartKind::Column => ChartPlotKind::Column,
        ChartKind::Bar => ChartPlotKind::Bar,
        ChartKind::Line => ChartPlotKind::Line,
        ChartKind::Area => ChartPlotKind::Area,
        ChartKind::Pie => ChartPlotKind::Pie,
        ChartKind::Doughnut => ChartPlotKind::Doughnut,
        ChartKind::Scatter => ChartPlotKind::Scatter,
        ChartKind::Radar => ChartPlotKind::Radar,
        ChartKind::Bubble => ChartPlotKind::Bubble,
        ChartKind::Stock => ChartPlotKind::Stock,
        ChartKind::Waterfall => ChartPlotKind::Waterfall,
        ChartKind::Funnel => ChartPlotKind::Funnel,
        ChartKind::BoxWhisker => ChartPlotKind::BoxWhisker,
        ChartKind::Histogram => ChartPlotKind::Histogram,
        ChartKind::Surface => ChartPlotKind::Surface,
        ChartKind::Treemap => ChartPlotKind::Treemap,
        ChartKind::Sunburst => ChartPlotKind::Sunburst,
        ChartKind::Other(name) => ChartPlotKind::Other(name),
    }
}

/// Describe the literal editor for an unambiguous, linked worksheet control.
pub(crate) fn input_editor(
    host: &HostState,
    at: calc_host::value::CellKey,
    meter: &mut QueryWork,
) -> Result<calc_skin::query::InputEditor, Refusal> {
    use calc_skin::query::{InputChoice, InputEditor};

    let mut linked = None;
    for sheet in host.sheets() {
        for (control, cell) in host.form_control_links(sheet.id()) {
            meter.work(0, 1, 0)?;
            if cell == at {
                if linked.is_some() || control.macro_name.is_some() {
                    return Ok(InputEditor::Field);
                }
                linked = Some((sheet.id(), control));
            }
        }
    }
    let Some((sheet, control)) = linked else { return Ok(InputEditor::Field) };
    Ok(match control.kind.as_str() {
        "CheckBox" if control.checked.as_deref() != Some("Mixed") => InputEditor::Checkbox,
        "Scroll" | "Spin" => {
            // MS-XLSX §2.6.65 supplies defaults for min and inc.
            let min = control.min.unwrap_or(0);
            let step = control.increment.unwrap_or(1);
            let Some(max) = control.max.filter(|max| min < *max && *max <= 30_000) else {
                return Ok(InputEditor::Field);
            };
            if min < 0 || !(1..=30_000).contains(&step) {
                return Ok(InputEditor::Field);
            }
            if control.kind == "Scroll" {
                InputEditor::Slider { min, max, step }
            } else {
                InputEditor::Stepper { min, max, step }
            }
        }
        "Drop" => {
            let Some(view) = host.form_controls(sheet).into_iter().find(|view| view.control.id == control.id) else {
                return Ok(InputEditor::Field);
            };
            meter.work(view.items.len() as u64, 0, 0)?;
            if view.items.is_empty() {
                return Ok(InputEditor::Field);
            }
            InputEditor::Choices(view.items.into_iter().enumerate().map(|(index, label)| {
                InputChoice { label, entry: (index + 1).to_string() }
            }).collect())
        }
        _ => InputEditor::Field,
    })
}
