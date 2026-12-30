//! A worksheet's charts (dc-6yw): the drawing part its relationships name, read for the anchor of
//! each chart frame, and each chart part such a frame names, read for its title, its plots (bar,
//! line, area, pie, doughnut, scatter and the rest by their element names) and each plot's series
//! with the formulas and cached points of their name, categories (X values) and values (Y values).
//! The parts stay in the package as stored; what the series show now is calc-host's to evaluate.
//!
//! A drawing or chart part that cannot be read leaves its charts out and is counted
//! ([`SheetCharts::unread`]): a chart never refuses the workbook.

use super::{Events, LoadError, read_xml};
use std::fmt::Write as _;
use crate::opc::{Package, TargetMode};
use crate::xml::{XmlElement, XmlEvent, XmlPart};
use calc_doc_model::ShapeColour;

const DRAWING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
const CHART: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
const SPREADSHEET_DRAWING: &str =
    "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
const CHART_NAMESPACE: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
pub(crate) const FILTER_CHART_NAMESPACE: &str = "http://schemas.microsoft.com/office/drawing/2012/chart";
pub(crate) const FILTER_EXTENSION: &str = "{02D57815-91ED-43cb-92C2-25804820EDAC}";
const RELATIONSHIP_ATTRIBUTES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub use calc_doc_model::{
    Chart, ChartAnchor, ChartData, ChartPlot, ChartSeries, DrawingPoint, SheetCharts,
};

fn relationship_id(element: &XmlElement) -> Option<&str> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.is(RELATIONSHIP_ATTRIBUTES, "id"))
        .map(|attribute| attribute.value.as_str())
}

/// The internal part `part`'s relationship `id` (or the first of type `kind` when `id` is
/// `None`) resolves to.
fn related(package: &Package, part: &str, id: Option<&str>, kind: &str) -> Option<String> {
    package
        .relationships_of(Some(part))?
        .items()
        .iter()
        .find(|item| {
            item.kind == kind
                && item.mode == TargetMode::Internal
                && id.is_none_or(|id| item.id == id)
        })?
        .resolved
        .clone()
}

/// The cached point slots the charts of one workbook may hold together (dc-pun36). A series'
/// cache keeps a slot for each index up to its last point, and an Excel 2016 chart's for each of
/// its `ptCount`, so a few bytes of XML (`<c:pt idx="1048575">`, `ptCount="1000000"`, a series
/// naming the same data again) ask for megabytes, as often as a part repeats them. 2^23 slots is
/// six times what the charts of the largest corpus workbook declare (1,285,440 in
/// `~/corpus-macro/wb`, 85 workbooks with charts, 2026-12-06); a chart that would pass it is not
/// read, and counted unread.
pub(crate) const CHART_POINT_SLOTS: usize = 1 << 23;

/// What is left of [`CHART_POINT_SLOTS`] while a workbook's charts are read, and what all of them share.
pub(crate) struct PointBudget {
    left: usize,
    /// The file is of Excel 2007, and what its charts leave out is off; in other files it is on, as the schema says
    /// (docs/research/charts-2026-12-23, "Which program wrote the file").
    pub(crate) older: bool,
}

impl PointBudget {
    pub(crate) fn new(slots: usize) -> Self {
        PointBudget { left: slots, older: false }
    }

    /// Takes `slots` from what is left; false, taking none, when fewer are left.
    pub(crate) fn take(&mut self, slots: usize) -> bool {
        match self.left.checked_sub(slots) {
            Some(left) => {
                self.left = left;
                true
            }
            None => false,
        }
    }
}

impl Default for PointBudget {
    fn default() -> Self {
        PointBudget::new(CHART_POINT_SLOTS)
    }
}

/// The charts of the worksheet part `sheet_part`, in the drawing's order, their caches taken
/// from the workbook's `budget`.
pub(crate) fn read_charts(
    package: &Package,
    sheet_part: &str,
    budget: &mut PointBudget,
) -> SheetCharts {
    let mut read = SheetCharts::default();
    let Some(drawing) = related(package, sheet_part, None, DRAWING) else {
        return read;
    };
    let (frames, _) = match read_drawing(package, &drawing) {
        Ok(frames) => frames,
        Err(_) => {
            read.unread += 1;
            return read;
        }
    };
    for Frame { name, macro_name, description, anchor, id, edit_as, hidden, prints, locked } in frames {
        let chart = related(package, &drawing, Some(&id), CHART)
            .and_then(|part| read_chart(package, &part, name, anchor, budget).ok())
            .map(|mut chart| {
                chart.edit_as = edit_as;
                chart.hidden = hidden;
                chart.description = description;
                if !macro_name.is_empty() {
                    chart.settings.insert("frame/macro".to_owned(), macro_name);
                }
                (chart.prints, chart.locked) = (prints, locked);
                chart.shapes = super::drawing::chart_shapes(package, &chart.part);
                chart
            });
        match chart {
            Some(chart) => read.charts.push(chart),
            None => read.unread += 1,
        }
    }
    // Excel 2016's charts, after the others (dc-zjsg.6).
    for Frame { name, macro_name, description, anchor, id, edit_as, hidden, prints, locked } in super::chartex::frames(package, &drawing) {
        match related(package, &drawing, Some(&id), super::chartex::CHARTEX)
            .and_then(|part| super::chartex::read(package, &part, name, anchor, budget))
            .map(|mut chart| {
                chart.edit_as = edit_as;
                chart.hidden = hidden;
                chart.description = description;
                if !macro_name.is_empty() {
                    chart.settings.insert("frame/macro".to_owned(), macro_name);
                }
                (chart.prints, chart.locked) = (prints, locked);
                chart
            })
        {
            Some(chart) => read.charts.push(chart),
            None => read.unread += 1,
        }
    }
    read
}

fn number(text: &str) -> i64 {
    text.trim().parse().unwrap_or(0)
}

/// A chart's frame in a drawing part.
pub(super) struct Frame {
    pub name: String,
    /// The macro a click runs, or nothing.
    pub macro_name: String,
    pub description: Option<String>,
    pub anchor: ChartAnchor,
    /// The relationship that leads to the chart part.
    pub id: String,
    pub edit_as: Option<String>,
    pub hidden: bool,
    pub prints: bool,
    pub locked: bool,
}

/// The anchors of a drawing part that do not print as the grid draws them: a chart frame inside a group, or a
/// content part. Shapes, pictures and the other objects the drawing
/// reader holds are not counted here (dc-zjsg.2).
pub(super) fn unprinted_objects(package: &Package, part: &str) -> Result<usize, LoadError> {
    read_drawing(package, part).map(|(_, count)| count)
}

fn read_drawing(
    package: &Package,
    part: &str,
) -> Result<(Vec<Frame>, usize), LoadError> {
    let xml = super::identities::distinct(read_xml(package, part)?);
    let mut events = Events::new(&xml);
    events.root(
        SPREADSHEET_DRAWING,
        "wsDr",
        "the document element is not a spreadsheet drawing",
    )?;
    let mut frames = Vec::new();
    let mut other_objects = 0;
    loop {
        let element = match events.next()? {
            Some(XmlEvent::Start(element)) => element,
            Some(XmlEvent::Text(_)) => continue,
            Some(XmlEvent::End(_)) => break,
            None => return Err(events.invalid("the part ends inside wsDr")),
        };
        let kind = element.name.local.as_str().to_owned();
        if element.name.namespace.as_deref() != Some(SPREADSHEET_DRAWING)
            || !matches!(
                kind.as_str(),
                "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor"
            )
        {
            // A block of alternatives around whole anchors: the drawing reader's (its unread count).
            events.skip()?;
            continue;
        }
        // One anchor: its points, its size, and a chart frame's name and relationship.
        let edit_as = element.attribute("editAs").map(str::to_owned);
        let (mut from, mut to) = (DrawingPoint::default(), DrawingPoint::default());
        let (mut x, mut y, mut width, mut height) = (0i64, 0i64, 0i64, 0i64);
        let mut name = String::new();
        let mut hidden = false;
        let mut chart: Option<String> = None;
        let mut path: Vec<String> = Vec::new();
        let mut frame = false;
        let mut unsupported = false;
        let (mut prints, mut locked) = (true, true);
        let mut description = None;
        let mut macro_name = String::new();
        loop {
            match events.next()? {
                Some(XmlEvent::Start(child)) => {
                    let local = child.name.local.as_str().to_owned();
                    if child.name.namespace.as_deref() == Some(SPREADSHEET_DRAWING)
                        && (local == "contentPart" || local == "graphicFrame" && !path.is_empty())
                    {
                        unsupported = true;
                    }
                    if child.name.namespace.as_deref() == Some(SPREADSHEET_DRAWING)
                        && local == "clientData"
                    {
                        let flag = |name| !matches!(child.attribute(name), Some("0" | "false"));
                        (prints, locked) = (flag("fPrintsWithSheet"), flag("fLocksWithSheet"));
                    }
                    match local.as_str() {
                        "graphicFrame" => {
                            frame = true;
                            macro_name = child.attribute("macro").unwrap_or_default().to_owned();
                        }
                        "cNvPr" if frame => {
                            name = child.attribute("name").unwrap_or_default().to_owned();
                            description = child.attribute("descr").map(str::to_owned);
                            hidden = matches!(child.attribute("hidden"), Some("1" | "true"));
                        }
                        "chart" if child.name.is(CHART_NAMESPACE, "chart") => {
                            chart = relationship_id(&child).map(str::to_owned);
                        }
                        "ext" if path.is_empty() => {
                            width = number(child.attribute("cx").unwrap_or_default());
                            height = number(child.attribute("cy").unwrap_or_default());
                        }
                        "pos" if path.is_empty() => {
                            x = number(child.attribute("x").unwrap_or_default());
                            y = number(child.attribute("y").unwrap_or_default());
                        }
                        "col" | "colOff" | "row" | "rowOff" if path.len() == 1 => {
                            let value = number(&events.text()?);
                            let point = if path[0] == "to" { &mut to } else { &mut from };
                            match local.as_str() {
                                "col" => point.column = u32::try_from(value).unwrap_or(0),
                                "row" => point.row = u32::try_from(value).unwrap_or(0),
                                "colOff" => point.column_offset = value,
                                _ => point.row_offset = value,
                            }
                            continue;
                        }
                        _ => {}
                    }
                    path.push(local);
                }
                Some(XmlEvent::End(_)) => {
                    if path.pop().is_none() {
                        break;
                    }
                }
                Some(XmlEvent::Text(_)) => {}
                None => return Err(events.invalid("the part ends inside an anchor")),
            }
        }
        if unsupported {
            other_objects += 1;
        }
        let Some(id) = chart.filter(|_| frame) else {
            continue;
        };
        let anchor = match kind.as_str() {
            "twoCellAnchor" => ChartAnchor::TwoCell { from, to },
            "oneCellAnchor" => ChartAnchor::OneCell {
                from,
                width,
                height,
            },
            _ => ChartAnchor::Absolute {
                x,
                y,
                width,
                height,
            },
        };
        frames.push(Frame { name, macro_name, description, anchor, id, edit_as, hidden, prints, locked });
    }
    Ok((frames, other_objects))
}

/// Which of a series' data an element under `c:ser` holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Name,
    Categories,
    Values,
    BubbleSizes,
    /// A custom error amount's `c:plus` or `c:minus` (dc-zjsg.6).
    ErrorPlus,
    ErrorMinus,
    /// The cells whose texts the labels show.
    LabelCells,
}

fn read_chart(
    package: &Package,
    part: &str,
    name: String,
    anchor: ChartAnchor,
    budget: &mut PointBudget,
) -> Result<Chart, LoadError> {
    let xml = read_xml(package, part)?;
    let mut chart = read_chart_xml_within(&xml, part, name, anchor, budget)?;
    for used in package.relationships_of(Some(part)).iter().flat_map(|own| own.items()) {
        let Some(number) = used.resolved.as_deref().filter(|_| used.kind.contains("/2011/relationships/chart")).and_then(|part| companion_number(package, part)) else { continue };
        match used.kind.rsplit('/').next() {
            Some("chartStyle") => chart.looks.style = number,
            Some("chartColorStyle") => chart.looks.colors = u8::try_from(number).unwrap_or_default(),
            _ => {}
        }
    }
    Ok(chart)
}

/// The `id` of a chart's style or color part.
fn companion_number(package: &Package, part: &str) -> Option<u16> {
    let bytes = package.read_part(part).ok()?;
    let start = std::str::from_utf8(&bytes[..bytes.len().min(4096)]).or_else(|error| std::str::from_utf8(&bytes[..error.valid_up_to()])).ok()?;
    let root = &start[start.find("Style ").or_else(|| start.find("Style\n"))?..];
    let root = &root[..root.find('>')?];
    root.split_once(" id=\"")?.1.split_once('"')?.0.parse().ok()
}

/// The chart in `xml`, the part of `chart` as a save has it so far; `None` where it is no classic chart.
pub(crate) fn read_again(xml: &XmlPart, chart: &Chart) -> Option<Chart> {
    let mut budget = PointBudget { older: chart.looks.older, ..PointBudget::default() };
    read_chart_xml_within(xml, &chart.part, String::new(), chart.anchor.clone(), &mut budget).ok()
}

/// [`read_chart_xml_within`] a budget of its own.
#[cfg(test)]
fn read_chart_xml(
    xml: &XmlPart,
    part: &str,
    name: String,
    anchor: ChartAnchor,
) -> Result<Chart, LoadError> {
    read_chart_xml_within(xml, part, name, anchor, &mut PointBudget::default())
}

fn read_chart_xml_within(
    xml: &XmlPart,
    part: &str,
    name: String,
    anchor: ChartAnchor,
    budget: &mut PointBudget,
) -> Result<Chart, LoadError> {
    let mut events = Events::new(xml);
    events.root(
        CHART_NAMESPACE,
        "chartSpace",
        "the document element is not a chart",
    )?;
    let mut chart = Chart {
        shapes: Vec::new(),
        looks: calc_doc_model::ChartLooks {
            rounded: !budget.older,
            older: budget.older,
            blanks: if budget.older { calc_doc_model::ChartBlanks::Gap } else { calc_doc_model::ChartBlanks::Zero },
            ..Default::default()
        },
        edit_as: None,
        part: part.to_owned(),
        name,
        description: None,
        hidden: false,
        prints: true,
        locked: true,
        anchor,
        drawing_id: None,
        made: false,
        followed_edits: 0,
        copy_of: None,
        lang: None,
        unique_next: 0,
        title: None,
        title_formula: None,
        auto_title_deleted: false,
        plot_visible_only: true,
        legend: None,
        plots: Vec::new(),
        axes: Vec::new(),
        text_style: Default::default(),
        element_text: Default::default(),
        area_fill: None,
        plot_fill: None,
        area_paint: Default::default(),
        plot_paint: Default::default(),
        data_table: None,
        area_border: Default::default(),
        plot_border: Default::default(),
        element_text_complex: Default::default(),
        element_paint: Default::default(),
        element_turn: Default::default(),
        element_place: Default::default(),
        legend_hidden: Default::default(),
        kept_formulas: Vec::new(),
        settings: Default::default(),
    };
    // The path of local names below chartSpace, and where in a series the reading is.
    let mut path: Vec<String> = Vec::new();
    let mut filter_list = false;
    let mut filter_extension = false;
    let mut filter_wrapper = false;
    let mut series_depth = None;
    let mut series_orders = Vec::<Option<u32>>::new();
    let mut slot: Option<Slot> = None;
    let mut point: Option<usize> = None;
    // The level of names that is read, the last one first, where the categories have several.
    let mut level = 0usize;
    let (mut title_default, mut title_run, mut title_end) = (
        calc_doc_model::ChartTextStyle::default(),
        calc_doc_model::ChartTextStyle::default(),
        calc_doc_model::ChartTextStyle::default(),
    );
    let mut title_paragraphs = 0;
    let mut title_runs = 0;
    let mut title = String::new();
    let mut title_cache: Option<String> = None;
    let mut legend_entry: Option<u32> = None;
    let mut axis_title_has_field = false;
    let mut axis_tick_position_seen = false;
    let mut axis_number_format_seen = false;
    let (mut grid_seen, mut grid_shape_seen, mut grid_line_seen, mut grid_fill_seen, mut grid_invalid) = (false, false, false, false, false);
    let mut grid_color: Option<String> = None;
    let (mut grid_chart, mut grid_plot_area, mut grid_axis) = (false, false, false);
    let (mut axis_shape_seen, mut axis_line_seen, mut axis_line_invalid, mut axis_no_fill_seen) = (false, false, false, false);
    let mut axis_scope = false;
    let (mut color_shape_seen, mut color_line_seen, mut color_fill_seen, mut color_invalid) = (false, false, false, false);
    let mut axis_color: Option<String> = None;
    let mut colour_end = None;
    loop {
        let next = match colour_end.take() {
            Some(end) => Some(XmlEvent::End(end)),
            None => events.next()?,
        };
        let element = match next {
            Some(XmlEvent::Start(element)) => element,
            Some(XmlEvent::End(_)) => {
                if series_depth == Some(path.len()) {
                    series_depth = None;
                }
                match path.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
                    ["chart", "plotArea", _, "extLst", "ext", _] => {
                        filter_wrapper = false;
                    }
                    ["chart", "plotArea", kind, "extLst", "ext"] if kind.ends_with("Chart") => {
                        filter_extension = false;
                    }
                    ["chart", "plotArea", kind, "extLst"] if kind.ends_with("Chart") => {
                        filter_list = false;
                    }
                    ["chart", "plotArea", kind] if kind.ends_with("Chart") => {
                        if let Some(plot) = chart.plots.last_mut()
                            && plot.series.iter().any(|series| series.filtered)
                        {
                            // Filtered records occur after the visible series in the XML.
                            // c:idx is a colour identity, while c:order gives the collection order.
                            let mut series: Vec<_> = std::mem::take(&mut plot.series)
                                .into_iter()
                                .zip(series_orders.drain(..))
                                .collect();
                            series.sort_by_key(|(series, order)| (order.unwrap_or(series.index), series.index));
                            plot.series = series.into_iter().map(|(series, _)| series).collect();
                        }
                        series_orders.clear();
                    }
                    ["chart", "plotArea", axis] if matches!(*axis, "valAx" | "catAx" | "dateAx" | "serAx") => {
                        axis_scope = false;
                        (axis_shape_seen, axis_line_seen, axis_line_invalid, axis_no_fill_seen) = (false, false, false, false);
                        (color_shape_seen, color_line_seen, color_fill_seen, color_invalid) = (false, false, false, false);
                        axis_color = None;
                        grid_axis = false;
                        (grid_seen, grid_shape_seen, grid_line_seen, grid_fill_seen, grid_invalid) = (false, false, false, false, false);
                        grid_color = None;
                    }
                    ["chart", "plotArea"] => grid_plot_area = false,
                    ["chart"] => grid_chart = false,
                    _ => {}
                }
                match path.pop().as_deref() {
                    None => break,
                    Some("tx" | "cat" | "val" | "xVal" | "yVal" | "bubbleSize")
                        if path.last().is_some_and(|p| p == "ser") =>
                    {
                        slot = None;
                    }
                    Some("datalabelsRange") => slot = None,
                    Some("plus" | "minus") if path.last().is_some_and(|p| p == "errBars") => {
                        slot = None;
                    }
                    _ => {}
                }
                continue;
            }
            Some(XmlEvent::Text(_)) => continue,
            None => return Err(events.invalid("the part ends inside chartSpace")),
        };
        let local = element.name.local.as_str().to_owned();
        let parent = path.last().map(String::as_str);
        let in_title = path.len() >= 2 && path[0] == "chart" && path[1] == "title";
        let in_axis_title = path.len() >= 6
            && path[0] == "chart"
            && path[1] == "plotArea"
            && matches!(path[2].as_str(), "valAx" | "catAx" | "dateAx" | "serAx")
            && path[3..6] == ["title", "tx", "rich"];
        let val = if local == "schemeClr" {
            let (colour, end) = scheme_colour(&mut events, &element)?;
            colour_end = Some(end);
            colour
        } else {
            element.attribute("val").map(str::to_owned)
        };
        let names = path.iter().map(String::as_str).collect::<Vec<_>>();
        if matches!(names.as_slice(), ["chart", "plotArea", kind] if kind.ends_with("Chart"))
            && local == "extLst"
        {
            filter_list = element.name.is(CHART_NAMESPACE, "extLst");
        }
        if filter_list
            && matches!(names.as_slice(), ["chart", "plotArea", _, "extLst"])
            && local == "ext"
        {
            filter_extension = element.name.is(CHART_NAMESPACE, "ext")
                && element.attribute("uri").is_some_and(|uri| uri.eq_ignore_ascii_case(FILTER_EXTENSION));
        }
        if filter_extension
            && let ["chart", "plotArea", kind, "extLst", "ext"] = names.as_slice()
        {
            filter_wrapper = element.name.namespace.as_deref() == Some(FILTER_CHART_NAMESPACE)
                && filtered_series_element(kind) == Some(local.as_str());
        }
        if local == "ser" {
            let visible = matches!(names.as_slice(), ["chart", "plotArea", kind] if kind.ends_with("Chart"))
                && element.name.is(CHART_NAMESPACE, "ser");
            let filtered = filter_wrapper
                && matches!(names.as_slice(), ["chart", "plotArea", _, "extLst", "ext", _])
                && element.name.is(FILTER_CHART_NAMESPACE, "ser");
            if let Some(plot) = chart.plots.last_mut()
                && (visible || filtered)
            {
                // What a series leaves out is on (docs/research/charts-2026-12-23).
                plot.series.push(ChartSeries {
                    filtered,
                    smooth: !budget.older && matches!(plot.kind.as_str(), "lineChart" | "scatterChart"),
                    invert: !budget.older && matches!(plot.kind.as_str(), "barChart" | "bar3DChart"),
                    ..ChartSeries::default()
                });
                series_orders.push(None);
                path.push(local);
                series_depth = Some(path.len());
            } else {
                events.skip()?;
            }
            continue;
        }
        if names.is_empty() && local == "chart" { grid_chart = element.name.is(CHART_NAMESPACE, "chart"); }
        if names.as_slice() == ["chart"] && local == "plotArea" { grid_plot_area = grid_chart && element.name.is(CHART_NAMESPACE, "plotArea"); }
        if names.as_slice() == ["chart", "plotArea"] && matches!(local.as_str(), "valAx" | "catAx" | "dateAx" | "serAx") {
            axis_scope = grid_plot_area && element.name.is(CHART_NAMESPACE, &local);
        }
        if axis_scope {
        if matches!(names.as_slice(), ["chart", "plotArea", axis] if axis.ends_with("Ax"))
            && element.name.is(CHART_NAMESPACE, "spPr") {
            if axis_shape_seen { axis_line_invalid = true; }
            axis_shape_seen = true;
        }
        if matches!(names.as_slice(), ["chart", "plotArea", axis, "spPr"] if axis.ends_with("Ax"))
            && element.name.is("http://schemas.openxmlformats.org/drawingml/2006/main", "ln") {
            if axis_line_seen { axis_line_invalid = true; }
            axis_line_seen = true;
        }
        if matches!(names.as_slice(), ["chart", "plotArea", axis, "spPr", "ln"] if axis.ends_with("Ax")) {
            if element.name.is("http://schemas.openxmlformats.org/drawingml/2006/main", "noFill") && !axis_no_fill_seen {
                axis_no_fill_seen = true;
            } else { axis_line_invalid = true; }
        }
        if axis_line_invalid && let Some(axis) = chart.axes.last_mut() { axis.line_hidden = false; }
        if axis_shape_seen && axis_line_seen && axis_no_fill_seen && !axis_line_invalid && let Some(axis) = chart.axes.last_mut() { axis.line_hidden = true; }
        }
        if names.as_slice() == ["chart", "plotArea"] && local == "valAx" { grid_axis = grid_plot_area && element.name.is(CHART_NAMESPACE, "valAx"); }
        // The outline of the chart area and of the plot area (dc-oxh8w.61).
        {
            let outline = match names.as_slice() {
                ["spPr"] | ["spPr", "ln"] | ["spPr", "ln", "solidFill"] => Some(&mut chart.area_border),
                ["chart", "plotArea", "spPr"] | ["chart", "plotArea", "spPr", "ln"] | ["chart", "plotArea", "spPr", "ln", "solidFill"] => {
                    Some(&mut chart.plot_border)
                }
                _ => None,
            };
            if let Some(border) = outline {
                match (names.last().copied(), local.as_str()) {
                    (Some("spPr"), "ln") => {
                        border.width = element.attribute("w").and_then(|w| w.parse().ok());
                    }
                    (Some("ln"), "noFill") => border.none = true,
                    (Some("ln"), "prstDash") => border.dash = val.clone(),
                    (Some("solidFill"), "srgbClr") => {
                        border.color = val.clone().filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()));
                    }
                    _ => {}
                }
            }
        }
        let drawing = "http://schemas.openxmlformats.org/drawingml/2006/main";
        if axis_scope && matches!(chart.axes.last().map(|axis| axis.kind.as_str()), Some("catAx" | "valAx")) {
            if matches!(names.as_slice(), ["chart", "plotArea", "catAx" | "valAx"]) && element.name.is(CHART_NAMESPACE, "spPr") {
                if color_shape_seen || !element.attributes.is_empty() { color_invalid = true; }
                color_shape_seen = true;
            }
            if matches!(names.as_slice(), ["chart", "plotArea", "catAx" | "valAx", "spPr"]) {
                if !element.name.is(drawing, "ln") || color_line_seen || !element.attributes.is_empty() { color_invalid = true; }
                color_line_seen = true;
            }
            if matches!(names.as_slice(), ["chart", "plotArea", "catAx" | "valAx", "spPr", "ln"]) {
                if !element.name.is(drawing, "solidFill") || color_fill_seen || !element.attributes.is_empty() { color_invalid = true; }
                color_fill_seen = true;
            }
            if matches!(names.as_slice(), ["chart", "plotArea", "catAx" | "valAx", "spPr", "ln", "solidFill"]) {
                let color = element.attribute("val");
                if !element.name.is(drawing, "srgbClr") || axis_color.is_some() || element.attributes.len() != 1
                    || !color.is_some_and(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit())) {
                    color_invalid = true;
                } else { axis_color = color.map(|c| c.to_ascii_uppercase()); }
            }
            if matches!(names.as_slice(), ["chart", "plotArea", "catAx" | "valAx", "spPr", "ln", "solidFill", "srgbClr"]) { color_invalid = true; }
            if let Some(axis) = chart.axes.last_mut() {
                if color_invalid { axis.line_color = None; }
                else if color_shape_seen && color_line_seen && color_fill_seen && axis_color.is_some() { axis.line_color = axis_color.clone(); }
            }
        }
        if grid_axis {
        if names.as_slice() == ["chart", "plotArea", "valAx"] && element.name.is(CHART_NAMESPACE, "majorGridlines") {
            if grid_seen || !element.attributes.is_empty() { grid_invalid = true; }
            grid_seen = true;
        }
        if names.as_slice() == ["chart", "plotArea", "valAx", "majorGridlines"] {
            if !element.name.is(CHART_NAMESPACE, "spPr") || grid_shape_seen || !element.attributes.is_empty() { grid_invalid = true; }
            grid_shape_seen = true;
        }
        if names.as_slice() == ["chart", "plotArea", "valAx", "majorGridlines", "spPr"] {
            if !element.name.is(drawing, "ln") || grid_line_seen || !element.attributes.is_empty() { grid_invalid = true; }
            grid_line_seen = true;
        }
        if names.as_slice() == ["chart", "plotArea", "valAx", "majorGridlines", "spPr", "ln"] {
            if !element.name.is(drawing, "solidFill") || grid_fill_seen || !element.attributes.is_empty() { grid_invalid = true; }
            grid_fill_seen = true;
        }
        if names.as_slice() == ["chart", "plotArea", "valAx", "majorGridlines", "spPr", "ln", "solidFill"] {
            let color = element.attribute("val");
            if !element.name.is(drawing, "srgbClr") || grid_color.is_some() || element.attributes.len() != 1
                || !color.is_some_and(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit())) {
                grid_invalid = true;
            } else { grid_color = color.map(|c| c.to_ascii_uppercase()); }
        }
        if names.as_slice() == ["chart", "plotArea", "valAx", "majorGridlines", "spPr", "ln", "solidFill", "srgbClr"] {
            grid_invalid = true;
        }
        if let Some(axis) = chart.axes.last_mut() {
            if grid_invalid { axis.major_gridline_color = None; }
            else if grid_seen && grid_shape_seen && grid_line_seen && grid_fill_seen && grid_color.is_some() {
                axis.major_gridline_color = grid_color.clone();
            }
        }
        }
        if element.name.is(CHART_NAMESPACE, "dLbls") {
            let names = path.iter().map(String::as_str).collect::<Vec<_>>();
            let series_scope = series_depth == Some(path.len());
            let plot_scope = matches!(names.as_slice(), ["chart", "plotArea", kind] if kind.ends_with("Chart"));
            if series_scope || plot_scope {
                let (simple, linked, mut shown) = read_simple_value_labels(&mut events, budget.older)?;
                if plot_scope {
                    // Labels of single points are a series' own.
                    shown.points.iter_mut().for_each(|(_, point)| point.source = None);
                }
                if let Some(plot) = chart.plots.last_mut() {
                    if series_scope {
                        if let Some(series) = plot.series.last_mut() {
                            series.labels = Some(shown);
                        }
                    } else {
                        plot.labels = Some(shown);
                    }
                    let setting = if series_scope {
                        plot.series.last_mut().map(|series| (&mut series.show_values, &mut series.value_labels_source_linked))
                    } else { Some((&mut plot.show_values, &mut plot.value_labels_source_linked)) };
                    if let Some((setting, source_linked)) = setting {
                        let valid = setting.is_none() && simple;
                        *setting = Some(valid);
                        *source_linked = valid && linked;
                    }
                }
                continue;
            }
        }
        if path.is_empty() && element.name.is(CHART_NAMESPACE, "txPr") {
            chart.text_style = read_text_style(&mut events)?;
            continue;
        }
        if element.name.is(CHART_NAMESPACE, "txPr") {
            if path.iter().map(String::as_str).eq(["chart", "plotArea", "dTable"]) {
                let text = read_text_style(&mut events)?;
                if let Some(table) = &mut chart.data_table {
                    table.text = text;
                }
                continue;
            }
            let target = match path
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .as_slice()
            {
                ["chart", "title"] => Some("title".to_owned()),
                ["chart", "legend"] => Some("legend".to_owned()),
                ["chart", "legend", "legendEntry"] => legend_entry.map(|entry| format!("legend-entry:{entry}")),
                ["chart", "plotArea", axis, "title"] if axis.ends_with("Ax") => {
                    chart.axes.last().map(|a| format!("axis-title:{}", a.id))
                }
                ["chart", "plotArea", axis] if axis.ends_with("Ax") => {
                    chart.axes.last().map(|a| format!("axis:{}", a.id))
                }
                _ => None,
            };
            if let Some(target) = target {
                let mut turn = None;
                let (style, complex, _) = read_text_style_shape(&mut events, &mut turn, &mut None, &mut (None, None))?;
                put_turn(&mut chart, &target, turn);
                if complex {
                    chart.element_text_complex.insert(target.clone());
                }
                if style != Default::default() {
                    merge_font(chart.element_text.entry(target).or_default(), style);
                }
                continue;
            }
        }
        if in_title
            && element.name.namespace.as_deref()
                == Some("http://schemas.openxmlformats.org/drawingml/2006/main")
        {
            let names = path.iter().skip(2).map(String::as_str).collect::<Vec<_>>();
            if matches!((names.as_slice(), local.as_str()), (["tx", "rich"], "p")) {
                title_paragraphs += 1;
            }
            if matches!(
                (names.as_slice(), local.as_str()),
                (["tx", "rich", "p"], "r")
            ) {
                title_runs += 1;
            }
            if title_paragraphs > 1
                || title_runs > 1
                || matches!(
                    (names.as_slice(), local.as_str()),
                    (["tx", "rich", "p"], "fld" | "br")
                )
            {
                chart.element_text_complex.insert("title".into());
            }
            let run = matches!(
                names.as_slice(),
                ["tx", "rich", "p", "pPr", "defRPr"]
                    | ["tx", "rich", "p", "r", "rPr"]
                    | ["tx", "rich", "p", "endParaRPr"]
            );
            let properties = matches!(
                (names.as_slice(), local.as_str()),
                (["tx", "rich", "p", "pPr"], "defRPr")
                    | (["tx", "rich", "p", "r"], "rPr")
                    | (["tx", "rich", "p"], "endParaRPr")
            );
            let layer = if names.iter().any(|n| *n == "r") {
                &mut title_run
            } else if names.last() == Some(&"endParaRPr") || local == "endParaRPr" {
                &mut title_end
            } else {
                &mut title_default
            };
            if properties {
                font_attributes(layer, &element);
                chart.looks.title_bold |= local == "defRPr" && element.attribute("b").is_none();
            }
            if local == "latin" && run {
                layer.family = element.attribute("typeface").map(str::to_owned);
            }
            if matches!(local.as_str(), "srgbClr" | "schemeClr")
                && names.last() == Some(&"solidFill")
                && matches!(
                    &names[..names.len() - 1],
                    ["tx", "rich", "p", "pPr", "defRPr"]
                        | ["tx", "rich", "p", "r", "rPr"]
                        | ["tx", "rich", "p", "endParaRPr"]
                )
            {
                layer.color = val.clone();
            }
        }
        read_paint(&mut chart, &names, series_depth, &element, &local, val.as_deref());
        if in_axis_title && element.name.namespace.as_deref() == Some("http://schemas.openxmlformats.org/drawingml/2006/main") {
            axis_title_font(&mut chart, &names[6..], &element, &local, val.as_deref());
        }
        read_place(&mut chart, &names, &local, val.as_deref());
        match (names.as_slice(), local.as_str()) {
            (["chart", "legend", "legendEntry"], "idx") => legend_entry = val.as_deref().and_then(|val| val.trim().parse().ok()),
            (["chart", "legend", "legendEntry"], "delete") if !matches!(val.as_deref(), Some("0" | "false")) => {
                chart.legend_hidden.extend(legend_entry);
            }
            (["chart", "title", "tx", "rich"], "bodyPr") => {
                put_turn(&mut chart, "title", element.attribute("rot").and_then(|rot| rot.parse().ok()));
            }
            (["chart", "plotArea", axis, "title", "tx", "rich"], "bodyPr") if axis.ends_with("Ax") => {
                if let Some(target) = chart.axes.last().map(|axis| format!("axis-title:{}", axis.id)) {
                    put_turn(&mut chart, &target, element.attribute("rot").and_then(|rot| rot.parse().ok()));
                }
            }
            _ => {}
        }
        let mut plot = chart.plots.last_mut();
        // The outline of a series (dc-oxh8w.67).
        if names.len() >= 2 && names[names.len() - 2..] == ["ser", "spPr"] && local == "ln" {
            if let Some(series) = plot.as_mut().and_then(|plot| plot.series.last_mut()) {
                series.line.width = element.attribute("w").and_then(|w| w.parse().ok());
            }
        } else if names.len() >= 3 && names[names.len() - 3..] == ["ser", "spPr", "ln"] {
            if let Some(series) = plot.as_mut().and_then(|plot| plot.series.last_mut()) {
                match local.as_str() {
                    "noFill" => series.line.none = true,
                    "prstDash" => series.line.dash = val.clone(),
                    _ => {}
                }
            }
        } else if names.len() >= 4 && names[names.len() - 4..] == ["ser", "spPr", "ln", "solidFill"] && local == "srgbClr" {
            if let Some(series) = plot.as_mut().and_then(|plot| plot.series.last_mut()) {
                series.line.color = val.clone().filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
        // Where the lines of a title stand.
        if local == "pPr" && (in_title || names.get(..4).is_some_and(|names| names[..2] == ["chart", "plotArea"] && names[3] == "title")) {
            let target = if in_title { Some("title".to_owned()) } else { chart.axes.last().map(|axis| format!("axis-title:{}", axis.id)) };
            if let Some(target) = target {
                if let Some(align) = element.attribute("algn").filter(|align| *align != "ctr") {
                    chart.settings.insert(format!("{target}/algn"), align.to_owned());
                }
                if let Some(on) = element.attribute("rtl") {
                    chart.settings.insert(format!("{target}/rtl"), u8::from(matches!(on, "1" | "true")).to_string());
                }
            }
        }
        match (parent, local.as_str()) {
            (_, "fld") if in_axis_title
                && element.name.namespace.as_deref()
                    == Some("http://schemas.openxmlformats.org/drawingml/2006/main") =>
            {
                axis_title_has_field = true;
                if let Some(axis) = chart.axes.last_mut() {
                    axis.title = None;
                }
            }
            (_, "p" | "br") if in_axis_title
                && !axis_title_has_field
                && element.name.namespace.as_deref()
                    == Some("http://schemas.openxmlformats.org/drawingml/2006/main") =>
            {
                if let Some(title) = chart.axes.last_mut().and_then(|axis| axis.title.as_mut())
                    && !title.is_empty()
                {
                    title.push('\n');
                }
            }
            // Without a text of its own Excel writes the title itself.
            (_, title @ ("title" | "tx")) if names.starts_with(&["chart", "plotArea"])
                && names.get(2).is_some_and(|axis| axis.ends_with("Ax")) && names[3..] == ["title"][..usize::from(title == "tx")]
                && element.name.namespace.as_deref() == Some(CHART_NAMESPACE) =>
            {
                if let Some(axis) = chart.axes.last_mut() {
                    axis.title = (title == "title").then(|| "Axis Title".to_owned());
                }
            }
            // A title that shows a cell, with the text the file last saw there.
            (_, "f" | "v") if names.starts_with(&["chart", "plotArea"]) && names.get(3..6) == Some(&["title", "tx", "strRef"])
                && names[2].ends_with("Ax") && element.name.namespace.as_deref() == Some(CHART_NAMESPACE) =>
            {
                let text = events.text()?;
                if let Some(axis) = chart.axes.last_mut() {
                    if local == "f" {
                        axis.title.get_or_insert_default();
                        axis.title_formula = Some(text);
                    } else {
                        axis.title = Some(text);
                    }
                }
                continue;
            }
            (_, "t") if in_axis_title
                && !axis_title_has_field
                && element.name.namespace.as_deref()
                    == Some("http://schemas.openxmlformats.org/drawingml/2006/main") =>
            {
                let text = events.text()?;
                if let Some(axis) = chart.axes.last_mut() {
                    axis.title.get_or_insert_with(String::new).push_str(&text);
                }
                continue;
            }
            (Some("plotArea"), "valAx" | "catAx" | "dateAx" | "serAx")
                if element.name.namespace.as_deref() == Some(CHART_NAMESPACE) =>
            {
                axis_title_has_field = false;
                axis_tick_position_seen = false;
                axis_number_format_seen = false;
                (grid_seen, grid_shape_seen, grid_line_seen, grid_fill_seen, grid_invalid) = (false, false, false, false, false);
                grid_color = None;
                (axis_shape_seen, axis_line_seen, axis_line_invalid, axis_no_fill_seen) = (false, false, false, false);
                chart.axes.push(calc_doc_model::ChartAxis {
                    // Without the elements an axis has crosses for both, as the schema's default says and Excel draws
                    // (docs/research/charts-2026-12-23, r5b).
                    deleted: !budget.older && element.name.namespace.as_deref() == Some(CHART_NAMESPACE),
                    major_tick: Some(if budget.older { "out" } else { "cross" }.into()),
                    minor_tick: Some(if budget.older { "none" } else { "cross" }.into()),
                    kind: local.clone(),
                    ..Default::default()
                });
            }
            (Some("valAx" | "catAx" | "dateAx" | "serAx"), "delete")
                if element.name.namespace.as_deref() == Some(CHART_NAMESPACE) =>
            {
                if let Some(axis) = chart.axes.last_mut() {
                    axis.deleted = matches!(val.as_deref(), None | Some("1" | "true"));
                }
            }
            (Some("valAx" | "catAx" | "dateAx" | "serAx"), "numFmt") if element.name.namespace.as_deref() == Some(CHART_NAMESPACE) => {
                if let Some(axis) = chart.axes.last_mut() {
                    let code = element.attribute("formatCode");
                    axis.number_format = if !axis_number_format_seen && matches!(element.attribute("sourceLinked"), Some("0" | "false"))
                        && code.is_some_and(|c| !c.is_empty() && c.chars().count() <= 255) {
                        code.map(str::to_owned)
                    } else { None };
                    axis_number_format_seen = true;
                }
            }
            (Some("valAx" | "catAx" | "dateAx" | "serAx"), "tickLblPos")
                if element.name.namespace.as_deref() == Some(CHART_NAMESPACE) => {
                if let Some(axis) = chart.axes.last_mut() {
                    axis.tick_labels_hidden = !axis_tick_position_seen && val.as_deref() == Some("none");
                    axis.labels_at = val.filter(|at| matches!(at.as_str(), "low" | "high"));
                    axis_tick_position_seen = true;
                }
            }
            (
                Some("valAx" | "catAx" | "dateAx" | "serAx"),
                "axId" | "crossAx" | "axPos" | "majorUnit" | "crossBetween",
            ) if element.name.namespace.as_deref() == Some(CHART_NAMESPACE) => {
                if let Some(axis) = chart.axes.last_mut() {
                    match local.as_str() {
                        "axId" => axis.id = val.as_deref().and_then(axis_number).unwrap_or(0),
                        "axPos" => axis.position = val,
                        "crossBetween" => axis.cross_between = val,
                        "crossAx" => axis.cross_axis = val.as_deref().and_then(axis_number),
                        _ => axis.major_unit = val,
                    }
                }
            }
            (Some("scaling"), "min" | "max" | "orientation" | "logBase")
                if element.name.namespace.as_deref() == Some(CHART_NAMESPACE)
                    && path.len() == 4
                    && path[0] == "chart"
                    && path[1] == "plotArea"
                    && path[2].ends_with("Ax") =>
            {
                if let Some(axis) = chart.axes.last_mut() {
                    match local.as_str() {
                        "min" => axis.minimum = val,
                        "max" => axis.maximum = val,
                        "orientation" => axis.reversed = val.as_deref() == Some("maxMin"),
                        _ => axis.log_base = val,
                    }
                }
            }
            (Some("chart"), "autoTitleDeleted") => {
                chart.auto_title_deleted = matches!(val.as_deref(), Some("1" | "true"));
            }
            (Some("chart"), "plotVisOnly")
                if element.name.namespace.as_deref() == Some(CHART_NAMESPACE) =>
            {
                chart.plot_visible_only = !matches!(val.as_deref(), Some("0" | "false"));
            }
            (Some("chart"), "legend") => chart.legend = Some("r".to_owned()),
            (Some("legend"), "legendPos") => chart.legend = val.or(Some("r".to_owned())),
            (Some("plotArea"), kind) if kind.ends_with("Chart") => {
                chart.plots.push(ChartPlot {
                    kind: kind.to_owned(),
                    // Without `c:varyColors` the points vary, and a line has markers whatever its plot says.
                    vary_colors: !budget.older,
                    markers: kind == "lineChart",
                    bar_gap: if local.starts_with("bar") { 150 } else { 0 },
                    ..ChartPlot::default()
                });
            }
            (Some(p), "axId")
                if p.ends_with("Chart")
                    && element.name.namespace.as_deref() == Some(CHART_NAMESPACE) =>
            {
                if let (Some(plot), Some(id)) = (plot, val.as_deref().and_then(axis_number)) {
                    plot.axis_ids.push(id);
                }
            }
            (Some(p), "barDir") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.bar_direction = val;
                }
            }
            (Some(p), "grouping") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.grouping = val;
                }
            }
            (Some(p), "varyColors") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.vary_colors = matches!(val.as_deref(), Some("1" | "true") | None);
                }
            }
            (Some("ser"), "errBars") => {
                if let Some(series) = plot.and_then(|plot| plot.series.last_mut()) {
                    series.error_bars.push(calc_doc_model::ChartErrorBars::default());
                }
            }
            (Some("ext"), "datalabelsRange") if path.len() >= 3 && path[path.len() - 3] == "ser" && element.name.is(FILTER_CHART_NAMESPACE, "datalabelsRange") => {
                slot = Some(Slot::LabelCells);
            }
            (Some("errBars"), "plus" | "minus")
                if path.len() >= 2 && path[path.len() - 2] == "ser" =>
            {
                slot = Some(if local == "plus" { Slot::ErrorPlus } else { Slot::ErrorMinus });
            }
            (Some("errBars"), "errDir" | "errBarType" | "errValType" | "noEndCap" | "val")
                if path.len() >= 2 && path[path.len() - 2] == "ser" =>
            {
                if let Some(bars) = plot.and_then(|plot| plot.series.last_mut()).and_then(|s| s.error_bars.last_mut()) {
                    match local.as_str() {
                        "errDir" => bars.direction = val,
                        "errBarType" => bars.kind = val,
                        "errValType" => bars.value_type = val,
                        "noEndCap" => bars.end_cap = !matches!(val.as_deref(), Some("1" | "true") | None),
                        _ => bars.value = val,
                    }
                }
            }
            (Some(p), "dropLines") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.drop_lines = true;
                }
            }
            (Some("ser"), "trendline") => {
                if let Some(series) = plot.and_then(|plot| plot.series.last_mut()) {
                    series.trendlines.push(calc_doc_model::ChartTrendline::default());
                }
            }
            (Some("trendline"), "trendlineType" | "order" | "period" | "forward" | "backward" | "intercept" | "dispEq" | "dispRSqr")
                if path.len() >= 2 && path[path.len() - 2] == "ser" =>
            {
                if let Some(line) = plot.and_then(|plot| plot.series.last_mut()).and_then(|s| s.trendlines.last_mut()) {
                    match local.as_str() {
                        "trendlineType" => line.kind = val.unwrap_or_else(|| "linear".into()),
                        "order" => line.order = val.and_then(|v| v.trim().parse().ok()),
                        "period" => line.period = val.and_then(|v| v.trim().parse().ok()),
                        "forward" => line.forward = val,
                        "backward" => line.backward = val,
                        "dispEq" => line.shows_equation = !matches!(val.as_deref(), Some("0" | "false")),
                        "dispRSqr" => line.shows_r_squared = !matches!(val.as_deref(), Some("0" | "false")),
                        _ => line.intercept = val,
                    }
                }
            }
            (Some("trendline"), "name") => {
                let name = events.text()?;
                if let Some(line) = plot.and_then(|plot| plot.series.last_mut()).and_then(|s| s.trendlines.last_mut()) {
                    line.name = Some(name).filter(|name| !name.is_empty());
                }
                continue;
            }
            (Some("trendlineLbl"), "numFmt") => {
                let code = element.attribute("formatCode").map(str::to_owned).filter(|code| !code.eq_ignore_ascii_case("general"));
                if let Some(line) = plot.and_then(|plot| plot.series.last_mut()).and_then(|s| s.trendlines.last_mut()) {
                    line.label_format = code;
                }
            }
            (Some("ser"), "idx" | "order")
                if element.name.namespace.as_deref() == Some(CHART_NAMESPACE)
                    && series_depth == Some(path.len()) =>
            {
                let value = val.and_then(|v| v.trim().parse().ok());
                if local == "idx" {
                    if let Some(series) = plot.and_then(|plot| plot.series.last_mut()) {
                        series.index = value.unwrap_or(0);
                    }
                } else if let Some(order) = series_orders.last_mut() {
                    *order = value;
                    if let Some(series) = plot.and_then(|plot| plot.series.last_mut()) {
                        series.order = value.filter(|order| *order != series.index);
                    }
                }
            }
            (Some("ser"), "tx" | "cat" | "val" | "xVal" | "yVal" | "bubbleSize") => {
                slot = Some(match local.as_str() {
                    "tx" => Slot::Name,
                    "cat" | "xVal" => Slot::Categories,
                    "bubbleSize" => Slot::BubbleSizes,
                    _ => Slot::Values,
                });
            }
            (Some(p), "radarStyle") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.style = val;
                }
            }
            // The slices of a second plot, by their numbers, with commas between them.
            (Some("ofPieChart"), "custSplit") => {
                if let Some(plot) = plot {
                    plot.settings.insert("custSplit".into(), String::new());
                }
            }
            (Some("custSplit"), "secondPiePt") => {
                if let (Some(plot), Some(point)) = (plot, val.and_then(|v| v.trim().parse::<u32>().ok())) {
                    let points = plot.settings.entry("custSplit".into()).or_default();
                    let comma = if points.is_empty() { "" } else { "," };
                    points.push_str(&format!("{comma}{point}"));
                }
            }
            (Some(p), "ofPieType" | "splitType" | "splitPos" | "secondPieSize" | "serLines" | "showNegBubbles" | "gapDepth" | "shape") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.settings.insert(local.to_string(), val.unwrap_or_else(|| "1".into()));
                }
            }
            (Some(p), "bubbleScale") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.bubble_scale = val.and_then(|v| v.trim().parse().ok());
                }
            }
            (Some("doughnutChart"), "holeSize") => {
                if let (Some(plot), Some(hole)) = (plot, val.and_then(|v| v.trim().trim_end_matches('%').parse().ok())) {
                    plot.hole = hole;
                }
            }
            (Some(p), "firstSliceAng") if p.ends_with("Chart") => {
                if let (Some(plot), Some(angle)) = (plot, val.and_then(|v| v.trim().parse::<u16>().ok())) {
                    plot.first_slice = angle % 360;
                }
            }
            (Some(p), "gapWidth") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.bar_gap = val.and_then(|v| v.trim().trim_end_matches('%').parse().ok()).unwrap_or(150);
                }
            }
            (Some(p), "overlap") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.bar_overlap = val.and_then(|v| v.trim().trim_end_matches('%').parse().ok()).unwrap_or(0);
                }
            }
            (Some(p), "sizeRepresents") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.bubble_width = val.as_deref() == Some("w");
                }
            }
            (Some(p), "hiLowLines") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.high_low_lines = true;
                }
            }
            (Some(p), "wireframe") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.wireframe = val.as_deref().is_none_or(|v| matches!(v, "1" | "true"));
                }
            }
            (Some(p), "upDownBars") if p.ends_with("Chart") => {
                if let Some(plot) = plot {
                    plot.up_down_bars = true;
                }
            }
            // The chart area's and the plot area's own fill (dc-oxh8w.31).
            (Some("solidFill"), "srgbClr")
                if path.iter().map(String::as_str).eq(["spPr", "solidFill"]) =>
            {
                chart.area_fill = val.filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()));
            }
            (Some("solidFill"), "srgbClr")
                if path.iter().map(String::as_str).eq(["chart", "plotArea", "spPr", "solidFill"]) =>
            {
                chart.plot_fill = val.filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()));
            }
            (Some("solidFill"), "srgbClr" | "schemeClr")
                if path.len() >= 3
                    && path[path.len() - 2] == "spPr"
                    && path[path.len() - 3] == "ser" =>
            {
                if let Some(series) = plot.and_then(|plot| plot.series.last_mut()) {
                    series.fill = val;
                }
            }
            (Some("solidFill"), "srgbClr" | "schemeClr")
                if path.len() >= 4
                    && path[path.len() - 4..] == ["ser", "spPr", "ln", "solidFill"] =>
            {
                if let Some(plot) = plot
                    && matches!(plot.kind.as_str(), "lineChart" | "scatterChart")
                    && let Some(series) = plot.series.last_mut()
                    && series.fill.is_none()
                {
                    series.fill = val;
                }
            }
            (_, "f") if in_title => {
                chart.title_formula = Some(events.text()?);
                continue;
            }
            (_, "v") if in_title && path.iter().any(|p| p == "strCache") => {
                title_cache = Some(events.text()?);
                continue;
            }
            // Each paragraph and each break begins a new line.
            (_, "p" | "br") if in_title && names.contains(&"rich") && !title.is_empty() => title.push('\n'),
            (_, "t") if in_title => {
                title.push_str(&events.text()?);
                continue;
            }
            (_, "f") if slot.is_some() => {
                let text = events.text()?;
                if let Some(data) = data_of(&mut chart.plots, slot) {
                    data.formula = Some(text);
                }
                continue;
            }
            (_, "numRef" | "numLit") if slot.is_some() => {
                if let Some(data) = data_of(&mut chart.plots, slot) {
                    data.numeric = true;
                }
            }
            (Some("cat" | "xVal"), "multiLvlStrRef") if slot == Some(Slot::Categories) => level = 0,
            (Some("multiLvlStrCache"), "lvl") if slot == Some(Slot::Categories) => {
                level += 1;
                if level > 1 && let Some(series) = chart.plots.last_mut().and_then(|plot| plot.series.last_mut()) {
                    series.outer_levels.push(Vec::new());
                }
            }
            // A literal ends where it says, also with an empty point.
            (Some("numLit" | "strLit"), "ptCount") if slot.is_some() => {
                let count = val.and_then(|count| count.trim().parse::<usize>().ok()).unwrap_or(0);
                if let Some(data) = data_of(&mut chart.plots, slot)
                    && count <= 1_048_576
                    && data.cache.len() < count
                {
                    if !budget.take(count - data.cache.len()) {
                        return Err(too_many_points(part));
                    }
                    data.cache.resize(count, None);
                }
            }
            (_, "pt") if slot.is_some() => {
                point = element
                    .attribute("idx")
                    .and_then(|idx| idx.trim().parse().ok());
            }
            (Some("pt"), "v") if slot.is_some() => {
                let text = events.text()?;
                let points = if slot == Some(Slot::Categories) && level > 1 && path.iter().any(|name| name == "lvl") {
                    chart.plots.last_mut().and_then(|plot| plot.series.last_mut()?.outer_levels.last_mut())
                } else {
                    data_of(&mut chart.plots, slot).map(|data| &mut data.cache)
                };
                if let (Some(index), Some(points)) = (point, points)
                    && index < 1_048_576
                {
                    if points.len() <= index {
                        if !budget.take(index + 1 - points.len()) {
                            return Err(too_many_points(part));
                        }
                        points.resize(index + 1, None);
                    }
                    points[index] = Some(text);
                }
                continue;
            }
            (Some("tx"), "v") if slot == Some(Slot::Name) => {
                // A name written as text (`c:tx/c:v`).
                let text = events.text()?;
                if let Some(data) = data_of(&mut chart.plots, slot) {
                    data.cache = vec![Some(text)];
                }
                continue;
            }
            _ => {}
        }
        path.push(local);
    }
    // A paragraph break between a rich title's paragraphs is not kept: Excel's title text joins
    // them with a line break, which the title here shows as a space.
    chart.title = if !title.is_empty() {
        Some(title)
    } else {
        title_cache
    };
    if title_runs == 0 {
        merge_font(
            chart.element_text.entry("title".into()).or_default(),
            title_end,
        );
    }
    merge_font(
        chart.element_text.entry("title".into()).or_default(),
        title_default,
    );
    merge_font(
        chart.element_text.entry("title".into()).or_default(),
        title_run,
    );
    chart
        .element_text
        .retain(|_, style| *style != Default::default());
    chart.kept_formulas = crate::save::chart::formulas::kept(xml, &mut chart);
    Ok(chart)
}

fn too_many_points(part: &str) -> LoadError {
    LoadError::InvalidPart { part: part.to_owned(), detail: "the workbook's charts cache more points than are read" }
}

/// The plot/filter pairs from MS-ODRAWXML 2.2.1.1.
pub(crate) fn filtered_series_element(plot: &str) -> Option<&'static str> {
    Some(match plot {
        "lineChart" | "line3DChart" => "filteredLineSeries",
        "barChart" | "bar3DChart" => "filteredBarSeries",
        "areaChart" | "area3DChart" => "filteredAreaSeries",
        "surfaceChart" | "surface3DChart" => "filteredSurfaceSeries",
        "scatterChart" => "filteredScatterSeries",
        "radarChart" => "filteredRadarSeries",
        "bubbleChart" => "filteredBubbleSeries",
        _ => return None,
    })
}

/// The data of the last series of the last plot that `slot` names, made when missing.
fn data_of(plots: &mut [ChartPlot], slot: Option<Slot>) -> Option<&mut ChartData> {
    let series = plots.last_mut()?.series.last_mut()?;
    let data = match slot? {
        Slot::Name => &mut series.name,
        Slot::Categories => &mut series.categories,
        Slot::Values => &mut series.values,
        Slot::BubbleSizes => &mut series.bubble_sizes,
        Slot::ErrorPlus => &mut series.error_bars.last_mut()?.plus,
        Slot::ErrorMinus => &mut series.error_bars.last_mut()?.minus,
        Slot::LabelCells => &mut series.label_cells,
    };
    Some(data.get_or_insert_with(ChartData::default))
}

/// Stands before a field in the words that [`read_text_style_shape`] reads.
const FIELD: char = '\u{1}';

/// Only a single showVal flag is safe without modelling per-point and formatting overrides.
fn read_simple_value_labels(events: &mut Events<'_>, older: bool) -> Result<(bool, bool, calc_doc_model::ChartLabels), LoadError> {
    #[derive(Default)]
    struct PointOverride {
        idx: u32,
        value: Option<bool>,
        category: Option<bool>,
        series: Option<bool>,
        percent: Option<bool>,
        position: Option<String>,
        separator: Option<String>,
        deleted: Option<bool>,
        number_format: Option<(String, bool)>,
        source: Option<ChartData>,
        moved: Option<(String, String)>,
        text: calc_doc_model::ChartTextStyle,
        turn: Option<i32>,
        paint: Option<calc_doc_model::ChartPaint>,
        cells: Option<bool>,
        legend_key: Option<bool>,
        bubble_size: Option<bool>,
        fields: bool,
        align: (Option<String>, Option<bool>),
    }
    let mut in_layout = false;
    let mut align = (None, None);
    let mut shown = calc_doc_model::ChartLabels::default();
    // The parts that the labels state. Excel 16.0.20625 shows those that a file of its own time leaves out.
    let mut stated = [false; 4];
    let mut in_separator = false;
    let mut in_leaders = false;
    let mut depth = 0usize;
    let mut count = 0usize;
    let mut valid = true;
    let mut linked = false;
    let mut formats = 0usize;
    // The `c:dLbl` overrides being read (resolved against the series `c:dLbls` once all series flags are read,
    // because OOXML places `<c:dLbl>` before the series-level flags).
    let mut point: Option<PointOverride> = None;
    let mut overrides: Vec<PointOverride> = Vec::new();
    let mut in_point_separator = false;
    // The names below a point's `c:tx`: the cell it shows, and the text of it that is read.
    let mut linked_text: Vec<String> = Vec::new();
    loop {
        match events.next()? {
            Some(XmlEvent::Start(element)) if depth == 0 && element.name.is(CHART_NAMESPACE, "txPr") => {
                shown.text = read_text_style_shape(events, &mut shown.turn, &mut None, &mut align)?.0;
                (shown.align, shown.right_to_left) = std::mem::take(&mut align);
                shown.turn = shown.turn.filter(|turn| turn.abs() <= 5_400_000);
                valid = false;
            }
            Some(XmlEvent::Start(element)) if in_leaders && element.name.local.as_str() == "spPr" => {
                shown.leader_paint = read_label_paint(events)?;
                in_leaders = false;
            }
            Some(XmlEvent::Start(element)) if depth == 0 && element.name.is(CHART_NAMESPACE, "spPr") => {
                shown.paint = read_label_paint(events)?;
                valid = false;
            }
            Some(XmlEvent::Start(element)) if depth == 1 && point.is_some() && element.name.is(CHART_NAMESPACE, "spPr") => {
                let own = read_label_paint(events)?;
                if let Some(point) = &mut point {
                    point.paint = Some(own);
                }
                valid = false;
            }
            // How a point's own label is written, and its own words.
            Some(XmlEvent::Start(element)) if depth == 1 && point.is_some() && element.name.is(CHART_NAMESPACE, "txPr") => {
                let mut turn = None;
                let (own, ..) = read_text_style_shape(events, &mut turn, &mut None, &mut align)?;
                if let Some(point) = &mut point {
                    point.align = std::mem::take(&mut align);
                    merge_font(&mut point.text, own);
                    point.turn = turn.filter(|turn| turn.abs() <= 5_400_000);
                }
                valid = false;
            }
            Some(XmlEvent::Start(element)) if depth == 2 && linked_text == ["tx"] && element.name.is(CHART_NAMESPACE, "rich") => {
                let mut words = Some(String::new());
                let (own, ..) = read_text_style_shape(events, &mut None, &mut words, &mut align)?;
                let fields = words.as_ref().is_some_and(|words| words.contains(FIELD));
                let words = words.map(|words| words.replace(FIELD, ""));
                if let Some(point) = &mut point {
                    point.align = std::mem::take(&mut align);
                    point.fields = fields;
                    merge_font(&mut point.text, own);
                    point.source = words.map(|words| ChartData { cache: vec![Some(words)], ..Default::default() });
                }
                valid = false;
            }
            Some(XmlEvent::Start(element)) => {
                depth += 1;
                let number_format = || element.attribute("formatCode").map(|code| {
                    (code.to_owned(), matches!(element.attribute("sourceLinked"), Some("1" | "true")))
                });
                if depth == 1 && element.name.is(CHART_NAMESPACE, "dLbl") {
                    point = Some(PointOverride::default());
                } else if depth == 2 && element.name.namespace.as_deref() == Some(CHART_NAMESPACE) && let Some(p) = point.as_mut() {
                    let on = matches!(element.attribute("val"), Some("1" | "true") | None);
                    in_layout = element.name.local.as_str() == "layout";
                    match element.name.local.as_str() {
                        "idx" => p.idx = element.attribute("val").and_then(|v| v.parse().ok()).unwrap_or(0),
                        "showVal" => p.value = Some(on),
                        "showCatName" => p.category = Some(on),
                        "showSerName" => p.series = Some(on),
                        "showPercent" => p.percent = Some(on),
                        "showLegendKey" => p.legend_key = Some(on),
                        "showBubbleSize" => p.bubble_size = Some(on),
                        "dLblPos" => p.position = element.attribute("val").map(str::to_owned),
                        "delete" => p.deleted = Some(on),
                        "numFmt" => p.number_format = number_format(),
                        "separator" => in_point_separator = true,
                        "tx" => linked_text.push("tx".into()),
                        _ => {}
                    }
                } else if depth == 4 && element.name.is(FILTER_CHART_NAMESPACE, "showDataLabelsRange") && let Some(p) = point.as_mut() {
                    p.cells = Some(matches!(element.attribute("val"), Some("1" | "true") | None));
                } else if depth == 4 && in_layout && let (Some(p), Some(by)) = (point.as_mut(), element.attribute("val")) {
                    let moved = p.moved.get_or_insert_with(|| ("0".into(), "0".into()));
                    match element.name.local.as_str() {
                        "x" => moved.0 = by.trim().to_owned(),
                        "y" => moved.1 = by.trim().to_owned(),
                        _ => {}
                    }
                } else if depth > 2 && !linked_text.is_empty() {
                    linked_text.push(element.name.local.as_str().to_owned());
                }
                if point.is_none() && matches!(depth, 1 | 3) && element.name.local.as_str() == "leaderLines" {
                    in_leaders = true;
                }
                // Since Excel 2013 labels of any chart can have lines, which an extension says.
                if depth == 3 && point.is_none() && element.name.local.as_str() == "showLeaderLines" {
                    shown.leaders |= matches!(element.attribute("val"), Some("1" | "true") | None);
                }
                if depth == 3 && point.is_none() && element.name.is(FILTER_CHART_NAMESPACE, "showDataLabelsRange") {
                    shown.cells = matches!(element.attribute("val"), Some("1" | "true") | None);
                }
                if depth == 1 && element.name.namespace.as_deref() == Some(CHART_NAMESPACE) {
                    let on = matches!(element.attribute("val"), Some("1" | "true") | None);
                    match element.name.local.as_str() {
                        "showVal" => (shown.value, stated[0]) = (on, true),
                        "showCatName" => (shown.category, stated[1]) = (on, true),
                        "showSerName" => (shown.series, stated[2]) = (on, true),
                        "showPercent" => (shown.percent, stated[3]) = (on, true),
                        "showLegendKey" => shown.legend_key = on,
                        "showBubbleSize" => shown.bubble_size = on,
                        "dLblPos" => shown.position = element.attribute("val").map(str::to_owned),
                        "delete" => shown.deleted = on,
                        "showLeaderLines" => shown.leaders |= on,
                        "numFmt" => shown.number_format = number_format(),
                        "separator" => in_separator = true,
                        _ => {}
                    }
                }
                if depth == 1 && element.name.is(CHART_NAMESPACE, "showVal") {
                    count += 1;
                    valid &= matches!(element.attribute("val"), Some("1" | "true"));
                } else if depth == 1 && element.name.is(CHART_NAMESPACE, "numFmt") {
                    formats += 1;
                    linked = matches!(element.attribute("sourceLinked"), Some("1" | "true") | None)
                        && element.attribute("formatCode").is_some();
                    valid &= linked && formats == 1;
                } else {
                    // A part that is stated as not shown changes nothing.
                    valid &= depth == 1
                        && element.name.namespace.as_deref() == Some(CHART_NAMESPACE)
                        && matches!(element.name.local.as_str(), "showLegendKey" | "showCatName" | "showSerName" | "showPercent" | "showBubbleSize")
                        && matches!(element.attribute("val"), Some("0" | "false"));
                }
            }
            Some(XmlEvent::End(_)) if depth == 0 => break,
            Some(XmlEvent::End(_)) => {
                if depth == 1 && let Some(p) = point.take() {
                    overrides.push(p);
                }
                depth -= 1;
                linked_text.pop();
                in_separator = false;
                in_point_separator = false;
            }
            Some(XmlEvent::Text(text)) => {
                if in_separator && depth == 1 {
                    shown.separator = Some(text.to_string());
                }
                if in_point_separator && depth == 2 && let Some(p) = point.as_mut() {
                    p.separator = Some(text.to_string());
                }
                if let Some(p) = point.as_mut() {
                    let names: Vec<&str> = linked_text.iter().map(String::as_str).collect();
                    match names[..] {
                        ["tx", "strRef", "f"] => p.source.get_or_insert_default().formula = Some(text.trim().to_owned()),
                        ["tx", "strRef", "strCache", "pt", "v"] => p.source.get_or_insert_default().cache = vec![Some(text.to_string())],
                        _ => {}
                    }
                }
                valid &= text.trim().is_empty();
            }
            None => return Err(events.invalid("the part ends inside chart data labels")),
        }
    }
    if !older && !shown.deleted {
        for (part, stated) in [&mut shown.value, &mut shown.category, &mut shown.series, &mut shown.percent].into_iter().zip(stated) {
            *part |= !stated;
            valid &= stated;
        }
    }
    for p in overrides {
        let resolved = calc_doc_model::ChartLabels {
            value: p.value.unwrap_or(shown.value),
            category: p.category.unwrap_or(shown.category),
            series: p.series.unwrap_or(shown.series),
            percent: p.percent.unwrap_or(shown.percent),
            position: p.position.or_else(|| shown.position.clone()),
            separator: p.separator.or_else(|| shown.separator.clone()),
            deleted: p.deleted.unwrap_or(shown.deleted),
            number_format: p.number_format,
            text: {
                let mut text = shown.text.clone();
                merge_font(&mut text, p.text);
                text
            },
            paint: p.paint.unwrap_or_else(|| shown.paint.clone()),
            points: Vec::new(),
            source: p.source,
            moved: p.moved,
            leaders: false,
            leader_paint: Default::default(),
            turn: p.turn,
            cells: p.cells.unwrap_or(shown.cells),
            legend_key: p.legend_key.unwrap_or(shown.legend_key),
            bubble_size: p.bubble_size.unwrap_or(shown.bubble_size),
            fields: p.fields,
            align: p.align.0,
            right_to_left: p.align.1,
        };
        shown.points.push((p.idx, resolved));
    }
    Ok((valid && count == 1, linked, shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chart of `series` line series, each caching one point at `index`.
    fn chart_with_points(series: usize, index: usize) -> XmlPart {
        let one = format!(
            r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:val><c:numRef><c:f>Sheet1!$A:$A</c:f><c:numCache><c:ptCount val="1048576"/><c:pt idx="{index}"><c:v>1</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>"#
        );
        let text = format!(
            r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}"><c:chart><c:plotArea><c:lineChart>{}</c:lineChart></c:plotArea></c:chart></c:chartSpace>"#,
            one.repeat(series)
        );
        XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default())
    }

    /// dz1, dc-zjsg.6: a custom error amount's `c:plus` (a reference with its cache) and `c:minus` (a literal) are
    /// read into the series' error bars, not into its values.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dz1_custom_error_amounts_read_into_the_error_bars() {
        let text = format!(
            r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}"><c:chart><c:plotArea><c:lineChart><c:ser><c:idx val="0"/><c:order val="0"/><c:errBars><c:errBarType val="both"/><c:errValType val="cust"/><c:noEndCap val="0"/><c:plus><c:numRef><c:f>Sheet1!$C$2:$C$3</c:f><c:numCache><c:ptCount val="2"/><c:pt idx="0"><c:v>4</c:v></c:pt><c:pt idx="1"><c:v>5</c:v></c:pt></c:numCache></c:numRef></c:plus><c:minus><c:numLit><c:ptCount val="2"/><c:pt idx="1"><c:v>1.5</c:v></c:pt></c:numLit></c:minus></c:errBars><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f><c:numCache><c:ptCount val="2"/><c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>12</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:lineChart></c:plotArea></c:chart></c:chartSpace>"#
        );
        let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
        let anchor = ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 };
        let chart = read_chart_xml_within(&xml, "chart.xml", "A".into(), anchor, &mut PointBudget::new(1_000)).unwrap();
        let series = &chart.plots[0].series[0];
        let bars = &series.error_bars[0];
        let plus = bars.plus.as_ref().unwrap();
        assert_eq!((plus.formula.as_deref(), plus.numeric), (Some("Sheet1!$C$2:$C$3"), true));
        assert_eq!(plus.cache, vec![Some("4".to_owned()), Some("5".to_owned())]);
        let minus = bars.minus.as_ref().unwrap();
        assert_eq!((minus.formula.as_deref(), minus.cache.clone()), (None, vec![None, Some("1.5".to_owned())]));
        let values = series.values.as_ref().unwrap();
        assert_eq!((values.formula.as_deref(), values.cache.len()), (Some("Sheet1!$B$2:$B$3"), 2));
    }

    /// dc-pun36: a cache keeps a slot for each index up to its last point, taken from one budget
    /// all the workbook's charts share; a chart that would pass it is refused (read unread), and a
    /// chart within it reads as before.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_pun36_chart_point_caches_share_the_workbook_budget() {
        let anchor = || ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 };
        let mut budget = PointBudget::new(1_000);
        let first = read_chart_xml_within(&chart_with_points(2, 299), "chart.xml", "A".into(), anchor(), &mut budget)
            .expect("600 slots of 1,000");
        let caches: Vec<usize> = first.plots[0].series.iter().map(|s| s.values.as_ref().map_or(0, |v| v.cache.len())).collect();
        assert_eq!(caches, [300, 300]);
        assert_eq!(first.plots[0].series[0].values.as_ref().unwrap().cache[299].as_deref(), Some("1"));
        // 400 more fit exactly; one more slot does not.
        read_chart_xml_within(&chart_with_points(1, 399), "chart.xml", "B".into(), anchor(), &mut budget)
            .expect("the last 400 slots");
        let refused = read_chart_xml_within(&chart_with_points(1, 0), "chart.xml", "C".into(), anchor(), &mut budget);
        assert!(
            matches!(refused, Err(LoadError::InvalidPart { ref part, .. }) if part == "chart.xml"),
            "{refused:?}"
        );
        // The default budget holds eight full columns of slots.
        assert_eq!(CHART_POINT_SLOTS, 8 * 1_048_576);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reads_filtered_series_in_plot_order() {
        let text = format!(r#"
            <c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:c15="{FILTER_CHART_NAMESPACE}" xmlns:other="urn:other">
              <c:chart><c:plotArea><c:barChart>
                <c:ser><c:idx val="7"/><c:order val="0"/><c:tx><c:v>First</c:v></c:tx></c:ser>
                <c:ser><c:idx val="12"/><c:order val="3"/><c:tx><c:v>Last</c:v></c:tx></c:ser>
                <c:extLst>
                  <c:ext uri="unrelated">
                    <c15:filteredBarSeries><c15:ser><c:idx val="999"/></c15:ser></c15:filteredBarSeries>
                  </c:ext>
                  <c:ext uri="{FILTER_EXTENSION}">
                    <c15:filteredBarSeries>
                      <c15:ser><c:idx val="1"/><c:order val="2"/><c:tx><c:v>Third</c:v></c:tx></c15:ser>
                    </c15:filteredBarSeries>
                    <other:filteredBarSeries><c15:ser><c:idx val="999"/></c15:ser></other:filteredBarSeries>
                    <c15:filteredBarSeries>
                      <c15:ser><c:idx val="15"/><c:order val="1"/><c:tx><c:v>Second</c:v></c:tx></c15:ser>
                    </c15:filteredBarSeries>
                  </c:ext>
                </c:extLst>
              </c:barChart><c:lineChart>
                <c:ser><c:idx val="25"/><c:order val="0"/><c:tx><c:v>Line</c:v></c:tx></c:ser>
              </c:lineChart></c:plotArea></c:chart>
            </c:chartSpace>
        "#);
        let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), Default::default());
        let anchor = ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 };
        let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), anchor).unwrap();
        let series: Vec<_> = chart.plots.iter().flat_map(|plot| &plot.series).map(|series| {
            (series.index, series.filtered, series.name.as_ref().unwrap().cache[0].as_deref().unwrap())
        }).collect();
        assert_eq!(series, [
            (7, false, "First"),
            (15, true, "Second"),
            (1, true, "Third"),
            (12, false, "Last"),
            (25, false, "Line"),
        ]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn category_and_value_axis_line_colors_require_one_simple_rgb_line() {
        for (shape, expected) in [
            (r#"<c:spPr><a:ln><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr>"#, Some("FF0000")),
            (r#"<c:spPr><a:ln w="3"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr>"#, None),
            (r#"<c:spPr><a:ln><a:solidFill><a:srgbClr val="FF0000"><a:alpha val="50000"/></a:srgbClr></a:solidFill></a:ln></c:spPr>"#, None),
            (r#"<c:spPr><a:ln><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:noFill/></a:ln></c:spPr>"#, None),
            (r#"<u:spPr><a:ln><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></u:spPr>"#, None),
        ] {
            for tag in ["catAx", "valAx"] {
                let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:u="urn:other"><c:chart><c:plotArea><c:{tag}><c:axId val="1"/>{shape}</c:{tag}></c:plotArea></c:chart></c:chartSpace>"#);
                let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
                let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 }).unwrap();
                assert_eq!(chart.axes[0].line_color.as_deref(), expected, "{tag}");
            }
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_oxh8w_3_axis_delete_retains_the_axis_record_and_its_presence_flag() {
        for (marker, deleted) in [
            // An axis that does not say is not there (docs/research/charts-2026-12-23).
            ("", true),
            ("<c:delete/>", true),
            (r#"<c:delete val="1"/>"#, true),
            (r#"<c:delete val="false"/>"#, false),
            (r#"<u:delete val="0"/>"#, true),
        ] {
            let text = format!(
                r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:u="urn:other"><c:chart><c:plotArea><c:catAx><c:axId val="1"/>{marker}</c:catAx></c:plotArea></c:chart></c:chartSpace>"#
            );
            let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
            let chart = read_chart_xml(
                &xml,
                "chart.xml",
                "Chart".into(),
                ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 },
            ).unwrap();
            assert_eq!(chart.axes[0].id, 1);
            assert_eq!(chart.axes[0].deleted, deleted, "{marker}");
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hidden_axis_line_ignores_spoofed_ancestors() {
        for shape in [
            r#"<u:spPr><a:ln><a:noFill/></a:ln></u:spPr>"#,
            r#"<c:spPr><u:ln><a:noFill/></u:ln></c:spPr>"#,
        ] {
            for tag in ["catAx", "valAx"] {
                let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:u="urn:other"><c:chart><c:plotArea><c:{tag}><c:axId val="1"/>{shape}</c:{tag}></c:plotArea></c:chart></c:chartSpace>"#);
                let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
                let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 }).unwrap();
                assert!(!chart.axes[0].line_hidden);
                assert!(chart.axes[0].line_color.is_none());
            }
        }
        let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:u="urn:other"><c:chart><c:plotArea><c:catAx><c:axId val="1"/></c:catAx><u:catAx><c:spPr><a:ln><a:noFill/></a:ln></c:spPr></u:catAx></c:plotArea></c:chart></c:chartSpace>"#);
        let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
        let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 }).unwrap();
        assert!(!chart.axes[0].line_hidden);
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__the_paint_of_a_charts_parts_is_read() {
        let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea>
            <c:lineChart><c:ser><c:idx val="0"/><c:spPr><a:ln w="19050"><a:solidFill><a:schemeClr val="accent2"><a:lumMod val="75000"/></a:schemeClr></a:solidFill><a:prstDash val="dash"/></a:ln></c:spPr>
              <c:marker><c:symbol val="square"/><c:size val="9"/><c:spPr><a:solidFill><a:srgbClr val="FFFF00"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr></c:marker>
              <c:dPt><c:idx val="2"/><c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></c:spPr></c:dPt><c:smooth val="1"/></c:ser>
              <c:marker val="1"/><c:axId val="1"/><c:axId val="2"/></c:lineChart>
            <c:catAx><c:axId val="1"/><c:delete val="1"/></c:catAx>
            <c:valAx><c:axId val="2"/><c:majorGridlines><c:spPr><a:ln w="9525"><a:solidFill><a:schemeClr val="tx1"><a:lumMod val="15000"/><a:lumOff val="85000"/></a:schemeClr></a:solidFill></a:ln></c:spPr></c:majorGridlines><c:minorGridlines/><c:minorUnit val="2"/></c:valAx>
            <c:spPr><a:noFill/></c:spPr></c:plotArea></c:chart>
            <c:spPr><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="112233"/></a:gs><a:gs pos="100000"><a:srgbClr val="445566"/></a:gs></a:gsLst></a:gradFill><a:ln><a:noFill/></a:ln></c:spPr></c:chartSpace>"#);
        let xml = XmlPart::from_bytes("xl/charts/chart1.xml", text.into_bytes());
        let anchor = ChartAnchor::Absolute { x: 0, y: 0, width: 1, height: 1 };
        let chart = read_chart_xml(&xml, "xl/charts/chart1.xml", "Chart 1".into(), anchor).unwrap();
        let plot = &chart.plots[0];
        assert!(plot.markers);
        let series = &plot.series[0];
        assert!(series.smooth);
        assert_eq!(series.paint.line.as_deref(), Some("accent2+lumMod=75000"));
        assert_eq!((series.paint.width, series.paint.dash.as_deref()), (Some(19050), Some("dash")));
        let marker = series.marker.as_ref().unwrap();
        assert_eq!((marker.symbol.as_deref(), marker.size), (Some("square"), Some(9)));
        assert_eq!(marker.paint.fill.as_deref(), Some("FFFF00"));
        assert!(marker.paint.no_line);
        assert_eq!((series.points[0].0, series.points[0].1.fill.as_deref()), (2, Some("FF0000")));
        assert!(chart.axes[0].deleted && chart.axes[0].major_gridlines.is_none());
        let value = &chart.axes[1];
        assert_eq!(value.major_gridlines.as_ref().unwrap().line.as_deref(), Some("tx1+lumMod=15000+lumOff=85000"));
        assert_eq!(value.minor_gridlines, Some(Default::default()));
        assert_eq!(value.minor_unit.as_deref(), Some("2"));
        assert!(chart.plot_paint.no_fill);
        assert_eq!(chart.area_paint.fill.as_deref(), Some("112233"));
        assert!(chart.area_paint.no_line);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn axis_major_gridline_color_requires_one_simple_rgb_line() {
        for (contents, expected) in [
            (r#"<c:spPr><a:ln><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr>"#, Some("FF0000")),
            (r#"<c:spPr><a:ln w="3"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr>"#, None),
            (r#"<c:spPr><a:ln><a:solidFill><a:srgbClr val="FF0000"><a:alpha val="50000"/></a:srgbClr></a:solidFill></a:ln></c:spPr>"#, None),
            (r#"<c:spPr><a:ln><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:prstDash val="dash"/></a:ln></c:spPr>"#, None),
            (r#"<c:spPr><a:ln><a:solidFill><a:srgbClr val="BAD"/></a:solidFill></a:ln></c:spPr>"#, None),
            (r#"<c:spPr><a:ln><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr><c:spPr/>"#, None),
        ] {
            let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea><c:valAx><c:axId val="1"/><c:majorGridlines>{contents}</c:majorGridlines></c:valAx></c:plotArea></c:chart></c:chartSpace>"#);
            let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
            let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 }).unwrap();
            assert_eq!(chart.axes[0].major_gridline_color.as_deref(), expected);
        }
        let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:u="urn:other"><c:chart><c:plotArea><c:valAx><c:axId val="1"/><u:majorGridlines><c:spPr><a:ln><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr></u:majorGridlines></c:valAx></c:plotArea></c:chart></c:chartSpace>"#);
        let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
        let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 }).unwrap();
        assert_eq!(chart.axes[0].major_gridline_color, None);
        let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:u="urn:other"><c:chart><c:plotArea><c:valAx><c:axId val="1"/><c:majorGridlines><c:spPr><a:ln><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></a:ln></c:spPr></c:majorGridlines></c:valAx><u:valAx><c:majorGridlines><c:spPr><a:ln><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr></c:majorGridlines></u:valAx></c:plotArea></c:chart></c:chartSpace>"#);
        let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
        let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 }).unwrap();
        assert_eq!(chart.axes[0].major_gridline_color.as_deref(), Some("00FF00"));
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn explicit_axis_number_format_requires_one_unlinked_code() {
        for (formats, expected) in [
            (r#"<c:numFmt formatCode="0.00%" sourceLinked="0"/>"#, Some("0.00%")),
            (r#"<c:numFmt formatCode="0.00%" sourceLinked="1"/>"#, None),
            (r#"<c:numFmt formatCode="0.00%"/>"#, None),
            (r#"<c:numFmt formatCode="custom" sourceLinked="0"/>"#, Some("custom")),
            (r#"<c:numFmt formatCode="General" sourceLinked="0"/>"#, Some("General")),
            (r#"<c:numFmt formatCode="" sourceLinked="0"/>"#, None),
            (r#"<c:numFmt formatCode="0" sourceLinked="0"/><c:numFmt formatCode="0" sourceLinked="0"/>"#, None),
        ] {
            let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}"><c:chart><c:plotArea><c:valAx><c:axId val="1"/>{formats}</c:valAx></c:plotArea></c:chart></c:chartSpace>"#);
            let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
            let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 }).unwrap();
            assert_eq!(chart.axes[0].number_format.as_deref(), expected);
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hidden_axis_line_requires_one_unambiguous_no_fill() {
        for (shape, expected) in [
            (r#"<c:spPr><a:ln><a:noFill/></a:ln></c:spPr>"#, true),
            (r#"<c:spPr><a:ln><a:solidFill/></a:ln></c:spPr>"#, false),
            (r#"<c:spPr><a:ln><a:noFill/><a:solidFill/></a:ln></c:spPr>"#, false),
            (r#"<c:spPr><a:ln><a:noFill/></a:ln><a:ln><a:noFill/></a:ln></c:spPr>"#, false),
            (r#"<c:spPr><a:ln><a:noFill/></a:ln></c:spPr><c:spPr/>"#, false),
        ] {
            let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea><c:catAx><c:axId val="1"/>{shape}</c:catAx></c:plotArea></c:chart></c:chartSpace>"#);
            let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
            let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute {
                x: 0, y: 0, width: 100, height: 100,
            }).unwrap();
            assert_eq!(chart.axes[0].line_hidden, expected);
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hidden_tick_labels_require_one_position_record() {
        for (positions, expected) in [
            (r#"<c:tickLblPos val="none"/>"#, true),
            (r#"<c:tickLblPos val="low"/>"#, false),
            (r#"<c:tickLblPos val="none"/><c:tickLblPos val="none"/>"#, false),
        ] {
            let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}"><c:chart><c:plotArea><c:catAx><c:axId val="1"/>{positions}</c:catAx></c:plotArea></c:chart></c:chartSpace>"#);
            let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
            let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute {
                x: 0, y: 0, width: 100, height: 100,
            }).unwrap();
            assert_eq!(chart.axes[0].tick_labels_hidden, expected);
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__the_paint_of_the_lines_and_bars_of_a_stock_chart_is_read() {
        let line = |color: &str| format!(r#"<c:spPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:ln w="19050"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></a:ln></c:spPr>"#);
        let text = format!(
            r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea><c:stockChart><c:dropLines>{}</c:dropLines><c:hiLowLines>{}</c:hiLowLines><c:upDownBars><c:upBars>{}</c:upBars><c:downBars>{}</c:downBars></c:upDownBars></c:stockChart></c:plotArea></c:chart></c:chartSpace>"#,
            line("0000A1"), line("0000A2"), line("0000A3"), line("0000A4")
        );
        let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
        let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 }).unwrap();
        let plot = &chart.plots[0];
        for (paint, color) in [(&plot.drop_paint, "0000A1"), (&plot.high_low_paint, "0000A2"), (&plot.up_paint, "0000A3"), (&plot.down_paint, "0000A4")] {
            assert_eq!((paint.fill.as_deref(), paint.line.as_deref(), paint.width), (Some(color), Some(color), Some(19050)));
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn value_labels_accept_only_an_unambiguous_show_value_flag() {
        for (labels, expected, linked) in [
            (r#"<c:showVal val="1"/>"#, Some(true), false),
            (r#"<c:numFmt formatCode="General" sourceLinked="1"/><c:showVal val="1"/>"#, Some(true), true),
            (r#"<c:showVal val="0"/>"#, Some(false), false),
            (r#"<c:showVal val="1">unexpected</c:showVal>"#, Some(false), false),
            (" \n<c:showVal val=\"1\"/> \n", Some(true), false),
            (r#"<c:showVal val="1"/><c:numFmt formatCode="0%" sourceLinked="0"/>"#, Some(false), false),
            (r#"<c:showVal val="1"/><c:dLbl><c:idx val="0"/></c:dLbl>"#, Some(false), false),
            (r#"<c:showVal val="1"/><c:showVal val="1"/>"#, Some(false), false),
        ] {
            let rest = r#"<c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/>"#;
            let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}"><c:chart><c:plotArea><c:barChart><c:ser><c:idx val="0"/><c:dLbls>{labels}{rest}</c:dLbls></c:ser><c:dLbls><c:showVal val="1"/>{rest}</c:dLbls></c:barChart></c:plotArea></c:chart></c:chartSpace>"#);
            let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
            let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute {
                x: 0, y: 0, width: 100, height: 100,
            }).unwrap();
            assert_eq!(chart.plots[0].show_values, Some(true));
            assert_eq!(chart.plots[0].series[0].show_values, expected);
            assert_eq!(chart.plots[0].series[0].value_labels_source_linked, linked);
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dw4_dc_zjsg_6__per_point_dlbl_inherits_series_flags_and_overrides_explicit_fields() {
        let text = format!(
            r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}"><c:chart><c:plotArea><c:barChart><c:ser><c:idx val="0"/><c:dLbls><c:dLbl><c:idx val="0"/><c:dLblPos val="inBase"/></c:dLbl><c:dLbl><c:idx val="1"/><c:showCatName val="1"/><c:showVal val="0"/></c:dLbl><c:dLblPos val="outEnd"/><c:showVal val="1"/><c:showCatName val="0"/><c:showSerName val="1"/><c:showPercent val="0"/><c:separator>; </c:separator></c:dLbls></c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>"#
        );
        let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
        let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute {
            x: 0, y: 0, width: 100, height: 100,
        }).unwrap();
        let labels = chart.plots[0].series[0].labels.as_ref().unwrap();
        assert_eq!((labels.value, labels.series, labels.category, labels.position.as_deref(), labels.separator.as_deref()), (true, true, false, Some("outEnd"), Some("; ")));
        let p0 = &labels.points.iter().find(|(i, _)| *i == 0).unwrap().1;
        assert_eq!((p0.value, p0.series, p0.category, p0.position.as_deref(), p0.separator.as_deref()), (true, true, false, Some("inBase"), Some("; ")));
        let p1 = &labels.points.iter().find(|(i, _)| *i == 1).unwrap().1;
        assert_eq!((p1.value, p1.series, p1.category, p1.position.as_deref(), p1.separator.as_deref()), (false, true, true, Some("outEnd"), Some("; ")));
    }
    /// The labels of a pie as Excel 16.0.20625 writes them (dc-zjsg.6).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__data_labels_keep_the_look_of_their_text() {
        let text = format!(
            r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea><c:pieChart><c:ser><c:idx val="0"/><c:dLbls><c:spPr><a:noFill/></c:spPr><c:txPr><a:bodyPr rot="0"/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="900" b="0"><a:solidFill><a:schemeClr val="tx1"><a:lumMod val="75000"/><a:lumOff val="25000"/></a:schemeClr></a:solidFill></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr><c:showVal val="1"/><c:showLeaderLines val="1"/></c:dLbls></c:ser></c:pieChart></c:plotArea></c:chart></c:chartSpace>"#
        );
        let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
        let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute {
            x: 0, y: 0, width: 100, height: 100,
        }).unwrap();
        let labels = chart.plots[0].series[0].labels.as_ref().unwrap();
        assert!(labels.value);
        assert_eq!((labels.text.size, labels.text.bold), (Some(900), Some(false)));
        assert_eq!(labels.text.color.as_deref(), Some("tx1+lumMod=75000+lumOff=25000"));
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn axis_titles_read_rich_text_and_the_cells_they_show() {
        let text = format!(r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea>
            <c:catAx><c:axId val="1"/><c:title><c:tx><c:rich><a:p><a:r><a:t>East &amp; </a:t></a:r><a:r><a:t>West</a:t></a:r></a:p><a:p><a:r><a:t>regions</a:t></a:r></a:p></c:rich></c:tx></c:title></c:catAx>
            <c:valAx><c:axId val="2"/><c:title><c:tx><c:strRef><c:f>Sheet1!A1</c:f><c:strCache><c:pt idx="0"><c:v>stale</c:v></c:pt></c:strCache></c:strRef></c:tx></c:title></c:valAx>
            <c:valAx><c:axId val="3"/><c:title><c:tx><c:rich><a:p><a:r><a:t>Prefix</a:t></a:r><a:fld id="x" type="date"><a:t>stale field</a:t></a:fld><a:r><a:t>Suffix</a:t></a:r></a:p></c:rich></c:tx></c:title></c:valAx>
            <c:valAx><c:axId val="4"/><c:title><c:overlay val="0"/></c:title></c:valAx>
            </c:plotArea></c:chart></c:chartSpace>"#);
        let xml = XmlPart::new("chart.xml".into(), text.into_bytes(), crate::xml::XmlLimits::default());
        let chart = read_chart_xml(&xml, "chart.xml", "Chart".into(), ChartAnchor::Absolute {
            x: 0, y: 0, width: 100, height: 100,
        }).unwrap();
        assert_eq!(chart.axes[0].title.as_deref(), Some("East & West\nregions"));
        assert_eq!((chart.axes[1].title.as_deref(), chart.axes[1].title_formula.as_deref()), (Some("stale"), Some("Sheet1!A1")));
        assert_eq!(chart.axes[2].title, None);
        assert_eq!(chart.axes[3].title.as_deref(), Some("Axis Title"));
        assert!(chart.kept_formulas.is_empty());
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn outline_colours_do_not_replace_shape_fills() {
        for kind in [
            "barChart",
            "areaChart",
            "pieChart",
            "lineChart",
            "scatterChart",
        ] {
            for shape in [true, false] {
                let fill = if shape {
                    r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#
                } else {
                    ""
                };
                let text = format!(
                    r#"<c:chartSpace xmlns:c="{CHART_NAMESPACE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea><c:{kind}><c:ser><c:idx val="0"/><c:spPr>{fill}<a:ln><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill></a:ln></c:spPr></c:ser></c:{kind}></c:plotArea></c:chart></c:chartSpace>"#
                );
                let xml = XmlPart::new(
                    "chart.xml".into(),
                    text.into_bytes(),
                    crate::xml::XmlLimits::default(),
                );
                let chart = read_chart_xml(
                    &xml,
                    "chart.xml",
                    "Chart".into(),
                    ChartAnchor::Absolute {
                        x: 0,
                        y: 0,
                        width: 100,
                        height: 100,
                    },
                )
                .unwrap();
                assert_eq!(
                    chart.plots[0].series[0].fill.as_deref(),
                    if shape {
                        Some("FF0000")
                    } else if matches!(kind, "lineChart" | "scatterChart") {
                        Some("0000FF")
                    } else {
                        None
                    },
                    "{kind}, shape={shape}"
                );
            }
        }
    }
}

/// One start tag of what a chart's parts are painted with: the chart and plot areas, the axes and their gridlines,
/// and a series with its marker and its points (dc-zjsg.6). `names` is the path to the tag below `chartSpace`.
fn read_paint(
    chart: &mut Chart,
    names: &[&str],
    series_depth: Option<usize>,
    element: &XmlElement,
    local: &str,
    val: Option<&str>,
) {
    let on = !matches!(val, Some("0" | "false"));
    let (paint, rest) = if let Some(depth) = series_depth {
        let Some(series) = chart.plots.last_mut().and_then(|plot| plot.series.last_mut()) else { return };
        match (names.get(depth..).unwrap_or_default(), local) {
            ([], "smooth") => return series.smooth = on,
            ([], "marker") => return series.marker = Some(Default::default()),
            ([], "invertIfNegative") => return series.invert = on,
            (["extLst", "ext", "invertSolidFillFmt", "spPr", "solidFill"], "srgbClr" | "schemeClr") => {
                return series.invert_color = val.map(str::to_owned);
            }
            ([], "dPt") => return series.points.push(Default::default()),
            ([] | ["dPt"], "explosion") => {
                let point = if names.len() > depth { series.points.last().map(|(index, _)| *index) } else { None };
                if let Some(percent) = val.and_then(|v| v.trim().trim_end_matches('%').parse().ok()) {
                    series.exploded.push((point, percent));
                }
                return;
            }
            (["dPt"], "marker") => {
                let point = series.points.last().map(|(index, _)| *index).unwrap_or_default();
                return series.point_markers.push((point, Default::default()));
            }
            (["dPt", "marker"], "symbol" | "size") => {
                if let Some((_, marker)) = series.point_markers.last_mut() {
                    match local {
                        "symbol" => marker.symbol = val.map(str::to_owned),
                        _ => marker.size = val.and_then(|v| v.trim().parse().ok()),
                    }
                }
                return;
            }
            (["marker"], "symbol") => {
                if let Some(marker) = &mut series.marker {
                    marker.symbol = val.map(str::to_owned);
                }
                return;
            }
            (["marker"], "size") => {
                if let Some(marker) = &mut series.marker {
                    marker.size = val.and_then(|v| v.trim().parse().ok());
                }
                return;
            }
            (["dPt"], "idx") => {
                if let (Some((index, _)), Some(value)) = (series.points.last_mut(), val.and_then(|v| v.trim().parse().ok())) {
                    *index = value;
                }
                return;
            }
            (["spPr", rest @ ..], _) => (Some(&mut series.paint), rest),
            (["trendline", "spPr", rest @ ..], _) => (series.trendlines.last_mut().map(|line| &mut line.paint), rest),
            (["errBars", "spPr", rest @ ..], _) => (series.error_bars.last_mut().map(|bars| &mut bars.paint), rest),
            (["marker", "spPr", rest @ ..], _) => (series.marker.as_mut().map(|marker| &mut marker.paint), rest),
            (["dPt", "marker", "spPr", rest @ ..], _) => (series.point_markers.last_mut().map(|(_, marker)| &mut marker.paint), rest),
            (["dPt", "spPr", rest @ ..], _) => (series.points.last_mut().map(|(_, paint)| paint), rest),
            _ => return,
        }
    } else {
        match (names, local) {
            ([], "roundedCorners") => return chart.looks.rounded = on,
            (["chart", "view3D"] | ["protection"], _) => {
                let place = names.last().expect("one of the two");
                chart.settings.insert(format!("{place}/{local}"), val.unwrap_or("1").to_owned());
                return;
            }
            (["chart"], "showDLblsOverMax") => {
                chart.settings.insert(local.to_owned(), val.unwrap_or("1").to_owned());
                return;
            }
            // Excel 2010 and later count from 101 in a choice of their own, beside the number for older readers.
            ([] | ["AlternateContent", "Choice" | "Fallback"], "style") => {
                let number = val.and_then(|value| value.trim().parse::<u16>().ok()).unwrap_or_default();
                let number = if number > 100 { number - 100 } else { number };
                if (1..=48).contains(&number) && chart.looks.style == 0 {
                    chart.looks.style = number;
                }
                return;
            }
            (["chart"], "title") => {
                chart.looks.titled = true;
                return chart.looks.title_over = !chart.looks.older;
            }
            (["chart"], "legend") => return chart.looks.legend_over = !chart.looks.older,
            (["chart", "title"], "overlay") => return chart.looks.title_over = on,
            (["chart", "legend"], "overlay") => return chart.looks.legend_over = on,
            (["chart"], "dispBlanksAs") => {
                return chart.looks.blanks = match val {
                    Some("gap") => calc_doc_model::ChartBlanks::Gap,
                    Some("span") => calc_doc_model::ChartBlanks::Span,
                    _ => calc_doc_model::ChartBlanks::Zero,
                };
            }
            (["chart", "extLst", "ext", "dataDisplayOptions16"], "dispNaAsBlank") => return chart.looks.na_as_blank = on,
            (["chart", "plotArea", axis], "majorGridlines" | "minorGridlines" | "minorUnit" | "baseTimeUnit" | "auto" | "majorTickMark" | "minorTickMark") if axis.ends_with("Ax") => {
                if let Some(axis) = chart.axes.last_mut() {
                    match local {
                        "majorGridlines" => axis.major_gridlines = Some(Default::default()),
                        "minorGridlines" => axis.minor_gridlines = Some(Default::default()),
                        "majorTickMark" => axis.major_tick = Some(val.unwrap_or("cross").to_owned()),
                        "minorTickMark" => axis.minor_tick = Some(val.unwrap_or("cross").to_owned()),
                        "auto" => axis.auto = on,
                        "baseTimeUnit" => axis.base_unit = val.map(str::to_owned),
                        _ => axis.minor_unit = val.map(str::to_owned),
                    }
                }
                return;
            }
            (["chart", "plotArea", axis], "crosses" | "crossesAt" | "tickLblSkip" | "tickMarkSkip" | "majorTimeUnit" | "minorTimeUnit") if axis.ends_with("Ax") => {
                if let Some(axis) = chart.axes.last_mut() {
                    let text = val.map(str::to_owned);
                    let number = || val.and_then(|val| val.trim().parse().ok());
                    match local {
                        "crosses" => axis.crosses = text.filter(|place| place != "autoZero"),
                        "crossesAt" => axis.crosses_at = text,
                        "tickLblSkip" => axis.label_skip = number(),
                        "tickMarkSkip" => axis.mark_skip = number(),
                        "majorTimeUnit" => axis.major_time_unit = text,
                        _ => axis.minor_time_unit = text,
                    }
                }
                return;
            }
            (["chart", "plotArea", axis], "lblAlgn" | "lblOffset" | "noMultiLvlLbl") if axis.ends_with("Ax") => {
                // What it is without a word on it is not held.
                let plain = matches!((local, val), ("lblAlgn", Some("ctr")) | ("lblOffset", Some("100" | "100%")) | ("noMultiLvlLbl", Some("0" | "false")));
                if let (Some(axis), Some(val), false) = (chart.axes.last_mut(), val, plain) {
                    axis.settings.insert(local.to_owned(), val.to_owned());
                }
                return;
            }
            (["chart", "plotArea", axis, "dispUnits"], "builtInUnit" | "custUnit" | "dispUnitsLbl") if axis.ends_with("Ax") => {
                if let Some(axis) = chart.axes.last_mut() {
                    match local {
                        "dispUnitsLbl" => axis.display_unit_label = true,
                        _ => axis.display_unit = val.map(str::to_owned),
                    }
                }
                return;
            }
            (["chart", wall @ ("floor" | "sideWall" | "backWall")], "thickness") => {
                chart.settings.insert(format!("{wall}/{local}"), val.unwrap_or("0").to_owned());
                return;
            }
            (["chart", target @ ("title" | "legend" | "floor" | "sideWall" | "backWall"), "spPr", rest @ ..], _) => {
                (Some(chart.element_paint.entry((*target).to_owned()).or_default()), rest)
            }
            (["chart", "plotArea", axis, "title", "spPr", rest @ ..], _) if axis.ends_with("Ax") => {
                let target = chart.axes.last().map(|axis| format!("axis-title:{}", axis.id));
                (target.map(|target| chart.element_paint.entry(target).or_default()), rest)
            }
            (["chart", "plotArea"], "dTable") => return chart.data_table = Some(Default::default()),
            (["chart", "plotArea", "dTable"], "showHorzBorder" | "showVertBorder" | "showOutline" | "showKeys") => {
                if let Some(table) = &mut chart.data_table {
                    match local {
                        "showHorzBorder" => table.horizontal = on,
                        "showVertBorder" => table.vertical = on,
                        "showOutline" => table.outline = on,
                        _ => table.keys = on,
                    }
                }
                return;
            }
            (["chart", "plotArea", "dTable", "spPr", rest @ ..], _) => (chart.data_table.as_mut().map(|table| &mut table.paint), rest),
            (["spPr", rest @ ..], _) => (Some(&mut chart.area_paint), rest),
            (["chart", "plotArea", "spPr", rest @ ..], _) => (Some(&mut chart.plot_paint), rest),
            (["chart", "plotArea", plot, "hiLowLines", "spPr", rest @ ..], _) if plot.ends_with("Chart") => {
                (chart.plots.last_mut().map(|plot| &mut plot.high_low_paint), rest)
            }
            (["chart", "plotArea", plot, "dropLines", "spPr", rest @ ..], _) if plot.ends_with("Chart") => {
                (chart.plots.last_mut().map(|plot| &mut plot.drop_paint), rest)
            }
            (["chart", "plotArea", plot, "serLines", "spPr", rest @ ..], _) if plot.ends_with("Chart") => {
                (chart.plots.last_mut().map(|plot| &mut plot.series_lines_paint), rest)
            }
            (["chart", "plotArea", plot, "upDownBars", bars @ ("upBars" | "downBars"), "spPr", rest @ ..], _) if plot.ends_with("Chart") => {
                (chart.plots.last_mut().map(|plot| if *bars == "upBars" { &mut plot.up_paint } else { &mut plot.down_paint }), rest)
            }
            (["chart", "plotArea", axis, "spPr", rest @ ..], _) if axis.ends_with("Ax") => {
                (chart.axes.last_mut().map(|axis| &mut axis.paint), rest)
            }
            (["chart", "plotArea", axis, lines @ ("majorGridlines" | "minorGridlines"), "spPr", rest @ ..], _)
                if axis.ends_with("Ax") =>
            {
                let axis = chart.axes.last_mut();
                (axis.and_then(|axis| if *lines == "majorGridlines" { axis.major_gridlines.as_mut() } else { axis.minor_gridlines.as_mut() }), rest)
            }
            _ => return,
        }
    };
    if let Some(paint) = paint {
        paint_part(paint, rest, element, local, val);
    }
}

/// The `c:spPr` of data labels, whose start tag was read. No fill and no line is what labels have anyway.
fn read_label_paint(events: &mut Events<'_>) -> Result<calc_doc_model::ChartPaint, LoadError> {
    let mut paint = calc_doc_model::ChartPaint::default();
    let mut names: Vec<String> = Vec::new();
    loop {
        match events.next()? {
            Some(XmlEvent::Start(element)) => {
                let local = element.name.local.as_str().to_owned();
                let path: Vec<&str> = names.iter().map(String::as_str).collect();
                if local == "schemeClr" {
                    let (color, _) = scheme_colour(events, &element)?;
                    paint_part(&mut paint, &path, &element, &local, color.as_deref());
                } else {
                    paint_part(&mut paint, &path, &element, &local, element.attribute("val"));
                    names.push(local);
                }
            }
            Some(XmlEvent::End(_)) => {
                if names.pop().is_none() {
                    let nothing = paint.no_fill && paint.no_line && paint.fill.is_none() && paint.line.is_none() && paint.shadow.is_none();
                    return Ok(if nothing { calc_doc_model::ChartPaint::default() } else { paint });
                }
            }
            Some(XmlEvent::Text(_)) => {}
            None => return Err(events.invalid("the part ends inside the look of labels")),
        }
    }
}

/// One start tag of a `c:spPr`, `rest` the path to it from there.
fn paint_part(paint: &mut calc_doc_model::ChartPaint, rest: &[&str], element: &XmlElement, local: &str, val: Option<&str>) {
    if element.name.namespace.as_deref() != Some("http://schemas.openxmlformats.org/drawingml/2006/main") {
        return;
    }
    let color = || {
        val.filter(|c| local == "schemeClr" || c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_owned)
    };
    match (rest, local) {
        ([], "noFill") => paint.no_fill = true,
        (["solidFill"], "srgbClr" | "schemeClr") => {
            paint.fill = color();
            // A scheme color comes with its modifiers.
            let alpha = paint.fill.as_deref().and_then(|color| color.split('+').find_map(|part| part.strip_prefix("alpha=")));
            paint.alpha = alpha.and_then(|alpha| alpha.parse().ok());
        }
        (["solidFill", "srgbClr"], "alpha") => paint.alpha = val.and_then(|alpha| alpha.parse().ok()),
        ([], "gradFill") => paint.gradient = Some(Default::default()),
        ([], "pattFill") => {
            paint.gradient = Some(calc_doc_model::ChartGradient { pattern: Some(element.attribute("prst").unwrap_or("pct50").to_owned()), ..Default::default() });
        }
        (["pattFill", side @ ("fgClr" | "bgClr")], "srgbClr" | "schemeClr") => {
            let Some(gradient) = &mut paint.gradient else { return };
            if *side == "fgClr" {
                paint.fill = color();
            }
            gradient.stops.push((gradient.stops.len() as u32, color()));
        }
        (["gradFill", ..], _) => {
            let Some(gradient) = &mut paint.gradient else { return };
            let number = |name: &str| element.attribute(name).and_then(|n| n.parse().ok());
            match (&rest[1..], local) {
                (["gsLst"], "gs") => gradient.stops.push((number("pos").map_or(0, i32::unsigned_abs), None)),
                (["gsLst", "gs"], "srgbClr" | "schemeClr") => {
                    paint.fill = paint.fill.take().or_else(color);
                    if let Some((_, stop)) = gradient.stops.last_mut() {
                        *stop = color();
                    }
                }
                ([], "lin") => gradient.angle = Some(number("ang").unwrap_or(0)),
                ([], "path") => gradient.path = true,
                (["path"], "fillToRect") => {
                    let sides = ["l", "t", "r", "b"].map(|side| number(side).map_or(0, i32::unsigned_abs));
                    gradient.focus = Some(sides).filter(|sides| *sides != [50_000; 4]);
                }
                _ => {}
            }
        }
        ([], "ln") => paint.width = element.attribute("w").and_then(|w| w.parse().ok()),
        (["ln"], "noFill") => paint.no_line = true,
        (["ln"], "prstDash") => paint.dash = val.map(str::to_owned),
        (["ln", "solidFill"], "srgbClr" | "schemeClr") => paint.line = color(),
        (["effectLst"], "outerShdw") => {
            let number = |name: &str| element.attribute(name).and_then(|n| n.parse().ok());
            paint.shadow = Some(calc_doc_model::ShapeShadow {
                blur: number("blurRad").unwrap_or(0),
                distance: number("dist").unwrap_or(0),
                direction: number("dir").unwrap_or(0),
                scale: (number("sx").unwrap_or(100_000), number("sy").unwrap_or(100_000)),
                align: element.attribute("algn").map(str::to_owned),
                rotate_with_shape: element.attribute("rotWithShape").is_none_or(|on| matches!(on, "1" | "true")),
                colour: ShapeColour::Rgb(0),
            });
        }
        (["effectLst", "outerShdw"], "srgbClr" | "schemeClr" | "prstClr") => {
            let own = if local == "prstClr" { val.and_then(super::drawing::preset_colour).map(ShapeColour::Rgb) } else { color().as_deref().and_then(shape_colour) };
            match (&mut paint.shadow, own) {
                (Some(shadow), Some(own)) => shadow.colour = own,
                _ => paint.shadow = None,
            }
        }
        // The modifiers of a scheme color came with it.
        (["effectLst", "outerShdw", "srgbClr" | "prstClr"], modifier) => {
            if let (Some(shadow), Some(value)) = (&mut paint.shadow, val.and_then(|value| value.parse().ok())) {
                let (base, mut modifiers) = match std::mem::replace(&mut shadow.colour, ShapeColour::Rgb(0)) {
                    ShapeColour::Modified(base, modifiers) => (base, modifiers),
                    plain => (Box::new(plain), Vec::new()),
                };
                modifiers.push((modifier.to_owned(), value));
                shadow.colour = ShapeColour::Modified(base, modifiers);
            }
        }
        _ => {}
    }
}

/// A color as this module reads it for charts, as shapes hold it.
fn shape_colour(text: &str) -> Option<ShapeColour> {
    let mut parts = text.split('+');
    let name = parts.next()?;
    let rgb = name.len() == 6 && name.bytes().all(|b| b.is_ascii_hexdigit());
    let base = if rgb { ShapeColour::Rgb(u32::from_str_radix(name, 16).ok()?) } else { ShapeColour::Scheme(name.to_owned()) };
    let modifiers: Vec<_> = parts.filter_map(|part| part.split_once('=')).filter_map(|(name, value)| Some((name.to_owned(), value.parse().ok()?))).collect();
    Some(if modifiers.is_empty() { base } else { ShapeColour::Modified(Box::new(base), modifiers) })
}

/// An open `a:schemeClr` read to its end: its name with the modifiers it holds, in order, as in
/// `tx1+lumMod=65000+lumOff=35000`, and the name of its end tag.
fn scheme_colour(events: &mut Events<'_>, element: &XmlElement) -> Result<(Option<String>, crate::xml::XmlName), LoadError> {
    let mut colour = element.attribute("val").map(str::to_owned);
    loop {
        match events.next()? {
            Some(XmlEvent::Start(modifier)) => {
                if let Some(colour) = &mut colour {
                    colour.push('+');
                    colour.push_str(&modifier.name.local);
                    if let Some(value) = modifier.attribute("val") {
                        colour.push('=');
                        colour.push_str(value);
                    }
                }
                events.skip()?;
            }
            Some(XmlEvent::End(name)) => return Ok((colour, name)),
            Some(XmlEvent::Text(_)) => {}
            None => return Err(events.invalid("the part ends inside a colour")),
        }
    }
}
fn read_text_style(events: &mut Events<'_>) -> Result<calc_doc_model::ChartTextStyle, LoadError> {
    read_text_style_shape(events, &mut None, &mut None, &mut (None, None)).map(|(_, _, legacy)| legacy)
}
/// One start tag of the text of an axis title, `names` the path to it below `c:rich`: what a run says of its font counts
/// over the paragraph.
fn axis_title_font(chart: &mut Chart, names: &[&str], element: &XmlElement, local: &str, val: Option<&str>) {
    let mut stated = calc_doc_model::ChartTextStyle::default();
    match (names, local) {
        (["p", "pPr"], "defRPr") | (["p", "r"], "rPr") => font_attributes(&mut stated, element),
        (["p", "pPr", "defRPr"] | ["p", "r", "rPr"], "latin") => stated.family = element.attribute("typeface").map(str::to_owned),
        (["p", "pPr", "defRPr", "solidFill"] | ["p", "r", "rPr", "solidFill"], "srgbClr" | "schemeClr") => {
            stated.color = val.map(str::to_owned);
        }
        _ => return,
    }
    if stated != Default::default()
        && let Some(target) = chart.axes.last().map(|axis| format!("axis-title:{}", axis.id))
    {
        merge_font(chart.element_text.entry(target).or_default(), stated);
    }
}

/// One start tag of `c:manualLayout`, `names` the path to it.
fn read_place(chart: &mut Chart, names: &[&str], local: &str, val: Option<&str>) {
    let [owner @ .., "layout", "manualLayout"] = names else { return };
    let target = match owner {
        ["chart", "title"] => "title".to_owned(),
        ["chart", "legend"] => "legend".to_owned(),
        ["chart", "plotArea"] => "plot".to_owned(),
        ["chart", "plotArea", axis, "title"] if axis.ends_with("Ax") => {
            let Some(axis) = chart.axes.last() else { return };
            format!("axis-title:{}", axis.id)
        }
        _ => return,
    };
    let place = chart.element_place.entry(target).or_default();
    let edge = |held: &mut Option<calc_doc_model::ChartEdge>| {
        // The mode comes first, and a missing one counts from the automatic place.
        let edge = held.get_or_insert_with(|| calc_doc_model::ChartEdge { at: "0".into(), shifted: true });
        match val {
            Some("edge") => edge.shifted = false,
            Some("factor") => {}
            Some(at) if at.trim().parse::<f64>().is_ok_and(f64::is_finite) => edge.at = at.trim().to_owned(),
            _ => {}
        }
    };
    let size = |held: &mut Option<String>, from: &Option<calc_doc_model::ChartEdge>| match val {
        // The number that follows is that of the far edge.
        Some("edge") => *held = Some("edge".into()),
        Some(at) if at.trim().parse::<f64>().is_ok_and(f64::is_finite) => {
            *held = Some(match (held.as_deref(), from.as_ref().and_then(|from| from.at.parse::<f64>().ok())) {
                (Some("edge"), Some(from)) => (at.trim().parse::<f64>().unwrap_or(from) - from).to_string(),
                _ => at.trim().to_owned(),
            });
        }
        _ => {}
    };
    match local {
        "layoutTarget" => place.inner = val == Some("inner"),
        "xMode" | "x" => edge(&mut place.x),
        "yMode" | "y" => edge(&mut place.y),
        "wMode" | "w" => size(&mut place.width, &place.x),
        "hMode" | "h" => size(&mut place.height, &place.y),
        _ => {}
    }
}

/// The number of an axis. The schema has only positive ones, but Excel writes the upper half of them as negative.
pub(crate) fn axis_number(text: &str) -> Option<u32> {
    let text = text.trim();
    text.parse().ok().or_else(|| text.parse::<i32>().ok().map(i32::cast_unsigned))
}

/// Keeps how far a text is turned. A chart's title stands level by itself, and -60000000 leaves it to Excel how the
/// labels of an axis turn.
fn put_turn(chart: &mut Chart, target: &str, turn: Option<i32>) {
    if let Some(turn) = turn.filter(|turn| *turn != -60_000_000 && !(target == "title" && *turn == 0)) {
        chart.element_turn.insert(target.to_owned(), turn);
    }
}

/// `turn` receives `a:bodyPr rot`.
/// `words`, where they are asked for, get the text itself, unless a part of it is a field.
fn read_text_style_shape(
    events: &mut Events<'_>,
    turn: &mut Option<i32>,
    words: &mut Option<String>,
    align: &mut (Option<String>, Option<bool>),
) -> Result<
    (
        calc_doc_model::ChartTextStyle,
        bool,
        calc_doc_model::ChartTextStyle,
    ),
    LoadError,
> {
    let (mut default_font, mut run_font, mut end_font) = (
        calc_doc_model::ChartTextStyle::default(),
        calc_doc_model::ChartTextStyle::default(),
        calc_doc_model::ChartTextStyle::default(),
    );
    let mut paragraphs = 0;
    let mut runs = 0;
    let mut complex = false;
    let mut style = calc_doc_model::ChartTextStyle::default();
    let mut path = Vec::<String>::new();
    let run = |p: &[String]| {
        matches!(
            p.iter().map(String::as_str).collect::<Vec<_>>().as_slice(),
            ["p", "pPr", "defRPr"] | ["p", "r", "rPr"] | ["p", "endParaRPr"]
        )
    };
    loop {
        match events.next()? {
            Some(XmlEvent::Start(e)) => {
                if e.name.namespace.as_deref()
                    != Some("http://schemas.openxmlformats.org/drawingml/2006/main")
                {
                    events.skip()?;
                    continue;
                }
                let local = e.name.local.as_str();
                let names = path.iter().map(String::as_str).collect::<Vec<_>>();
                if names.is_empty() && local == "p" {
                    paragraphs += 1;
                    if paragraphs > 1 && let Some(words) = words {
                        words.push('\n');
                    }
                }
                match (names.as_slice(), local) {
                    (["p", "r"], "t") if words.is_some() => {
                        let text = events.text()?;
                        words.get_or_insert_default().push_str(&text);
                        continue;
                    }
                    (["p"], "br") => {
                        if let Some(words) = words { words.push('\n') }
                    }
                    // A field of a label shows what its kind says; one that shows a cell of its own is not read.
                    (["p"], "fld") => match e.attribute("type").filter(|kind| calc_doc_model::LABEL_FIELDS.contains(kind)) {
                        Some(kind) if words.is_some() => {
                            let _ = write!(words.get_or_insert_default(), "{FIELD}[{kind}]");
                        }
                        _ => *words = None,
                    },
                    (["p"], "pPr") => {
                        align.0 = e.attribute("algn").map(str::to_owned);
                        align.1 = e.attribute("rtl").map(|on| matches!(on, "1" | "true"));
                    }
                    _ => {}
                }
                if names.is_empty() && local == "bodyPr" {
                    *turn = e.attribute("rot").and_then(|rot| rot.parse().ok());
                }
                if names == ["p"] && local == "r" {
                    runs += 1;
                }
                complex |=
                    paragraphs > 1 || runs > 1 || (names == ["p"] && matches!(local, "fld" | "br"));
                let properties = matches!(
                    (names.as_slice(), local),
                    (["p", "pPr"], "defRPr") | (["p", "r"], "rPr") | (["p"], "endParaRPr")
                );
                let layer = if path.iter().any(|p| p == "r") {
                    &mut run_font
                } else if path.last().is_some_and(|p| p == "endParaRPr") || local == "endParaRPr" {
                    &mut end_font
                } else {
                    &mut default_font
                };
                if properties {
                    font_attributes(layer, &e);
                    if let Some(size) = e.attribute("sz").and_then(|s| s.parse().ok()) {
                        style.size = Some(size);
                    }
                    for (key, target) in [("b", &mut style.bold), ("i", &mut style.italic)] {
                        if let Some(v) = e.attribute(key) {
                            *target = match v {
                                "1" | "true" => Some(true),
                                "0" | "false" => Some(false),
                                _ => None,
                            };
                        }
                    }
                }
                if local == "latin" && run(&path) {
                    style.family = e.attribute("typeface").map(str::to_owned);
                    layer.family = style.family.clone();
                    events.skip()?;
                    continue;
                }
                if matches!(local, "srgbClr" | "schemeClr")
                    && path.last().is_some_and(|p| p == "solidFill")
                    && run(&path[..path.len() - 1])
                {
                    style.color = if local == "schemeClr" {
                        scheme_colour(events, &e)?.0
                    } else {
                        let val = e.attribute("val").map(str::to_owned);
                        events.skip()?;
                        val
                    };
                    layer.color = style.color.clone();
                    continue;
                }
                if properties
                    || matches!((names.as_slice(), local), ([], "p") | (["p"], "pPr" | "r"))
                    || (local == "solidFill" && run(&path))
                {
                    path.push(local.into());
                } else {
                    events.skip()?;
                }
            }
            Some(XmlEvent::End(_)) => {
                if path.pop().is_none() {
                    let mut layered = if runs == 0 {
                        end_font
                    } else {
                        Default::default()
                    };
                    merge_font(&mut layered, default_font);
                    merge_font(&mut layered, run_font);
                    return Ok((layered, complex, style));
                }
            }
            Some(XmlEvent::Text(_)) => {}
            None => return Err(events.invalid("The chart text defaults end before their close")),
        }
    }
}

fn font_attributes(style: &mut calc_doc_model::ChartTextStyle, element: &XmlElement) {
    if let Some(size) = element.attribute("sz").and_then(|s| s.parse().ok()) {
        style.size = Some(size);
    }
    for (key, target) in [("b", &mut style.bold), ("i", &mut style.italic)] {
        if let Some(v) = element.attribute(key) {
            *target = match v {
                "1" | "true" => Some(true),
                "0" | "false" => Some(false),
                _ => None,
            };
        }
    }
}
fn merge_font(base: &mut calc_doc_model::ChartTextStyle, style: calc_doc_model::ChartTextStyle) {
    if style.family.is_some() {
        base.family = style.family;
    }
    if style.size.is_some() {
        base.size = style.size;
    }
    if style.bold.is_some() {
        base.bold = style.bold;
    }
    if style.italic.is_some() {
        base.italic = style.italic;
    }
    if style.color.is_some() {
        base.color = style.color;
    }
}
