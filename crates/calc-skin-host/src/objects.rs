use crate::sheet_controls::SheetControls;
use crate::query::{QueryWork, checked_sheet, raw, render_chart_image};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use calc_doc_model::{Shape, ShapeKind, ShapePicture};
use calc_host::{ChartCorner, ChartKind, ChartPlace, HostState, LookColor};
use calc_skin::grid::{Key, Sheet};
use calc_skin::{
    ChartData, ChartObject, ChartPlotData, ChartPlotKind, ChartSeriesData, DrawingKind,
    CaptionFont, CaptionLook, DrawingObject, FormControlObject, ObjectColor, ObjectCorner, ObjectFrame, PictureObject,
    Refusal, SourceRef, SparklineObject, WorksheetObjects,
};
use std::collections::{BTreeMap, BTreeSet};

/// Include every repeated title strip as well as each worksheet body.
/// Only explicit ranges can exclude objects that do not extend the used area.
pub(crate) struct PrintRegions<'a> {
    pub layout: &'a calc_skin::metrics::GridMetrics,
    pub plan: &'a calc_skin::print::PrintPlan,
    pub explicit: bool,
    /// The size of the page of a chart sheet, which its chart fills.
    pub fills: Option<(f64, f64)>,
}

impl PrintRegions<'_> {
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
    live: &SheetControls,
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
    let shape_layers = calc_host::shape_layers(layers, host.shapes(id).iter().map(|shape| shape.id));
    // Where this session gave all the objects an order, their places are those.
    let stacked: Option<Vec<calc_host::DrawingItem>> = (!definitions.stacking(id).is_empty()).then(|| host.drawing_order(id));
    let place = |is: &dyn Fn(&calc_host::DrawingItem) -> bool| stacked.as_ref()?.iter().position(is).map(|at| at as u32);
    let restricted = print.filter(|regions| regions.explicit);
    let (views, unread_charts) = if print.is_some() { host.printed_charts(id) } else { host.charts(id) };
    let charts = views
        .into_iter()
        .filter(|chart| print.is_none_or(|regions| regions.intersects(chart.place, 0)))
        .map(|mut chart| {
            if let Some((width, height)) = print.and_then(|regions| regions.fills) {
                chart.place = ChartPlace::Absolute { x: 0., y: 0., width, height };
                chart.size = Some((width * 72. / 96., height * 72. / 96.));
            }
            let image = render_chart_image(&chart, None, print.is_some(), meter)?;
            // A chart keeps its name but not its id. Its frame is no drawing the reader holds.
            let part = definitions.charts(id).iter().position(|held| held.part == chart.part);
            let layer = place(&|item| matches!(item, calc_host::DrawingItem::Chart(at) if Some(*at) == part))
                .unwrap_or_else(|| layer(&|(id, name)| *name == chart.name && !shape_ids.contains(id)));
            let design = print.is_none().then(|| definitions.charts(id).iter().find(|held| held.part == chart.part)).flatten()
                .map(|held| Box::new(crate::chart_design::facts(host, id, &host.current_chart(id, held), &chart)));
            let shadow = chart.area_paint.shadow.as_ref().map(|shadow| {
                let [_, red, green, blue] = u32::from_str_radix(&shadow.color, 16).unwrap_or(0).to_be_bytes();
                calc_skin::ShapeShadow {
                    dx: shadow.offset.0,
                    dy: shadow.offset.1,
                    blur: shadow.blur,
                    scale: [1.0, 1.0],
                    align: "ctr".into(),
                    rotate: false,
                    colour: format!("rgba({red},{green},{blue},{})", shadow.opacity),
                }
            });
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
                description: chart.description,
                source: SourceRef::Object {
                    sheet,
                    name: chart.name,
                },
                frame: frame(chart.place),
                image,
                layer,
                data: ChartData { plots },
                design,
                shadow,
            })
        })
        .collect::<Result<_, Refusal>>()?;

    let mut drawings = Vec::new();
    for shape in host.shapes(id) {
        let own = Some(shape).filter(|shape| shape.kept.as_deref() == Some("ActiveX control")).and_then(|shape| live.live(id, &shape.name));
        // Code can hide or show an ActiveX control.
        let hidden = own.as_ref().map_or(shape.hidden, |(_, visible)| !visible);
        if print.is_some() && (!shape.prints || hidden) {
            continue;
        }
        let scope = if shape.kind == ShapeKind::Picture { print } else { restricted };
        // An ActiveX control stands where its code put it. A pixel is three quarters of a point.
        let moved = live.moved(id, &shape.name).filter(|_| shape.kept.as_deref() == Some("ActiveX control"));
        let moved = moved.map(|place| place.map(|points| f64::from(points) / 0.75));
        let moved = moved.map(|[x, y, width, height]| ChartPlace::Absolute { x, y, width, height });
        if let Some(regions) = scope
            && let Some(place) = moved.or_else(|| host.frame_place(id, &shape.anchor, shape.edit_as.as_deref(), shape.made))
            && !regions.intersects(place, shape.rotation)
        {
            meter.work(0, 1, 0)?;
            continue;
        }
        let shown = host.shown_shape(id, shape);
        let shape = shown.as_ref();
        let mut object = drawing(host, sheet, shape, meter)?;
        object.layer = place(&|item| *item == calc_host::DrawingItem::Shape(shape.id)).unwrap_or(shape_layers[&shape.id]);
        // A press on a control that waits for the file's macros says so, or starts them.
        object.has_macro |= shape.kept.as_deref() == Some("ActiveX control") && !live.runs() && host.has_vba_project();
        if let Some(place) = moved {
            object.frame = Some(frame(place));
        }
        if let Some((control, _)) = own {
            meter.charge_payload((control.picture.len() + control.list.as_ref().map_or(0, |list| list.picture.len())) as u64)?;
            if print.is_some() {
                object.picture = Some(PictureObject {
                    description: None, crop: [0; 4], content_type: None, stored_bytes: None, data_url: Some(control.picture),
                });
            } else {
                object.hidden = hidden;
                object.control = Some(Box::new(control));
            }
        }
        if shape.kind != ShapeKind::Picture
            && let Some(mut appearance) = calc_chart_render::drawn::drawn(shape, host.theme_colours(), host.theme_line_widths())
        {
            calc_chart_render::drawn::name_typeface(&mut appearance, &|named| host.theme_typeface(named));
            meter.charge_payload(serde_json::to_vec(&appearance).map_or(0, |json| json.len() as u64))?;
            object.appearance = Some(Box::new(appearance));
        }
        drawings.push(object);
    }

    meter.work(0, definitions.controls(id).len() as u64, 0)?;
    let links: BTreeMap<_, _> = host
        .form_control_links(id)
        .map(|(control, at)| (control.id, Key::of(at)))
        .collect();
    let controls = host
        .displayed_form_controls(id)
        .into_iter()
        .filter(|display| {
            let control = &display.view.control;
            print.is_none_or(|regions| {
                control.prints && host.frame_place(id, &control.anchor, control.edit_as.as_deref(), false).is_none_or(|place| regions.intersects(place, 0))
            })
        })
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
                kind: control.kind.clone(),
                frame: host.frame_place(id, &control.anchor, control.edit_as.as_deref(), false).map(frame),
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
                has_macro: control.macro_name.is_some() && !control.disabled,
                chosen: control.list.choice.is_some().then_some(control.list.chosen),
                disabled: control.disabled,
                caption_look: (control.kind == "Button" && control.look != Default::default()).then(|| CaptionLook {
                    font: control.look.font.map(|font| CaptionFont {
                        face: font.face,
                        size: font.size as f64 / 100.0,
                        bold: font.bold,
                        italic: font.italic,
                        underline: font.underline,
                        strikethrough: font.strike,
                        color: format!("#{:06X}", font.colour),
                    }),
                    across: control.look.across,
                    down: control.look.down,
                }),
            })
        })
        .collect::<Result<_, Refusal>>()?;
    // The sparklines print with their cells.
    if print.is_some() {
        return Ok(WorksheetObjects {
            charts, hidden_charts: Vec::new(), drawings, sparklines: Vec::new(),
            controls, hidden_controls: Vec::new(), unread_charts, unread_drawings, chart_zoom: None, open_notes: Vec::new(),
        });
    }
    let sparkline_count = definitions.sparklines(id).iter().map(|group| group.sparklines.len()).sum::<usize>();
    meter.work(0, sparkline_count as u64, 0)?;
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

    let hidden_controls = definitions.controls(id).iter().enumerate()
        .filter(|(_, control)| control.hidden)
        .map(|(index, control)| (index, control.id, control.name.clone()))
        .collect();
    let hidden_charts = definitions.charts(id).iter().enumerate()
        .filter(|(_, chart)| chart.hidden)
        .map(|(index, chart)| (index, chart.name.clone()))
        .collect();
    let chart_zoom = loaded
        .filter(|_| host.model().sheet_by_id(id).is_some_and(|sheet| sheet.kind() == calc_doc_model::SheetKind::Chart))
        .and_then(|_| host.sheet_view(id))
        .filter(|view| !view.zoom_to_fit)
        .map(|view| view.display_zoom());
    let mut open_notes = Vec::new();
    let notes = definitions.review_notes(id);
    meter.work(0, notes.len() as u64, 0)?;
    for note in notes.iter().filter(|note| note.shown) {
        let Some(look) = crate::query::note_look(note) else { continue };
        meter.charge_payload((note.text.len() + look.retained_bytes()) as u64)?;
        open_notes.push(calc_skin::OpenNote { at: Key::of(note.at), text: note.text.clone(), look });
    }
    Ok(WorksheetObjects {
        charts,
        hidden_charts,
        drawings,
        sparklines,
        controls,
        hidden_controls,
        unread_charts,
        unread_drawings,
        chart_zoom,
        open_notes,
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
        ShapeKind::Slicer => DrawingKind::Slicer,
    };
    let picture = shape
        .media
        .as_ref()
        .map(|media| picture(media, shape.description.clone(), meter))
        .transpose()?;
    let children = shape
        .children
        .iter()
        .map(|child| drawing(host, sheet, child, meter))
        .collect::<Result<_, _>>()?;
    Ok(DrawingObject {
        id: shape.id,
        name: shape.name.clone(),
        description: shape.description.clone(),
        kind,
        frame: host
            .frame_place(sheet.id(), &shape.anchor, shape.edit_as.as_deref(), shape.made)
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
        has_macro: shape.macro_name.is_some(),
        link: shape.link.as_ref().filter(|_| shape.macro_name.is_none()).map(|link| Box::new(calc_skin::CellHyperlink {
            target: match &link.address {
                Some(address) => calc_skin::HyperlinkTarget::External { address: address.clone(), location: link.location.clone() },
                None => calc_skin::HyperlinkTarget::Internal(link.location.clone().unwrap_or_default()),
            },
            tooltip: link.tip.clone(),
        })),
        control: None,
        slicer: shape.slicer.as_deref().map(|slicer| crate::slicers::object(host, slicer, meter)).transpose()?.map(Box::new),
    })
}

fn picture(picture: &ShapePicture, description: Option<String>, meter: &mut QueryWork) -> Result<PictureObject, Refusal> {
    let media = picture.image.as_ref().or(picture.svg.as_ref());
    let mut data_url = None;
    if let Ok((content_type, bytes)) = calc_chart_render::picture::source(picture) {
        let prefix = format!("data:{content_type};base64,");
        meter.charge_payload(prefix.len() as u64 + 4 * (bytes.len().div_ceil(3) as u64))?;
        data_url = Some(format!("{prefix}{}", STANDARD.encode(bytes)));
    }
    Ok(PictureObject {
        description,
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

pub(crate) fn frame(place: ChartPlace) -> ObjectFrame {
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

/// A frame of the page as the left, top, width and height the host takes, in points. The frame counts 96 pixels to
/// the inch.
pub(crate) fn points(host: &HostState, sheet: calc_host::value::SheetId, frame: &ObjectFrame) -> Result<[f64; 4], Refusal> {
    let corner = |at: &ObjectCorner| {
        let cell = crate::cell(at.cell)?;
        let emu = |pixels: f64| (pixels.max(0.0) * 9_525.0).round() as i64;
        if cell.sheet() != sheet || !(at.dx.is_finite() && at.dy.is_finite()) {
            return Err(Refusal::Excel { reason: "The object's frame is on its worksheet.".into() });
        }
        Ok(calc_doc_model::DrawingPoint {
            column: cell.column() - 1, column_offset: emu(at.dx), row: cell.row() - 1, row_offset: emu(at.dy),
        })
    };
    let (left, top, width, height) = match frame {
        ObjectFrame::Cells { from, to } => host.anchor_rectangle(
            sheet, &calc_doc_model::ChartAnchor::TwoCell { from: corner(from)?, to: corner(to)? },
        ),
        ObjectFrame::Sized { from, width, height } => {
            let from = corner(from)?;
            let (left, top, ..) = host.anchor_rectangle(sheet, &calc_doc_model::ChartAnchor::TwoCell { from, to: from });
            (left, top, width * 0.75, height * 0.75)
        }
        ObjectFrame::Absolute { x, y, width, height } => (x * 0.75, y * 0.75, width * 0.75, height * 0.75),
    };
    Ok([left, top, width, height])
}
