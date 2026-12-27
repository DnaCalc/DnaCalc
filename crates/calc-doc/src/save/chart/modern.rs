//! New Excel 2016 charts (dc-zjsg.6): the `cx:chartSpace` part of a chart whose one plot is of kind `cx:<layoutId>`,
//! read back by `load/chartex.rs`, and the frame that names it, a block of alternatives with a text box for readers
//! that do not know the chart. The structure follows [MS-ODRAWXML] 2.24.3. Excel's own files name the cells through
//! hidden names (`_xlchart.v1.0`); the references themselves are written here.
use super::*;
use super::super::parts;
use calc_doc_model::{ChartAxis, ChartPaint};

pub(super) const CX: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(super) const CONTENT_TYPE: &str = "application/vnd.ms-office.chartex+xml";

/// Whether the chart is one of Excel 2016's, which has a part and a frame of its own form.
pub(super) fn is_modern(chart: &Chart) -> bool {
    chart.plots.iter().any(|plot| plot.kind.starts_with("cx:"))
}

fn plain(text: &str) -> String {
    let mut out = Vec::new();
    super::super::text::xstring(&text.encode_utf16().collect::<Vec<_>>(), &mut out);
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether a reference is one row of several cells, whose points run along the row.
fn along_row(formula: &str) -> bool {
    let cells = formula.rsplit_once('!').map_or(formula, |(_, cells)| cells).replace('$', "");
    crate::load::address::area(&cells).is_some_and(|(top, left, bottom, right)| top == bottom && right > left)
}

fn reference(data: &ChartData, row: bool) -> String {
    let direction = if row { " dir=\"row\"" } else { "" };
    data.formula.as_deref().map_or_else(String::new, |f| format!("<cx:f{direction}>{}</cx:f>", plain(f)))
}

fn level(points: &[Option<String>], numeric: bool) -> String {
    if points.is_empty() {
        return String::new();
    }
    let format = if numeric { " formatCode=\"General\"" } else { "" };
    let body: String = points
        .iter()
        .enumerate()
        .filter_map(|(at, point)| point.as_ref().map(|point| format!("<cx:pt idx=\"{at}\">{}</cx:pt>", plain(point))))
        .collect();
    format!("<cx:lvl ptCount=\"{}\"{format}>{body}</cx:lvl>", points.len())
}

fn labels(labels: &ChartLabels) -> String {
    let flag = |on: bool| u8::from(on);
    let position = labels.position.as_deref().map_or_else(String::new, |at| format!(" pos=\"{at}\""));
    format!(
        "<cx:dataLabels{position}><cx:visibility seriesName=\"{}\" categoryName=\"{}\" value=\"{}\"/></cx:dataLabels>",
        flag(labels.series),
        flag(labels.category),
        flag(labels.value)
    )
}

/// A `cx:title` that says `title` in the look the chart gives it.
fn title_xml(chart: &Chart, title: &str) -> String {
    format!(
        "<cx:title pos=\"t\" align=\"ctr\" overlay=\"0\"><cx:tx><cx:txData><cx:v>{}</cx:v></cx:txData></cx:tx>{}</cx:title>",
        plain(title),
        title_text(chart, title)
    )
}

fn legend_xml(at: &str) -> String {
    format!("<cx:legend pos=\"{at}\" align=\"ctr\" overlay=\"0\"/>")
}

/// A series' name.
fn name_xml(name: &ChartData) -> String {
    let text = name.cache.first().cloned().flatten().unwrap_or_default();
    format!("<cx:tx><cx:txData>{}<cx:v>{}</cx:v></cx:txData></cx:tx>", reference(name, false), plain(&text))
}

/// The gridlines of an axis, if it has any.
fn gridlines_xml(name: &str, lines: Option<&ChartPaint>) -> String {
    let Some(lines) = lines else { return String::new() };
    let mut line = String::new();
    if lines.no_line {
        line += "<a:noFill/>";
    } else if let Some(color) = &lines.line {
        line += &format!("<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>", plain(color));
    }
    if let Some(dash) = &lines.dash {
        line += &format!("<a:prstDash val=\"{}\"/>", plain(dash));
    }
    let width = lines.width.map_or_else(String::new, |width| format!(" w=\"{width}\""));
    if line.is_empty() && width.is_empty() {
        return format!("<cx:{name}/>");
    }
    format!("<cx:{name}><cx:spPr><a:ln{width}>{line}</a:ln></cx:spPr></cx:{name}>")
}

fn axis_title_xml(title: Option<&str>) -> String {
    title.map_or_else(String::new, |title| format!("<cx:title><cx:tx><cx:txData><cx:v>{}</cx:v></cx:txData></cx:tx></cx:title>", plain(title)))
}

/// A new chart's axis.
fn axis_xml(axis: &ChartAxis, plot: &ChartPlot) -> String {
    let hidden = if axis.deleted { " hidden=\"1\"" } else { "" };
    let mut out = format!("<cx:axis id=\"{}\"{hidden}>", axis.id);
    if axis.kind == "catAx" {
        let gap = plot.gap_width.as_deref().map_or_else(String::new, |gap| format!(" gapWidth=\"{}\"", plain(gap)));
        out += &format!("<cx:catScaling{gap}/>");
    } else {
        let one = |name: &str, value: &Option<String>| value.as_deref().map_or_else(String::new, |value| format!(" {name}=\"{}\"", plain(value)));
        out += &format!("<cx:valScaling{}{}/>", one("max", &axis.maximum), one("min", &axis.minimum));
    }
    out += &axis_title_xml(axis.title.as_deref());
    if axis.position.as_deref() == Some("r") {
        out += "<cx:units unit=\"percentage\"/>";
    }
    out += &gridlines_xml("majorGridlines", axis.major_gridlines.as_ref());
    out += &gridlines_xml("minorGridlines", axis.minor_gridlines.as_ref());
    out + "<cx:tickLabels/></cx:axis>"
}

/// `axis` with what [`edit`] and [`axis_xml`] can say of `after`.
fn axis_changed(axis: &ChartAxis, after: &ChartAxis) -> ChartAxis {
    ChartAxis {
        title: after.title.clone(),
        deleted: after.deleted,
        major_gridlines: after.major_gridlines.clone(),
        minor_gridlines: after.minor_gridlines.clone(),
        ..axis.clone()
    }
}

/// The parts of an axis in the order of the schema.
const AXIS_PARTS: [&str; 12] = [
    "catScaling", "valScaling", "title", "units", "majorGridlines", "minorGridlines", "majorTickMarks", "minorTickMarks",
    "tickLabels", "numFmt", "spPr", "txPr",
];

/// What an edit writes of an axis: for each changed part its place in [`AXIS_PARTS`] and its new text.
fn axis_parts(before: &ChartAxis, after: &ChartAxis) -> Vec<(usize, String)> {
    let mut parts = Vec::new();
    if before.title != after.title {
        parts.push((2, axis_title_xml(after.title.as_deref())));
    }
    for (at, name, old, new) in [
        (4, "majorGridlines", &before.major_gridlines, &after.major_gridlines),
        (5, "minorGridlines", &before.minor_gridlines, &after.minor_gridlines),
    ] {
        if old != new {
            parts.push((at, gridlines_xml(name, new.as_ref())));
        }
    }
    parts
}

/// The start tag of an axis, shown or hidden.
fn axis_tag(tag: &str, hidden: bool) -> String {
    let mut tag = tag.to_owned();
    if let Some(at) = tag.find("hidden=") {
        let quote = tag[at + 7..].chars().next().unwrap_or('"');
        let end = tag[at + 8..].find(quote).map_or(tag.len(), |end| at + 8 + end + 1);
        tag.replace_range(at..end, "");
    }
    if hidden && let Some(end) = tag.rfind('>') {
        let space = if tag[..end].ends_with(' ') { "" } else { " " };
        tag.insert_str(end, &format!("{space}hidden=\"1\""));
    }
    tag
}

/// The cells of every series, numbered in their order.
fn data_xml(plot: &ChartPlot) -> String {
    let size = if matches!(plot.kind.as_str(), "cx:treemap" | "cx:sunburst") { "size" } else { "val" };
    let first = plot.series.first().and_then(|series| series.values.as_ref()?.formula.as_deref());
    let row = first.is_some_and(along_row);
    let mut out = String::from("<cx:chartData>");
    for (id, series) in plot.series.iter().enumerate() {
        out += &format!("<cx:data id=\"{id}\">");
        if let Some(data) = &series.categories {
            out += &format!("<cx:strDim type=\"cat\">{}{}", reference(data, row), level(&data.cache, false));
            for outer in &series.outer_levels {
                out += &level(outer, false);
            }
            out += "</cx:strDim>";
        }
        if let Some(data) = &series.values {
            out += &format!("<cx:numDim type=\"{size}\">{}{}</cx:numDim>", reference(data, row), level(&data.cache, true));
        }
        out += "</cx:data>";
    }
    out + "</cx:chartData>"
}

/// Series `id` of the plot, and the line of a Pareto that goes with it.
fn series_xml(chart: &Chart, plot: &ChartPlot, id: usize) -> String {
    let series = &plot.series[id];
    let layout_id = plot.kind.trim_start_matches("cx:");
    let mut out = format!("<cx:series layoutId=\"{layout_id}\" uniqueId=\"{}\">", create::guid(chart, series.unique_id.unwrap_or(series.index)));
    if let Some(name) = &series.name {
        out += &name_xml(name);
    }
    if let Some(own) = &series.labels {
        out += &labels(own);
    }
    out += &format!("<cx:dataId val=\"{id}\"/>{}", layout(plot, series));
    if plot.pareto {
        out += "<cx:axisId val=\"1\"/>";
    }
    out += "</cx:series>";
    if plot.pareto {
        // The line's identity is past those the series can take.
        out += &format!(
            "<cx:series layoutId=\"paretoLine\" ownerIdx=\"{id}\" uniqueId=\"{}\"><cx:axisId val=\"2\"/></cx:series>",
            create::guid(chart, 0x1000_0000 + series.index)
        );
    }
    out
}

/// Whether an edit gives a chart of 2016 other cells.
pub(super) fn new_data(before: &Chart, after: &Chart) -> bool {
    let cells = |chart: &Chart| -> Vec<_> {
        chart.plots.iter().flat_map(|plot| &plot.series)
            .map(|series| (series.categories.clone(), series.values.clone(), series.outer_levels.clone())).collect()
    };
    is_modern(before) && cells(before) != cells(after)
}

/// Refuses what [`edit`] cannot change in a part the file holds.
pub(super) fn check_edit(before: &Chart, after: &Chart) -> Result<(), SaveRefusal> {
    let fail = |s: &str| SaveRefusal::ChartNotModelled { part: before.part.clone(), detail: s.into(), owner: "dc-zjsg" };
    let ([old], [new]) = (before.plots.as_slice(), after.plots.as_slice()) else {
        return Err(fail("A chart of this kind has one plot"));
    };
    let mut same = after.clone();
    (same.anchor, same.hidden) = (before.anchor, before.hidden);
    (same.edit_as, same.prints, same.locked) = (before.edit_as.clone(), before.prints, before.locked);
    same.name.clone_from(&before.name);
    same.description.clone_from(&before.description);
    same.title.clone_from(&before.title);
    if after.title_formula.is_none() {
        same.title_formula.clone_from(&before.title_formula);
    }
    same.auto_title_deleted = before.auto_title_deleted;
    same.legend.clone_from(&before.legend);
    if after.title.is_none() {
        same.element_text.clone_from(&before.element_text);
    }
    same.plots[0].series.clone_from(&old.series);
    if same.axes.len() == before.axes.len() {
        for (axis, held) in same.axes.iter_mut().zip(&before.axes) {
            *axis = axis_changed(axis, held);
        }
    }
    if same != *before {
        return Err(fail("Of a chart of this kind in a file only the titles, the axes, the gridlines, the legend, the labels and the data can be changed"));
    }
    if after.legend.as_deref().is_some_and(|at| !matches!(at, "r" | "l" | "t" | "b")) {
        return Err(fail("Choose a supported legend position"));
    }
    if new.series.is_empty() || new.series.len() > 255 || new.series.iter().any(|series| series.values.is_none()) {
        return Err(fail("Each series needs a values range"));
    }
    for (at, series) in new.series.iter().enumerate() {
        let mut same = series.clone();
        let fresh = ChartSeries { index: series.index, unique_id: series.unique_id, ..Default::default() };
        let held = old.series.get(at).unwrap_or(&fresh);
        same.name.clone_from(&held.name);
        same.categories.clone_from(&held.categories);
        same.values.clone_from(&held.values);
        same.outer_levels.clone_from(&held.outer_levels);
        same.labels.clone_from(&held.labels);
        same.show_values = held.show_values;
        same.value_labels_source_linked = held.value_labels_source_linked;
        if same != *held {
            return Err(fail("Series of a chart of this kind can change their data and labels alone"));
        }
    }
    Ok(())
}

/// The part the file holds with the title, the legend, the labels and the data of `after`. All else stays as it is.
pub(super) fn edit(xml: &XmlPart, before: &Chart, after: &Chart) -> Result<Vec<u8>, SaveRefusal> {
    if !same_prefixes(xml) {
        return Err(Reader::new(xml).invalid("The part names its elements in a way that is not modelled (dc-zjsg)"));
    }
    let (old, new) = (&before.plots[0], &after.plots[0]);
    let replaced = new_data(before, after);
    let titled = before.title != after.title || before.title_formula != after.title_formula;
    let mut patches: Vec<Patch> = Vec::new();
    let mut reader = Reader::new(xml);
    let mut path: Vec<String> = Vec::new();
    let (mut title_seen, mut legend_seen, mut data_seen) = (false, false, false);
    // The series that is read, with what it says and the place for labels.
    let mut at = 0;
    let mut inside = false;
    let (mut named, mut labelled) = (false, false);
    let mut last = None;
    // What is still to be written of the axis that is read.
    let mut waiting: Vec<(usize, String)> = Vec::new();
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(e) if e.name.namespace.as_deref() == Some(CX) => {
                let name = e.name.local.as_str();
                let parent = path.last().map_or("", String::as_str);
                match (parent, name) {
                    ("chartSpace", "chartData") if replaced => {
                        data_seen = true;
                        let end = reader.element_end()?;
                        patches.push(((span.0, end), data_xml(new).into_bytes()));
                        continue;
                    }
                    ("chart", "title") => {
                        title_seen = true;
                        let end = reader.element_end()?;
                        if titled {
                            let fresh = after.title.as_deref().map_or_else(String::new, |title| title_xml(after, title));
                            patches.push(((span.0, end), fresh.into_bytes()));
                        }
                        continue;
                    }
                    ("chart", "plotArea") if !title_seen && titled => {
                        if let Some(title) = after.title.as_deref() {
                            patches.push(((span.0, span.0), title_xml(after, title).into_bytes()));
                        }
                    }
                    ("chart", "legend") => {
                        legend_seen = true;
                        let end = reader.element_end()?;
                        if before.legend != after.legend {
                            match after.legend.as_deref() {
                                // Only where it stands changes: its look and what else it says stays.
                                Some(at) => {
                                    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                                    patches.push((span, tag.rebuilt(&[("pos", Some(at))], tag.is_empty())));
                                }
                                None => patches.push(((span.0, end), Vec::new())),
                            }
                        }
                        continue;
                    }
                    ("plotArea", "axis") => {
                        let id = e.attribute("id").and_then(|id| id.trim().parse::<u32>().ok());
                        let of = |chart: &Chart| chart.axes.iter().find(|axis| Some(axis.id) == id).cloned();
                        if let (Some(held), Some(axis)) = (of(before), of(after)) {
                            waiting = axis_parts(&held, &axis);
                            if held.deleted != axis.deleted {
                                let tag = String::from_utf8_lossy(&xml.bytes()[span.0..span.1]);
                                patches.push((span, axis_tag(&tag, axis.deleted).into_bytes()));
                            }
                        }
                    }
                    ("axis", child) => {
                        let place = AXIS_PARTS.iter().position(|part| *part == child).unwrap_or(AXIS_PARTS.len());
                        let end = reader.element_end()?;
                        for (at, fresh) in std::mem::take(&mut waiting) {
                            match at.cmp(&place) {
                                std::cmp::Ordering::Less => patches.push(((span.0, span.0), fresh.into_bytes())),
                                std::cmp::Ordering::Equal => patches.push(((span.0, end), fresh.into_bytes())),
                                std::cmp::Ordering::Greater => waiting.push((at, fresh)),
                            }
                        }
                        continue;
                    }
                    ("plotAreaRegion", "series") if e.attribute("layoutId").as_deref() == Some("paretoLine") => {
                        let end = reader.element_end()?;
                        if at > new.series.len() {
                            patches.push(((span.0, end), Vec::new()));
                        }
                        last = Some(end);
                        continue;
                    }
                    ("plotAreaRegion", "series") => {
                        at += 1;
                        if at > new.series.len() {
                            let end = reader.element_end()?;
                            patches.push(((span.0, end), Vec::new()));
                            continue;
                        }
                        (inside, named, labelled) = (true, false, false);
                    }
                    ("series", child) if inside => {
                        let (held, series) = (&old.series[at - 1], &new.series[at - 1]);
                        let end = reader.element_end()?;
                        if child == "tx" {
                            named = true;
                            if held.name != series.name {
                                let fresh = series.name.as_ref().map_or_else(String::new, name_xml);
                                patches.push(((span.0, end), fresh.into_bytes()));
                            }
                        } else if !named {
                            named = true;
                            if let Some(name) = series.name.as_ref().filter(|_| held.name.is_none()) {
                                patches.push(((span.0, span.0), name_xml(name).into_bytes()));
                            }
                        }
                        let fresh = || series.labels.as_ref().map_or_else(String::new, labels);
                        if child == "dataLabels" {
                            labelled = true;
                            if held.labels != series.labels {
                                patches.push(((span.0, end), fresh().into_bytes()));
                            }
                        } else if !labelled && matches!(child, "dataId" | "layoutPr" | "axisId" | "extLst") {
                            labelled = true;
                            if held.labels != series.labels {
                                patches.push(((span.0, span.0), fresh().into_bytes()));
                            }
                        }
                        if child == "dataId" && replaced {
                            patches.push(((span.0, end), format!("<cx:dataId val=\"{}\"/>", at - 1).into_bytes()));
                        }
                        continue;
                    }
                    _ => {}
                }
                path.push(e.name.local.to_string());
            }
            XmlEvent::Start(_) => {
                reader.element_end()?;
            }
            XmlEvent::End(_) => {
                match path.pop().as_deref() {
                    Some("axis") => {
                        for (_, fresh) in std::mem::take(&mut waiting) {
                            patches.push(((span.0, span.0), fresh.into_bytes()));
                        }
                    }
                    Some("series") => (inside, last) = (false, Some(span.1)),
                    Some("chart") if !legend_seen => {
                        if let Some(at) = after.legend.as_deref() {
                            patches.push(((span.0, span.0), legend_xml(at).into_bytes()));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if at != old.series.len() || replaced && !data_seen {
        return Err(reader.invalid("The chart's series are not where they were read (dc-zjsg)"));
    }
    if new.series.len() > old.series.len() {
        let place = last.ok_or_else(|| reader.invalid("The chart has no series to stand beside (dc-zjsg)"))?;
        let added: String = (old.series.len()..new.series.len()).map(|id| series_xml(after, new, id)).collect();
        patches.push(((place, place), added.into_bytes()));
    }
    patches.sort_by_key(|(span, _)| (span.0, span.1));
    let mut splice = Splice::new(xml.bytes());
    for (span, bytes) in patches {
        splice.replace(span, &bytes);
    }
    Ok(splice.finish())
}

/// Whether the part names the namespaces of `fresh` elements as they do. Excel refuses the workbook when an element
/// inside the part names them again (Excel 16.0.20625, dc-zjsg.6), so a part with other names is not edited.
fn same_prefixes(xml: &XmlPart) -> bool {
    let text = String::from_utf8_lossy(xml.bytes());
    let Some(root) = text.find("chartSpace").and_then(|at| text[at..].split('>').next()) else { return false };
    text.contains("<cx:chartSpace") && root.contains(&format!("xmlns:cx=\"{CX}\"")) && root.contains(&format!("xmlns:a=\"{A}\""))
}

/// What a kind's series says of its layout.
fn layout(plot: &ChartPlot, series: &ChartSeries) -> String {
    let flag = |on: bool| u8::from(on);
    match plot.kind.as_str() {
        "cx:waterfall" => {
            let points: String = plot.subtotals.iter().map(|at| format!("<cx:idx val=\"{at}\"/>")).collect();
            format!("<cx:layoutPr><cx:subtotals>{points}</cx:subtotals></cx:layoutPr>")
        }
        "cx:treemap" => "<cx:layoutPr><cx:parentLabelLayout val=\"overlapping\"/></cx:layoutPr>".into(),
        "cx:boxWhisker" => {
            let [mean, line, outliers, inner] = plot.box_visibility.unwrap_or([true, false, true, false]);
            format!(
                "<cx:layoutPr><cx:visibility meanLine=\"{}\" meanMarker=\"{}\" nonoutliers=\"{}\" outliers=\"{}\"/><cx:statistics quartileMethod=\"{}\"/></cx:layoutPr>",
                flag(line),
                flag(mean),
                flag(inner),
                flag(outliers),
                if plot.box_inclusive { "inclusive" } else { "exclusive" }
            )
        }
        "cx:clusteredColumn" => match &plot.binning {
            // The values summed for each name.
            None if series.categories.is_some() => "<cx:layoutPr><cx:aggregation/></cx:layoutPr>".into(),
            binning => {
                let binning = binning.clone().unwrap_or_default();
                let one = |name: &str, value: &Option<String>| {
                    value.as_deref().map_or_else(String::new, |value| format!("<cx:{name} val=\"{}\"/>", plain(value)))
                };
                let outer = |name: &str, value: &Option<String>| {
                    value.as_deref().map_or_else(String::new, |value| format!(" {name}=\"{}\"", plain(value)))
                };
                format!(
                    "<cx:layoutPr><cx:binning intervalClosed=\"{}\"{}{}>{}{}</cx:binning></cx:layoutPr>",
                    if binning.closed_left { "l" } else { "r" },
                    outer("underflow", &binning.underflow),
                    outer("overflow", &binning.overflow),
                    one("binSize", &binning.size),
                    if binning.size.is_none() { one("binCount", &binning.count) } else { String::new() }
                )
            }
        },
        _ => String::new(),
    }
}

/// The title's size and weight. Excel leaves a title empty whose paragraph states its look and not the text again.
fn title_text(chart: &Chart, title: &str) -> String {
    let Some(style) = chart.element_text.get("title") else { return String::new() };
    let size = style.size.map_or_else(String::new, |size| format!(" sz=\"{size}\""));
    let bold = style.bold.map_or_else(String::new, |bold| format!(" b=\"{}\"", u8::from(bold)));
    let language = chart.lang.as_deref().unwrap_or("en-US");
    format!("<cx:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr{size}{bold}/></a:pPr><a:r><a:rPr lang=\"{language}\"{size}{bold}/><a:t>{}</a:t></a:r></a:p></cx:txPr>", plain(title))
}

/// The `cx:chartSpace` part of `chart`.
pub(super) fn render(chart: &Chart) -> Result<Vec<u8>, SaveRefusal> {
    let fail = |s: &str| SaveRefusal::ChartNotModelled { part: chart.part.clone(), detail: s.into(), owner: "dc-zjsg" };
    let [plot] = chart.plots.as_slice() else {
        return Err(fail("A chart of this kind has one plot"));
    };
    let layout_id = plot.kind.trim_start_matches("cx:");
    if !matches!(layout_id, "waterfall" | "funnel" | "treemap" | "sunburst" | "boxWhisker" | "clusteredColumn") {
        return Err(fail("Choose a supported chart type"));
    }
    if plot.series.is_empty() || plot.series.len() > 255 || plot.series.iter().any(|s| s.values.is_none()) {
        return Err(fail("Each series needs a values range"));
    }
    if chart.title_formula.is_some() || plot.series.iter().any(|s| s.filtered) {
        return Err(fail("This chart type takes no title formula or filtered series"));
    }
    // Its axes are those of its kind, with what an edit can say of them.
    let plain = ChartAxis::of_2016(&plot.kind, plot.pareto);
    if chart.axes.len() != plain.len() || plain.iter().zip(&chart.axes).any(|(plain, axis)| axis_changed(plain, axis) != *axis) {
        return Err(fail("This chart type has its own axes"));
    }
    if chart.legend.as_deref().is_some_and(|p| !matches!(p, "r" | "l" | "t" | "b")) {
        return Err(fail("Choose a supported legend position"));
    }
    let mut out = format!("<cx:chartSpace xmlns:a=\"{A}\" xmlns:r=\"{REL}\" xmlns:cx=\"{CX}\">{}<cx:chart>", data_xml(plot));
    if let Some(title) = &chart.title {
        out += &title_xml(chart, title);
    }
    out += "<cx:plotArea><cx:plotAreaRegion>";
    for id in 0..plot.series.len() {
        out += &series_xml(chart, plot, id);
    }
    out += "</cx:plotAreaRegion>";
    for axis in &chart.axes {
        out += &axis_xml(axis, plot);
    }
    out += "</cx:plotArea>";
    if let Some(at) = &chart.legend {
        out += &legend_xml(at);
    }
    out += "</cx:chart>";
    let looks = colour::fresh_fill(colour::of_area(&chart.area_fill, &chart.area_paint).as_deref(), &chart.area_border);
    if !looks.is_empty() {
        out += &String::from_utf8_lossy(&looks).replace("c:spPr", "cx:spPr").replace(&format!("xmlns:c=\"{C}\""), "");
    }
    out += "</cx:chartSpace>";
    Ok(out.into_bytes())
}

/// A part a chart of 2016 cannot do without: its name, relationship, content type and text.
pub(super) struct Companion {
    pub(super) part: String,
    pub(super) relationship: &'static str,
    pub(super) content_type: &'static str,
    pub(super) bytes: Vec<u8>,
}

/// The style and the colors part of a chart of 2016. Excel refuses the whole workbook without them, and fills nothing
/// that the style leaves out (dc-zjsg.6, Excel 16.0.20625). The style is our own: gray text, pale gridlines, points
/// filled in the colors' order, white lines between tiles.
pub(super) fn companions(chart: &Chart) -> Result<[Companion; 2], SaveRefusal> {
    const NAMESPACES: &str = "xmlns:cs=\"http://schemas.microsoft.com/office/drawing/2012/chartStyle\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"";
    const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    // Every element of the schema, in its order.
    const ELEMENTS: [&str; 31] = [
        "axisTitle", "categoryAxis", "chartArea", "dataLabel", "dataLabelCallout", "dataPoint", "dataPoint3D", "dataPointLine",
        "dataPointMarker", "dataPointMarkerLayout", "dataPointWireframe", "dataTable", "downBar", "dropLine", "errorBar", "floor",
        "gridlineMajor", "gridlineMinor", "hiLoLine", "leaderLine", "legend", "plotArea", "plotArea3D", "seriesAxis", "seriesLine",
        "title", "trendline", "trendlineLabel", "upBar", "valueAxis", "wall",
    ];
    const POINT: &str = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    const PALE: &str = "<a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"tx1\"><a:lumMod val=\"15000\"/><a:lumOff val=\"85000\"/></a:schemeClr></a:solidFill></a:ln>";
    const GRAY: &str = "<a:schemeClr val=\"tx1\"><a:lumMod val=\"65000\"/><a:lumOff val=\"35000\"/></a:schemeClr>";
    const PLAIN: &str = "idx=\"0\"/>";
    let kind = chart.plots.first().map_or("", |plot| plot.kind.as_str());
    let tiles = matches!(kind, "cx:treemap" | "cx:sunburst");
    let mut style = format!("{HEAD}<cs:chartStyle {NAMESPACES} id=\"{}\">", if chart.looks.style > 48 { chart.looks.style } else { 410 });
    for name in ELEMENTS {
        if name == "dataPointMarkerLayout" {
            style += "<cs:dataPointMarkerLayout symbol=\"circle\" size=\"5\"/>";
            continue;
        }
        let colored = |element: &str| format!("idx=\"0\"><cs:styleClr val=\"auto\"/></cs:{element}>");
        let boxes = kind == "cx:boxWhisker" && name == "dataPoint";
        let line = if boxes || name == "dataPointLine" { colored("lnRef") } else { PLAIN.into() };
        let fill = if name == "dataPoint" { colored("fillRef") } else { PLAIN.into() };
        let shape = match name {
            "chartArea" => format!("<a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill>{PALE}"),
            "dataPoint" if boxes => format!("{POINT}<a:ln>{POINT}</a:ln>"),
            "dataPoint" if tiles => format!("{POINT}<a:ln w=\"19050\"><a:solidFill><a:schemeClr val=\"lt1\"/></a:solidFill></a:ln>"),
            "dataPoint" => POINT.into(),
            "dataPointLine" => format!("<a:ln w=\"28575\" cap=\"rnd\">{POINT}</a:ln>"),
            "gridlineMajor" | "gridlineMinor" | "categoryAxis" | "seriesLine" => PALE.into(),
            _ => String::new(),
        };
        let shape = if shape.is_empty() { shape } else { format!("<cs:spPr>{shape}</cs:spPr>") };
        let (font, size) = match name {
            "title" => (GRAY, "<cs:defRPr sz=\"1400\"/>"),
            "dataLabel" if tiles => ("<a:schemeClr val=\"lt1\"/>", "<cs:defRPr sz=\"900\"/>"),
            "categoryAxis" | "valueAxis" | "legend" | "dataLabel" | "axisTitle" => (GRAY, "<cs:defRPr sz=\"900\"/>"),
            _ => ("<a:schemeClr val=\"tx1\"/>", ""),
        };
        style += &format!(
            "<cs:{name}><cs:lnRef {line}<cs:fillRef {fill}<cs:effectRef idx=\"0\"/><cs:fontRef idx=\"minor\">{font}</cs:fontRef>{shape}{size}</cs:{name}>"
        );
    }
    style += "</cs:chartStyle>";
    let accents: String = (1..=6).map(|accent| format!("<a:schemeClr val=\"accent{accent}\"/>")).collect();
    let colors = format!("{HEAD}<cs:colorStyle {NAMESPACES} meth=\"cycle\" id=\"{}\">{accents}<cs:variation/></cs:colorStyle>", chart.looks.colors.max(10));
    let named = |name: &str| match chart.part.rsplit_once("/dnaChart") {
        Some((folder, number)) => Ok(format!("{folder}/{name}{number}")),
        None if !is_modern(chart) => {
            let (folder, file) = chart.part.rsplit_once('/').unwrap_or(("xl/charts", &chart.part));
            Ok(format!("{folder}/{name}-{file}"))
        }
        None => Err(SaveRefusal::ChartNotModelled { part: chart.part.clone(), detail: "A new chart needs a part name of its own".into(), owner: "dc-zjsg" }),
    };
    Ok([
        Companion {
            part: named("dnaStyle")?,
            relationship: "http://schemas.microsoft.com/office/2011/relationships/chartStyle",
            content_type: "application/vnd.ms-office.chartstyle+xml",
            bytes: style.into_bytes(),
        },
        Companion {
            part: named("dnaColors")?,
            relationship: "http://schemas.microsoft.com/office/2011/relationships/chartColorStyle",
            content_type: "application/vnd.ms-office.chartcolorstyle+xml",
            bytes: colors.into_bytes(),
        },
    ])
}

/// Gives a chart of the file the style and color parts of a style that it did not have.
pub(super) fn restyled(package: &Package, before: &Chart, after: &Chart, out: &mut Changes) -> Result<(), SaveRefusal> {
    if (before.looks.style, before.looks.colors) == (after.looks.style, after.looks.colors) || after.looks.style <= 48 {
        return Ok(());
    }
    let held = package.relationships_of(Some(&after.part));
    for companion in companions(after)? {
        let own = held.iter().flat_map(|own| own.items()).find(|used| used.kind == companion.relationship).and_then(|used| used.resolved.clone());
        let part = own.unwrap_or(companion.part);
        parts::put_part(package, out, &part, companion.bytes);
        parts::ensure_content_type(package, out, &part, companion.content_type)?;
        parts::ensure_relationship(package, out, &after.part, companion.relationship, &part)?;
    }
    Ok(())
}

/// `graphic`, the chart's `xdr:graphicFrame`, as the choice of a reader that knows the chart, beside a text box of
/// `size` (in EMU) for the others.
pub(super) fn alternatives(chart: &Chart, graphic: &str, size: (i64, i64)) -> String {
    // Funnels came to Excel later than the others.
    let (prefix, version) = if chart.plots.iter().any(|plot| plot.kind == "cx:funnel") { ("cx2", "2015/10/21") } else { ("cx1", "2015/9/8") };
    let (width, height) = if size.0 > 0 && size.1 > 0 { size } else { (4_572_000, 2_743_200) };
    format!(
        "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:{prefix}=\"http://schemas.microsoft.com/office/drawing/{version}/chartex\" Requires=\"{prefix}\">{graphic}</mc:Choice><mc:Fallback><xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"0\" name=\"\"/><xdr:cNvSpPr><a:spLocks noTextEdit=\"1\"/></xdr:cNvSpPr></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{width}\" cy=\"{height}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:prstClr val=\"white\"/></a:solidFill><a:ln w=\"1\"><a:solidFill><a:prstClr val=\"green\"/></a:solidFill></a:ln></xdr:spPr><xdr:txBody><a:bodyPr vertOverflow=\"clip\" horzOverflow=\"clip\"/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1100\"/><a:t>This chart isn't available in your version of Excel. Editing this shape or saving this workbook into a different file format will permanently break the chart.</a:t></a:r></a:p></xdr:txBody></xdr:sp></mc:Fallback></mc:AlternateContent>"
    )
}

pub(super) const FRAME_URI: &str = CX;
