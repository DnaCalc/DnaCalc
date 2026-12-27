//! What an axis, a title and the legend of a chart say beyond their place and their numbers (dc-3zb90): the marks and
//! labels of an axis, where it crosses the other one and what it counts in; the fill, the outline and the turned text of
//! titles and legend, whether they lie over the plot, the cell a title shows, and the entries a legend leaves out.
//!
//! The rest of the writer comes first, for a chart of a file and for a new one; this puts single records into what it
//! wrote and leaves everything else as it stands.

use super::{A, C, Patch, RawTag, Reader, SaveRefusal, Splice, font, fresh_number, looks};
use crate::xml::{XmlEvent, XmlPart};
use calc_doc_model::{Chart, ChartAxis, ChartBlanks, ChartPaint, ChartPlace};
use std::collections::{BTreeMap, BTreeSet};

type Span = (usize, usize);

/// The records of an axis in the order of `CT_CatAx`, `CT_DateAx`, `CT_SerAx` and `CT_ValAx`, which agree.
const AXIS: &[&str] = &[
    "axId", "scaling", "delete", "axPos", "majorGridlines", "minorGridlines", "title", "numFmt", "majorTickMark", "minorTickMark",
    "tickLblPos", "spPr", "txPr", "crossAx", "crosses", "crossesAt", "crossBetween", "auto", "lblAlgn", "lblOffset", "tickLblSkip",
    "tickMarkSkip", "noMultiLvlLbl", "baseTimeUnit", "majorUnit", "majorTimeUnit", "minorUnit", "minorTimeUnit", "dispUnits", "extLst",
];
const TITLE: &[&str] = &["tx", "layout", "overlay", "spPr", "txPr", "extLst"];
const LEGEND: &[&str] = &["legendPos", "legendEntry", "layout", "overlay", "spPr", "txPr", "extLst"];
/// The records of `c:chart`.
const CHART: &[&str] = &["title", "autoTitleDeleted", "pivotFmts", "view3D", "floor", "sideWall", "backWall", "plotArea", "legend", "plotVisOnly", "dispBlanksAs", "showDLblsOverMax", "extLst"];
/// The records of `c:chartSpace` after its languages.
const SPACE: &[&str] = &[
    "roundedCorners", "AlternateContent", "style", "clrMapOvr", "pivotSource", "protection", "chart", "spPr", "txPr", "externalData",
    "printSettings", "userShapes", "extLst",
];
/// The records of `c:plotArea`.
const PLOT: &[&str] = &[
    "layout", "areaChart", "area3DChart", "lineChart", "line3DChart", "stockChart", "radarChart", "scatterChart", "pieChart", "pie3DChart",
    "doughnutChart", "barChart", "bar3DChart", "ofPieChart", "surfaceChart", "surface3DChart", "bubbleChart", "valAx", "catAx", "dateAx",
    "serAx", "dTable", "spPr", "extLst",
];
/// The extension of a series with the color of what is below zero.
const INVERTED: &str = "{6F2FDCE9-48DA-4B69-8628-5D25D57E5C99}";
/// The extensions of labels, and of a series with the cells whose texts its labels show.
const LABEL_EXTENSION: &str = "{CE6537A1-D6FC-4f65-9D91-7224C49458BB}";
const LABEL_CELLS: &str = "{02D57815-91ED-43cb-92C2-25804820EDAC}";
const C15: &str = crate::load::chart::FILTER_CHART_NAMESPACE;
/// The floor and the walls of a chart in space, and their records.
pub(super) const WALLS: [&str; 3] = ["floor", "sideWall", "backWall"];
const WALL: &[&str] = &["thickness", "spPr", "pictureOptions", "extLst"];
const LINES: &[&str] = &["spPr"];
/// The records of the labels of a series, and of one of them.
const LABELS: &[&str] = &[
    "dLbl", "idx", "delete", "layout", "tx", "numFmt", "spPr", "txPr", "dLblPos", "showLegendKey", "showVal", "showCatName", "showSerName",
    "showPercent", "showBubbleSize", "separator", "showLeaderLines", "leaderLines", "extLst",
];
/// The records of a plot, whichever kind it is.
const GROUP: &[&str] = &[
    "barDir", "grouping", "ofPieType", "varyColors", "ser", "dLbls", "dropLines", "gapWidth", "gapDepth", "shape", "overlap",
    "splitType", "splitPos", "custSplit", "secondPieSize", "serLines", "bubble3D", "bubbleScale", "showNegBubbles", "sizeRepresents",
    "marker", "axId", "extLst",
];
/// The records of `c:view3D` and of `c:protection`.
const GROUPED: [(&str, &[&str]); 2] = [
    ("view3D", &["rotX", "hPercent", "rotY", "depthPercent", "rAngAx", "perspective"]),
    ("protection", &["chartObject", "data", "formatting", "selection", "userInterface"]),
];

/// Whether a plot of this kind has an element for the setting.
fn holds(kind: &str, setting: &str) -> bool {
    match setting {
        "ofPieType" | "splitType" | "splitPos" | "custSplit" | "secondPieSize" => kind == "ofPieChart",
        "serLines" => matches!(kind, "ofPieChart" | "barChart"),
        "showNegBubbles" => kind == "bubbleChart",
        "gapDepth" => matches!(kind, "bar3DChart" | "line3DChart" | "area3DChart"),
        "shape" => kind == "bar3DChart",
        _ => false,
    }
}

/// The names of `c:builtInUnit`.
const UNITS: [&str; 9] = [
    "hundreds", "thousands", "tenThousands", "hundredThousands", "millions", "tenMillions", "hundredMillions", "billions", "trillions",
];

/// The chart after the change with what this module writes as it was before.
pub(super) fn retain(before: &Chart, retained: &mut Chart) {
    (retained.looks.title_over, retained.looks.legend_over) = (before.looks.title_over, before.looks.legend_over);
    retained.looks.blanks = before.looks.blanks;
    retained.looks.rounded = before.looks.rounded;
    (retained.looks.style, retained.looks.colors) = (before.looks.style, before.looks.colors);
    retained.element_paint.clone_from(&before.element_paint);
    retained.element_turn.clone_from(&before.element_turn);
    retained.element_place.clone_from(&before.element_place);
    retained.legend_hidden.clone_from(&before.legend_hidden);
    retained.looks.na_as_blank = before.looks.na_as_blank;
    retained.settings.clone_from(&before.settings);
}

/// The chart's part with the number of an older style. A newer one is in a part of its own, and leaves the number 2 here.
pub(super) fn styled(bytes: Vec<u8>, style: u16) -> Vec<u8> {
    let number = if (1..=48).contains(&style) { style } else { 2 };
    let Ok(mut text) = String::from_utf8(bytes.clone()) else { return bytes };
    let Some(head) = text.find(":chart>") else { return bytes };
    let mut from = 0;
    let mut found = false;
    while let Some(at) = text[from..].find(":style val=\"").map(|at| from + at + ":style val=\"".len()).filter(|at| *at < head) {
        let Some(end) = text[at..].find('"').map(|end| at + end) else { break };
        let newer = text[at..end].parse::<u16>().is_ok_and(|held| held > 100);
        text.replace_range(at..end, &(number + if newer { 100 } else { 0 }).to_string());
        (from, found) = (at, true);
    }
    if !found && number != 2 {
        let at = text[..head].rfind('<').unwrap_or(head);
        // The prefix that the chart's own elements have.
        let prefix = text[at + 1..head].to_owned();
        let at = [":clrMapOvr", ":pivotSource", ":protection"].iter().filter_map(|name| text[..at].find(&format!("<{prefix}{name}"))).min().unwrap_or(at);
        text.insert_str(at, &format!("<{prefix}:style val=\"{number}\"/>"));
    }
    text.into_bytes()
}

/// The axis after the change with what this module writes as it was before.
pub(super) fn retain_axis(before: &ChartAxis, retained: &mut ChartAxis) -> Result<(), &'static str> {
    let after = retained.clone();
    let tick = |mark: &Option<String>| mark.as_deref().is_none_or(|mark| matches!(mark, "none" | "in" | "out" | "cross"));
    if !tick(&after.major_tick) || !tick(&after.minor_tick) {
        return Err("Use a known tick mark (dc-3zb90)");
    }
    let number = |text: &Option<String>| text.as_deref().is_none_or(|text| text.parse::<f64>().is_ok_and(f64::is_finite));
    let above_zero = |text: &Option<String>| text.as_deref().is_none_or(|text| text.parse::<f64>().is_ok_and(|n| n.is_finite() && n > 0.));
    if !number(&after.crosses_at) || !above_zero(&after.minor_unit) {
        return Err("Use finite numbers for an axis (dc-3zb90)");
    }
    if after.display_unit.as_deref().is_some_and(|unit| !UNITS.contains(&unit) && !above_zero(&after.display_unit)) {
        return Err("Use a known display unit (dc-3zb90)");
    }
    if [after.label_skip, after.mark_skip].into_iter().flatten().any(|skip| !(1..=32767).contains(&skip)) {
        return Err("An axis shows one label for 1 to 32767 categories (dc-3zb90)");
    }
    retained.major_tick.clone_from(&before.major_tick);
    retained.minor_tick.clone_from(&before.minor_tick);
    retained.labels_at.clone_from(&before.labels_at);
    retained.tick_labels_hidden = before.tick_labels_hidden;
    retained.crosses.clone_from(&before.crosses);
    retained.crosses_at.clone_from(&before.crosses_at);
    retained.minor_unit.clone_from(&before.minor_unit);
    (retained.label_skip, retained.mark_skip) = (before.label_skip, before.mark_skip);
    retained.display_unit.clone_from(&before.display_unit);
    retained.settings.clone_from(&before.settings);
    retained.display_unit_label = before.display_unit_label;
    retained.base_unit.clone_from(&before.base_unit);
    retained.major_time_unit.clone_from(&before.major_time_unit);
    retained.minor_time_unit.clone_from(&before.minor_time_unit);
    // The lines of the axis and its gridlines.
    for (held, now) in [
        (Some(&before.paint), Some(&mut retained.paint)),
        (before.major_gridlines.as_ref(), retained.major_gridlines.as_mut()),
        (before.minor_gridlines.as_ref(), retained.minor_gridlines.as_mut()),
    ] {
        if let (Some(held), Some(now)) = (held, now) {
            if !looks::plain(held, now) {
                return Err("Use a plain line in RGB for an axis (dc-3zb90)");
            }
            now.clone_from(held);
        }
    }
    retained.line_hidden = before.line_hidden;
    retained.line_color.clone_from(&before.line_color);
    retained.major_gridline_color.clone_from(&before.major_gridline_color);
    Ok(())
}

/// What [`super::create::render`] wrote of `chart` by itself, and the chart with that in the place of what it leaves open.
pub(super) fn created(chart: &Chart, excel: bool, major_tick: &str, crosses: impl Fn(&ChartAxis) -> Option<String>) -> (Chart, Chart) {
    let (mut written, mut whole) = (chart.clone(), chart.clone());
    written.title_formula = None;
    (written.looks.title_over, written.looks.legend_over) = (false, false);
    written.looks.blanks = ChartBlanks::Gap;
    written.looks.rounded = false;
    written.looks.style = 0;
    written.element_paint.clear();
    written.element_turn.clear();
    written.element_place.clear();
    written.legend_hidden.clear();
    // Only a chart written as Excel writes one has these.
    let stated = |name: &str| if excel { [(name.to_owned(), "0".to_owned())].into() } else { BTreeMap::new() };
    written.looks.na_as_blank |= excel;
    written.settings = stated("showDLblsOverMax");
    if excel {
        whole.settings.entry("showDLblsOverMax".into()).or_insert_with(|| "0".into());
    }
    for plot in &mut whole.plots {
        plot.settings.entry("showNegBubbles".into()).or_insert_with(|| "0".into());
    }
    for plot in &mut written.plots {
        plot.settings = [("showNegBubbles".to_owned(), "0".to_owned())].into();
        for series in &mut plot.series {
            series.invert_color = None;
            for labels in &mut series.labels {
                for labels in std::iter::once(&mut labels.points).flatten().map(|(_, own)| own) {
                    (labels.turn, labels.align, labels.right_to_left, labels.cells) = (None, None, None, false);
                }
                (labels.turn, labels.align, labels.right_to_left, labels.cells) = (None, None, None, false);
            }
            series.label_cells = None;
        }
    }
    let plain = |paint: &mut ChartPaint| *paint = ChartPaint { line: paint.line.clone(), no_line: paint.no_line, width: paint.width, ..ChartPaint::default() };
    for (written, whole) in written.axes.iter_mut().zip(&mut whole.axes) {
        whole.major_tick.get_or_insert_with(|| major_tick.to_owned());
        whole.minor_tick.get_or_insert_with(|| "none".to_owned());
        if whole.crosses_at.is_none() && whole.crosses.is_none() {
            whole.crosses = crosses(whole).map(|_| "autoZero".to_owned());
        }
        *written = ChartAxis {
            minor_tick: Some("none".into()),
            labels_at: None,
            tick_labels_hidden: false,
            crosses: crosses(whole),
            crosses_at: None,
            minor_unit: None,
            label_skip: None,
            mark_skip: None,
            display_unit: None,
            display_unit_label: false,
            base_unit: None,
            major_time_unit: None,
            minor_time_unit: None,
            title_formula: None,
            ..whole.clone()
        };
        plain(&mut written.paint);
        written.major_gridlines.iter_mut().for_each(plain);
        written.minor_gridlines.iter_mut().for_each(plain);
    }
    (written, whole)
}

/// The element `target` ([`Chart::element_text`]) of a part that is changed one record at a time.
struct Element<'a> {
    part: &'a XmlPart,
    bytes: Vec<u8>,
    target: String,
    order: &'static [&'static str],
}

impl Element<'_> {
    /// The records of the element, or of the record `within` of it, and the changes `inner` makes to one of them.
    fn change(
        &mut self,
        within: Option<&str>,
        edit: impl FnOnce(&XmlPart, &mut Reader<'_>, Span, &mut Vec<Patch>) -> Result<(), SaveRefusal>,
    ) -> Result<(), SaveRefusal> {
        let current = self.part.with_bytes(std::mem::take(&mut self.bytes));
        let absent = || SaveRefusal::ChartNotModelled {
            part: current.name().into(),
            detail: format!("The chart has no {} to change", self.target),
            owner: "dc-3zb90",
        };
        let wanted = font::element_span(&current, &self.target)?.ok_or_else(absent)?;
        let mut reader = Reader::new(&current);
        let mut patches = Vec::new();
        let mut inside = false;
        while let Some((event, span)) = reader.next()? {
            let XmlEvent::Start(e) = event else { continue };
            inside |= span.0 == wanted.0;
            if inside && within.is_none_or(|name| e.name.is(C, name)) {
                edit(&current, &mut reader, span, &mut patches)?;
                break;
            }
        }
        patches.sort_by_key(|(span, _)| *span);
        let mut splice = Splice::new(current.bytes());
        for (span, bytes) in patches {
            splice.replace(span, &bytes);
        }
        self.bytes = splice.finish();
        Ok(())
    }

    /// Puts the record `name` in its place, or takes it away.
    fn put(&mut self, name: &str, bytes: Vec<u8>) -> Result<(), SaveRefusal> {
        let order = self.order;
        self.change(None, |xml, reader, span, patches| put_in(xml, reader, span, order, name, bytes, patches))
    }

    fn number(&mut self, name: &str, value: Option<&str>) -> Result<(), SaveRefusal> {
        self.put(name, value.map(|value| fresh_number(name, value)).unwrap_or_default())
    }

    /// Puts this `c:ext` among the element's extensions, in the place of one with the same `uri`; an empty text takes that away.
    fn extend(&mut self, uri: &str, extension: String) -> Result<(), SaveRefusal> {
        self.change(None, |xml, reader, _, patches| {
            let (mut within, mut held) = (None, None);
            let (_, (close, _)) = looks::children(reader, |reader, e, at| {
                if !e.name.is(C, "extLst") || looks::empty(xml, at) {
                    return Ok(None);
                }
                let (_, (close, end)) = looks::children(reader, |reader, e, at| {
                    if e.name.is(C, "ext") && e.attribute("uri") == Some(uri) {
                        let end = reader.element_end()?;
                        held = Some((at.0, end));
                        return Ok(Some(end));
                    }
                    Ok(None)
                })?;
                within = Some(close);
                Ok(Some(end))
            })?;
            let span = held.unwrap_or_else(|| {
                let at = within.unwrap_or(close);
                (at, at)
            });
            let bytes = if within.is_some() || extension.is_empty() { extension } else { format!("<c:extLst xmlns:c=\"{C}\">{extension}</c:extLst>") };
            patches.push((span, bytes.into_bytes()));
            Ok(())
        })
    }

    /// Says in the extension of labels whether they show the texts of cells. What else that extension holds stays.
    fn label_cells(&mut self, on: bool) -> Result<(), SaveRefusal> {
        let flag = format!("<c15:showDataLabelsRange xmlns:c15=\"{C15}\" val=\"{}\"/>", u8::from(on));
        let mut held = false;
        self.change(None, |xml, reader, _, patches| {
            looks::children(reader, |reader, e, at| {
                if !e.name.is(C, "extLst") || looks::empty(xml, at) {
                    return Ok(None);
                }
                looks::children(reader, |reader, e, at| {
                    if !e.name.is(C, "ext") || !e.attribute("uri").is_some_and(|uri| uri.eq_ignore_ascii_case(LABEL_EXTENSION)) || looks::empty(xml, at) {
                        return Ok(None);
                    }
                    held = true;
                    let (mut own, mut next) = (None, None);
                    let (_, (close, end)) = looks::children(reader, |reader, e, at| {
                        let end = reader.element_end()?;
                        match e.name.local.as_str() {
                            "showDataLabelsRange" => own = Some((at.0, end)),
                            "showLeaderLines" | "leaderLines" | "autoCat" => _ = next.get_or_insert(at.0),
                            _ => {}
                        }
                        Ok(Some(end))
                    })?;
                    let at = next.unwrap_or(close);
                    patches.push((own.unwrap_or((at, at)), flag.clone().into_bytes()));
                    Ok(Some(end))
                }).map(|(_, (_, end))| Some(end))
            })?;
            Ok(())
        })?;
        if held {
            return Ok(());
        }
        self.extend(LABEL_EXTENSION, format!("<c:ext xmlns:c=\"{C}\" uri=\"{LABEL_EXTENSION}\" xmlns:c15=\"{C15}\">{flag}</c:ext>"))
    }

    /// Gives the element, or the gridlines `within` it, this fill and outline.
    fn paint(&mut self, within: Option<&str>, before: &ChartPaint, after: &ChartPaint) -> Result<(), SaveRefusal> {
        if before == after {
            return Ok(());
        }
        let order = if within.is_some() { LINES } else { self.order };
        self.change(within, |xml, reader, span, patches| {
            if looks::empty(xml, span) {
                return put_in(xml, reader, span, order, "spPr", looks::paint_xml(after), patches);
            }
            let (found, (close, _)) = looks::children(reader, |reader, e, at| {
                if e.name.is(C, "spPr") && !looks::empty(xml, at) { looks::painted(xml, reader, at, before, after, patches) } else { Ok(None) }
            })?;
            let held = found.iter().find(|(name, _)| name.is(C, "spPr"));
            if held.is_none_or(|(_, span)| looks::empty(xml, *span)) {
                looks::put(&found, close, "spPr", following(order, "spPr"), looks::paint_xml(after), patches);
            }
            Ok(())
        })
    }

    /// Turns the text of the element.
    fn turn(&mut self, turn: Option<i32>) -> Result<(), SaveRefusal> {
        let text = turn.map(|turn| turn.to_string());
        self.text_record("bodyPr", &[("rot", text.as_deref()), ("vert", text.as_ref().map(|_| "horz"))])
    }

    /// Gives each `a:bodyPr` or `a:pPr` of the element's text these attributes.
    fn text_record(&mut self, record: &str, attributes: &[(&str, Option<&str>)]) -> Result<(), SaveRefusal> {
        let order = self.order;
        self.change(None, |xml, reader, _, patches| {
            let mut stated = false;
            let mut path: Vec<bool> = Vec::new();
            let (found, (close, _)) = looks::children(reader, |reader, e, at| {
                if !e.name.is(C, "txPr") && !e.name.is(C, "tx") || looks::empty(xml, at) {
                    return Ok(None);
                }
                // The first `a:bodyPr` of the text, whichever way it is written.
                path.push(true);
                loop {
                    match reader.expect()? {
                        (XmlEvent::Start(e), at) => {
                            path.push(true);
                            if e.name.is(A, record) {
                                stated = true;
                                let tag = RawTag::parse(&xml.bytes()[at.0..at.1]);
                                patches.push((at, tag.rebuilt(attributes, tag.is_empty())));
                            }
                        }
                        (XmlEvent::End(_), (_, end)) => {
                            path.pop();
                            if path.is_empty() {
                                return Ok(Some(end));
                            }
                        }
                        _ => {}
                    }
                }
            })?;
            if !stated && attributes.iter().any(|(_, value)| value.is_some()) {
                let said: String = attributes.iter().filter_map(|(name, value)| Some(format!(" {name}=\"{}\"", super::plain_text((*value)?)))).collect();
                let (body, lines) = if record == "bodyPr" { (said.as_str(), "") } else { ("", said.as_str()) };
                let bytes = format!(
                    "<c:txPr xmlns:c=\"{C}\" xmlns:a=\"{A}\"><a:bodyPr{body}/><a:lstStyle/><a:p><a:pPr{lines}><a:defRPr/></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>"
                );
                looks::put(&found, close, "txPr", following(order, "txPr"), bytes.into_bytes(), patches);
            }
            Ok(())
        })
    }

    /// The entries of a legend that are left out.
    fn entries(&mut self, before: &BTreeSet<u32>, after: &BTreeSet<u32>) -> Result<(), SaveRefusal> {
        self.change(None, |_, reader, _, patches| {
            let mut number = None;
            let mut numbers = Vec::new();
            let (found, (close, _)) = looks::children(reader, |reader, e, _| {
                if !e.name.is(C, "legendEntry") {
                    return Ok(None);
                }
                number = None;
                let (_, (_, end)) = looks::children(reader, |_, e, _| {
                    if e.name.is(C, "idx") {
                        number = e.attribute("val").and_then(|val| val.trim().parse::<u32>().ok());
                    }
                    Ok(None)
                })?;
                numbers.push(number);
                Ok(Some(end))
            })?;
            let entries: Vec<_> = found.iter().filter(|(name, _)| name.is(C, "legendEntry")).map(|(_, span)| *span).zip(numbers).collect();
            for (span, number) in &entries {
                if number.is_some_and(|number| before.contains(&number) != after.contains(&number)) {
                    patches.push((*span, Vec::new()));
                }
            }
            let fresh: Vec<u8> = after.difference(before)
                .flat_map(|number| format!("<c:legendEntry xmlns:c=\"{C}\"><c:idx val=\"{number}\"/><c:delete val=\"1\"/></c:legendEntry>").into_bytes())
                .collect();
            if !fresh.is_empty() {
                let next = || found.iter().find(|(name, _)| following(LEGEND, "legendEntry").iter().any(|next| name.is(C, next))).map_or(close, |(_, span)| span.0);
                let at = entries.last().map_or_else(next, |(span, _)| span.1);
                patches.push(((at, at), fresh));
            }
            Ok(())
        })
    }
}

/// The `c:layout` of an element that someone put in a place.
fn placed(target: &str, place: &ChartPlace) -> Vec<u8> {
    let mut xml = format!("<c:layout xmlns:c=\"{C}\"><c:manualLayout>");
    let mut record = |name: &str, value: &str| xml.push_str(&format!("<c:{name} val=\"{}\"/>", super::plain_text(value)));
    if target == "plot" && place.inner {
        record("layoutTarget", "inner");
    }
    for (name, edge) in [("xMode", &place.x), ("yMode", &place.y)] {
        if edge.as_ref().is_some_and(|edge| !edge.shifted) {
            record(name, "edge");
        }
    }
    let edge = |edge: &Option<calc_doc_model::ChartEdge>| edge.as_ref().map(|edge| edge.at.clone());
    for (name, value) in [("x", edge(&place.x)), ("y", edge(&place.y)), ("w", place.width.clone()), ("h", place.height.clone())] {
        if let Some(value) = value {
            record(name, &value);
        }
    }
    xml.push_str("</c:manualLayout></c:layout>");
    xml.into_bytes()
}

/// The part with `c16r3:dispNaAsBlank` at this value.
fn na_as_blank(xml: &XmlPart, bytes: Vec<u8>, on: bool) -> Result<Vec<u8>, SaveRefusal> {
    const OPTIONS: &str = "http://schemas.microsoft.com/office/drawing/2017/03/chart";
    let number = if on { "1" } else { "0" };
    let mut text = String::from_utf8(bytes).map_err(|_| SaveRefusal::ChartNotModelled {
        part: xml.name().into(), detail: "The chart's part is not UTF-8".into(), owner: "dc-3zb90",
    })?;
    if let Some(from) = text.find(":dispNaAsBlank") {
        let end = text[from..].find('>').map_or(text.len(), |end| from + end);
        if let Some(value) = text[from..end].find("val=\"").map(|at| from + at + 5) {
            let stop = text[value..].find('"').map_or(end, |stop| value + stop);
            text.replace_range(value..stop, number);
        } else {
            text.insert_str(from + ":dispNaAsBlank".len(), &format!(" val=\"{number}\""));
        }
        return Ok(text.into_bytes());
    }
    let option = format!(
        "<c:ext xmlns:c=\"{C}\" uri=\"{{56B9EC1D-385E-4148-901F-78D8002777C0}}\" xmlns:c16r3=\"{OPTIONS}\"><c16r3:dataDisplayOptions16><c16r3:dispNaAsBlank val=\"{number}\"/></c16r3:dataDisplayOptions16></c:ext>"
    );
    let mut element = Element { part: xml, bytes: text.into_bytes(), target: "chart".into(), order: CHART };
    element.extend("{56B9EC1D-385E-4148-901F-78D8002777C0}", option)?;
    Ok(element.bytes)
}

/// The records that stand after `name`.
fn following(order: &'static [&'static str], name: &str) -> &'static [&'static str] {
    &order[order.iter().position(|known| *known == name).map_or(order.len(), |at| at + 1)..]
}

fn put_in(
    xml: &XmlPart, reader: &mut Reader<'_>, span: Span, order: &'static [&'static str], name: &str, bytes: Vec<u8>, patches: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    let (found, (close, end)) = looks::children(reader, |_, _, _| Ok(None))?;
    if looks::empty(xml, span) {
        // An element without content cannot take any, so it opens first.
        let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
        let mut whole = tag.rebuilt(&[], false);
        whole.extend(bytes);
        whole.extend(b"</");
        whole.extend(tag.qualified_name());
        whole.push(b'>');
        patches.push(((span.0, end), whole));
        return Ok(());
    }
    looks::put(&found, close, name, following(order, name), bytes, patches);
    Ok(())
}

/// The attributes of the paragraphs of a label's text.
pub(super) fn lines(labels: &calc_doc_model::ChartLabels) -> [(&'static str, Option<String>); 2] {
    [("algn", labels.align.clone()), ("rtl", labels.right_to_left.map(|on| if on { "1".into() } else { "0".into() }))]
}

/// The part with these records of `after` in the place of those of `before`.
pub(super) fn apply(xml: &XmlPart, bytes: Vec<u8>, before: &Chart, after: &Chart) -> Result<Vec<u8>, SaveRefusal> {
    let mut bytes = bytes;
    for axis in &after.axes {
        let Some(held) = before.axes.iter().find(|held| held.id == axis.id) else { continue };
        let mut element = Element { part: xml, bytes, target: format!("axis:{}", axis.id), order: AXIS };
        for (name, old, new) in [("majorTickMark", &held.major_tick, &axis.major_tick), ("minorTickMark", &held.minor_tick, &axis.minor_tick)] {
            if old != new {
                element.number(name, Some(new.as_deref().unwrap_or("cross")))?;
            }
        }
        let labels = |axis: &ChartAxis| if axis.tick_labels_hidden { "none".to_owned() } else { axis.labels_at.clone().unwrap_or_else(|| "nextTo".into()) };
        if labels(held) != labels(axis) {
            element.number("tickLblPos", Some(&labels(axis)))?;
        }
        if (&held.crosses, &held.crosses_at) != (&axis.crosses, &axis.crosses_at) {
            element.number("crosses", axis.crosses.as_deref().or(Some("autoZero")).filter(|_| axis.crosses_at.is_none()))?;
            element.number("crossesAt", axis.crosses_at.as_deref())?;
        }
        if held.minor_unit != axis.minor_unit {
            element.number("minorUnit", axis.minor_unit.as_deref())?;
        }
        for (name, old, new) in [("tickLblSkip", held.label_skip, axis.label_skip), ("tickMarkSkip", held.mark_skip, axis.mark_skip)] {
            if old != new {
                element.number(name, new.map(|skip| skip.to_string()).as_deref())?;
            }
        }
        for (name, old, new) in [
            ("baseTimeUnit", &held.base_unit, &axis.base_unit),
            ("majorTimeUnit", &held.major_time_unit, &axis.major_time_unit),
            ("minorTimeUnit", &held.minor_time_unit, &axis.minor_time_unit),
        ] {
            if old != new {
                element.number(name, new.as_deref())?;
            }
        }
        for name in ["lblAlgn", "lblOffset", "noMultiLvlLbl"] {
            // The value axis has none in a file, and a date axis only the distance.
            let kept = axis.kind == "catAx" || axis.kind == "dateAx" && name == "lblOffset";
            if kept && held.settings.get(name) != axis.settings.get(name) {
                element.number(name, axis.settings.get(name).map(String::as_str))?;
            }
        }
        if (&held.display_unit, held.display_unit_label) != (&axis.display_unit, axis.display_unit_label) {
            let units = axis.display_unit.as_deref().map(|unit| {
                let name = if UNITS.contains(&unit) { "builtInUnit" } else { "custUnit" };
                let label = if axis.display_unit_label { "<c:dispUnitsLbl><c:layout/></c:dispUnitsLbl>" } else { "" };
                format!("<c:dispUnits xmlns:c=\"{C}\"><c:{name} val=\"{unit}\"/>{label}</c:dispUnits>").into_bytes()
            });
            element.put("dispUnits", units.unwrap_or_default())?;
        }
        element.paint(None, &held.paint, &axis.paint)?;
        for (name, old, new) in [("majorGridlines", &held.major_gridlines, &axis.major_gridlines), ("minorGridlines", &held.minor_gridlines, &axis.minor_gridlines)] {
            if let (Some(old), Some(new)) = (old, new) {
                element.paint(Some(name), old, new)?;
            }
        }
        bytes = element.bytes;
    }
    let mut linked = Vec::new();
    if before.title_formula != after.title_formula {
        linked.push(("title".to_owned(), &after.title_formula, &after.title));
    }
    for axis in &after.axes {
        if before.axes.iter().any(|held| held.id == axis.id && (&held.title_formula, &held.title) != (&axis.title_formula, &axis.title)) {
            linked.push((format!("axis-title:{}", axis.id), &axis.title_formula, &axis.title));
        }
    }
    for (target, formula, text) in linked {
        let (Some(formula), Some(text)) = (formula, text) else { continue };
        let mut element = Element { part: xml, bytes, target: target.clone(), order: TITLE };
        let plain = |text: &str| super::plain_text(text);
        element.put(
            "tx",
            format!(
                "<c:tx xmlns:c=\"{C}\"><c:strRef><c:f>{}</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>{}</c:v></c:pt></c:strCache></c:strRef></c:tx>",
                plain(formula), plain(text)
            ).into_bytes(),
        )?;
        if let Some(style) = after.element_text.get(&target) {
            let style = calc_doc_model::ChartTextStyle {
                color: style.color.clone().filter(|color| color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit())),
                ..style.clone()
            };
            element.put("txPr", font::fresh(&style))?;
        }
        bytes = element.bytes;
    }
    if before.looks.rounded != after.looks.rounded {
        let mut element = Element { part: xml, bytes, target: "space".into(), order: SPACE };
        element.number("roundedCorners", Some(if after.looks.rounded { "1" } else { "0" }))?;
        bytes = element.bytes;
    }
    if before.looks.style != after.looks.style {
        bytes = styled(bytes, after.looks.style);
    }
    if before.looks.blanks != after.looks.blanks {
        let mut element = Element { part: xml, bytes, target: "chart".into(), order: CHART };
        element.number("dispBlanksAs", Some(match after.looks.blanks {
            ChartBlanks::Gap => "gap",
            ChartBlanks::Zero => "zero",
            ChartBlanks::Span => "span",
        }))?;
        bytes = element.bytes;
    }
    if before.settings != after.settings {
        let flat = !after.plots.iter().any(|plot| plot.kind.contains("3D"));
        for (name, members) in GROUPED {
            let of = |chart: &Chart| members.iter().filter_map(|member| {
                chart.settings.get(&format!("{name}/{member}")).map(|value| (*member, value.clone()))
            }).collect::<Vec<_>>();
            let settings = of(after);
            // A flat chart has no view in space, though a macro may give it one until the workbook is closed.
            if of(before) == settings || name == "view3D" && flat {
                continue;
            }
            let (target, order) = if name == "view3D" { ("chart", CHART) } else { ("space", SPACE) };
            let mut element = Element { part: xml, bytes, target: target.into(), order };
            let inner: String = settings.iter().map(|(member, value)| format!("<c:{member} val=\"{}\"/>", super::plain_text(value))).collect();
            element.put(name, if settings.is_empty() { Vec::new() } else { format!("<c:{name} xmlns:c=\"{C}\">{inner}</c:{name}>").into_bytes() })?;
            bytes = element.bytes;
        }
        let over = |chart: &Chart| chart.settings.get("showDLblsOverMax").cloned();
        if over(before) != over(after) {
            let mut element = Element { part: xml, bytes, target: "chart".into(), order: CHART };
            element.number("showDLblsOverMax", over(after).as_deref())?;
            bytes = element.bytes;
        }
    }
    if before.looks.na_as_blank != after.looks.na_as_blank {
        bytes = na_as_blank(xml, bytes, after.looks.na_as_blank)?;
    }
    for (place, plot) in after.plots.iter().enumerate() {
        let Some(held) = before.plots.get(place) else { continue };
        for name in GROUP.iter().filter(|name| holds(&plot.kind, name)) {
            let value = plot.settings.get(*name);
            if held.settings.get(*name) == value && (held.kind == plot.kind || value.is_none()) {
                continue;
            }
            let mut element = Element { part: xml, bytes, target: format!("group:{place}"), order: GROUP };
            match (*name, value) {
                ("serLines", Some(_)) => element.put(name, super::analysis::bars_xml(name, &plot.series_lines_paint))?,
                ("custSplit", Some(points)) => {
                    let points: String = points.split(',').filter_map(|point| point.parse::<u32>().ok()).map(|point| format!("<c:secondPiePt val=\"{point}\"/>")).collect();
                    element.put(name, format!("<c:custSplit xmlns:c=\"{C}\">{points}</c:custSplit>").into_bytes())?;
                }
                (_, value) => element.number(name, value.map(String::as_str))?,
            }
            bytes = element.bytes;
        }
        if plot.kind == "bubbleChart" && held.kind == plot.kind {
            let mut element = Element { part: xml, bytes, target: format!("group:{place}"), order: GROUP };
            if held.bubble_scale != plot.bubble_scale {
                element.number("bubbleScale", plot.bubble_scale.map(|scale| scale.to_string()).as_deref())?;
            }
            if held.bubble_width != plot.bubble_width {
                element.number("sizeRepresents", Some(if plot.bubble_width { "w" } else { "area" }))?;
            }
            bytes = element.bytes;
        }
    }
    // The color of what is below zero.
    let inverted = |chart: &Chart| chart.plots.iter().filter(|plot| plot.kind == "barChart").flat_map(|plot| &plot.series)
        .map(|series| (series.index, series.invert_color.clone())).collect::<BTreeMap<_, _>>();
    let held = inverted(before);
    for (index, color) in inverted(after) {
        if held.get(&index).cloned().flatten() == color {
            continue;
        }
        let extension = color.map(|color| {
            let fill = String::from_utf8(super::colour::fill(Some(&color))).unwrap_or_default();
            format!(
                "<c:ext xmlns:c=\"{C}\" uri=\"{INVERTED}\" xmlns:c14=\"http://schemas.microsoft.com/office/drawing/2007/8/2/chart\"><c14:invertSolidFillFmt><c14:spPr xmlns:a=\"{A}\">{fill}</c14:spPr></c14:invertSolidFillFmt></c:ext>"
            )
        });
        let mut element = Element { part: xml, bytes, target: format!("series:{index}"), order: GROUP };
        element.extend(INVERTED, extension.unwrap_or_default())?;
        bytes = element.bytes;
    }
    // How the labels are turned: the rest of them is written with their series.
    let turns = |chart: &Chart| {
        let labels = chart.plots.iter().flat_map(|plot| &plot.series).filter_map(|series| Some((series.index, series.labels.as_ref()?)));
        labels.filter(|(_, labels)| !labels.deleted || !labels.points.is_empty()).flat_map(|(index, labels)| {
            std::iter::once((format!("labels:{index}"), labels.turn))
                .chain(labels.points.iter().filter(|(_, own)| !own.deleted).map(move |(point, own)| (format!("label:{index}:{point}"), own.turn)))
                .collect::<Vec<_>>()
        }).collect::<BTreeMap<_, _>>()
    };
    let held = turns(before);
    for (target, turn) in turns(after) {
        if held.get(&target).copied().flatten() != turn {
            let mut element = Element { part: xml, bytes, target, order: LABELS };
            element.turn(turn)?;
            bytes = element.bytes;
        }
    }
    // Where the lines of the labels stand, and whether they show the texts of cells.
    let said = |chart: &Chart| {
        let labels = chart.plots.iter().flat_map(|plot| &plot.series).filter_map(|series| Some((series.index, series.labels.as_ref()?)));
        labels.flat_map(|(index, labels)| {
            std::iter::once((format!("labels:{index}"), labels)).chain(labels.points.iter().map(move |(point, own)| (format!("label:{index}:{point}"), own)))
                .filter(|(_, labels)| !labels.deleted).map(|(target, labels)| (target, (lines(labels), labels.cells))).collect::<Vec<_>>()
        }).collect::<BTreeMap<_, _>>()
    };
    let held = said(before);
    for (target, (lines, cells)) in said(after) {
        let (old_lines, old_cells) = held.get(&target).cloned().unwrap_or_else(|| (lines.clone().map(|(name, _)| (name, None)), false));
        let mut element = Element { part: xml, bytes, target, order: LABELS };
        if old_lines != lines {
            element.text_record("pPr", &lines.each_ref().map(|(name, value)| (*name, value.as_deref())))?;
        }
        if old_cells != cells {
            element.label_cells(cells)?;
        }
        bytes = element.bytes;
    }
    let cells = |chart: &Chart| chart.plots.iter().flat_map(|plot| &plot.series).map(|series| (series.index, series.label_cells.clone())).collect::<BTreeMap<_, _>>();
    let held = cells(before);
    for (index, cells) in cells(after) {
        if held.get(&index).cloned().flatten() == cells {
            continue;
        }
        let extension = cells.as_ref().map(|cells| {
            let points: String = cells.cache.iter().enumerate()
                .filter_map(|(at, text)| Some(format!("<c:pt idx=\"{at}\"><c:v>{}</c:v></c:pt>", super::plain_text(text.as_deref()?)))).collect();
            format!(
                "<c:ext xmlns:c=\"{C}\" uri=\"{LABEL_CELLS}\" xmlns:c15=\"{C15}\"><c15:datalabelsRange><c15:f>{}</c15:f><c15:dlblRangeCache><c:ptCount val=\"{}\"/>{points}</c15:dlblRangeCache></c15:datalabelsRange></c:ext>",
                super::plain_text(cells.formula.as_deref().unwrap_or_default()), cells.cache.len()
            )
        });
        let mut element = Element { part: xml, bytes, target: format!("series:{index}"), order: GROUP };
        element.extend(LABEL_CELLS, extension.unwrap_or_default())?;
        bytes = element.bytes;
    }
    // A title or legend that goes takes along what it said.
    let stays = |target: &str| match target {
        "title" => after.title.is_some() || after.title_formula.is_some() || after.automatic_title(),
        "legend" => after.legend.is_some(),
        "plot" => true,
        "floor" | "sideWall" | "backWall" => after.plots.iter().any(|plot| plot.kind.contains("3D")),
        _ => after.axes.iter().any(|axis| target == format!("axis:{}", axis.id) || axis.title.is_some() && target == format!("axis-title:{}", axis.id)),
    };
    // Where the lines of the titles stand.
    for target in after.settings.keys().chain(before.settings.keys()).filter_map(|name| Some(name.rsplit_once('/')?.0)).filter(|name| name.contains("title")).collect::<BTreeSet<_>>() {
        let of = |chart: &Chart| ["algn", "rtl"].map(|name| (name, chart.settings.get(&format!("{target}/{name}")).cloned()));
        let lines = of(after);
        if of(before) != lines && stays(target) {
            let mut element = Element { part: xml, bytes, target: target.to_owned(), order: TITLE };
            element.text_record("pPr", &lines.each_ref().map(|(name, value)| (*name, value.as_deref())))?;
            bytes = element.bytes;
        }
    }
    for (target, order, over) in [
        ("title", TITLE, (before.looks.title_over, after.looks.title_over)),
        ("legend", LEGEND, (before.looks.legend_over, after.looks.legend_over)),
    ] {
        let mut element = Element { part: xml, bytes, target: target.into(), order };
        if over.0 != over.1 && stays(target) {
            element.number("overlay", Some(if over.1 { "1" } else { "0" }))?;
        }
        bytes = element.bytes;
    }
    for wall in WALLS {
        let thickness = |chart: &Chart| chart.settings.get(&format!("{wall}/thickness")).cloned();
        let thick = thickness(before) != thickness(after);
        if !stays(wall) || !thick && before.element_paint.get(wall) == after.element_paint.get(wall) {
            continue;
        }
        if font::element_span(&xml.with_bytes(bytes.clone()), wall)?.is_none() {
            let mut element = Element { part: xml, bytes, target: "chart".into(), order: CHART };
            element.put(wall, format!("<c:{wall} xmlns:c=\"{C}\"><c:thickness val=\"0\"/></c:{wall}>").into_bytes())?;
            bytes = element.bytes;
        }
        if thick {
            let mut element = Element { part: xml, bytes, target: wall.into(), order: WALL };
            element.number("thickness", thickness(after).as_deref())?;
            bytes = element.bytes;
        }
    }
    let order = |target: &str| if WALLS.contains(&target) { WALL } else if target == "legend" { LEGEND } else if target == "plot" { PLOT } else if target.starts_with("axis:") { AXIS } else { TITLE };
    let nothing = ChartPaint::default();
    for target in before.element_paint.keys().chain(after.element_paint.keys()).collect::<BTreeSet<_>>() {
        let (old, new) = (before.element_paint.get(target).unwrap_or(&nothing), after.element_paint.get(target).unwrap_or(&nothing));
        if old != new && stays(target) {
            // These can also say that they have no fill.
            if !looks::plain(old, &ChartPaint { no_fill: old.no_fill, ..new.clone() }) {
                return Err(SaveRefusal::ChartNotModelled {
                    part: xml.name().into(),
                    detail: "Use a plain fill and line in RGB (dc-3zb90)".into(),
                    owner: "dc-3zb90",
                });
            }
            let mut element = Element { part: xml, bytes, target: target.clone(), order: order(target) };
            element.paint(None, old, new)?;
            bytes = element.bytes;
        }
    }
    for target in before.element_turn.keys().chain(after.element_turn.keys()).collect::<BTreeSet<_>>() {
        let (old, new) = (before.element_turn.get(target), after.element_turn.get(target));
        if old != new && stays(target) {
            let mut element = Element { part: xml, bytes, target: target.clone(), order: order(target) };
            element.turn(new.copied())?;
            bytes = element.bytes;
        }
    }
    for target in before.element_place.keys().chain(after.element_place.keys()).collect::<BTreeSet<_>>() {
        let (old, new) = (before.element_place.get(target), after.element_place.get(target));
        if old != new && stays(target) {
            let mut element = Element { part: xml, bytes, target: target.clone(), order: order(target) };
            element.put("layout", new.map(|new| placed(target, new)).unwrap_or_default())?;
            bytes = element.bytes;
        }
    }
    if before.legend_hidden != after.legend_hidden && stays("legend") {
        let mut element = Element { part: xml, bytes, target: "legend".into(), order: LEGEND };
        element.entries(&before.legend_hidden, &after.legend_hidden)?;
        bytes = element.bytes;
    }
    Ok(bytes)
}
