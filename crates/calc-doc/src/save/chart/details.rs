//! What an axis, a title and the legend of a chart say beyond their place and their numbers (dc-3zb90): the marks and
//! labels of an axis, where it crosses the other one and what it counts in; the fill, the outline and the turned text of
//! titles and legend, whether they lie over the plot, the cell a title shows, and the entries a legend leaves out.
//!
//! The rest of the writer comes first, for a chart of a file and for a new one; this puts single records into what it
//! wrote and leaves everything else as it stands.

use super::{A, C, Patch, RawTag, Reader, SaveRefusal, Splice, font, fresh_number, looks};
use crate::xml::{XmlEvent, XmlPart};
use calc_doc_model::{Chart, ChartAxis, ChartBlanks, ChartPaint, ChartPlace};
use std::collections::BTreeSet;

type Span = (usize, usize);

/// The records of an axis in the order of `CT_CatAx`, `CT_DateAx`, `CT_SerAx` and `CT_ValAx`, which agree.
const AXIS: &[&str] = &[
    "axId", "scaling", "delete", "axPos", "majorGridlines", "minorGridlines", "title", "numFmt", "majorTickMark", "minorTickMark",
    "tickLblPos", "spPr", "txPr", "crossAx", "crosses", "crossesAt", "crossBetween", "auto", "lblAlgn", "lblOffset", "tickLblSkip",
    "tickMarkSkip", "noMultiLvlLbl", "baseTimeUnit", "majorUnit", "majorTimeUnit", "minorUnit", "minorTimeUnit", "dispUnits", "extLst",
];
const TITLE: &[&str] = &["tx", "layout", "overlay", "spPr", "txPr", "extLst"];
const LEGEND: &[&str] = &["legendPos", "legendEntry", "layout", "overlay", "spPr", "txPr", "extLst"];
/// The records of `c:chart` that come after the plot area.
const CHART: &[&str] = &["plotArea", "legend", "plotVisOnly", "dispBlanksAs", "showDLblsOverMax", "extLst"];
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
const LINES: &[&str] = &["spPr"];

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
pub(super) fn created(chart: &Chart, major_tick: &str, crosses: impl Fn(&ChartAxis) -> Option<String>) -> (Chart, Chart) {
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
        let order = self.order;
        let text = turn.map(|turn| turn.to_string());
        let attributes = [("rot", text.as_deref()), ("vert", text.as_ref().map(|_| "horz"))];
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
                            if e.name.is(A, "bodyPr") {
                                stated = true;
                                let tag = RawTag::parse(&xml.bytes()[at.0..at.1]);
                                patches.push((at, tag.rebuilt(&attributes, tag.is_empty())));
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
            if let (false, Some(turn)) = (stated, turn) {
                let bytes = format!(
                    "<c:txPr xmlns:c=\"{C}\" xmlns:a=\"{A}\"><a:bodyPr rot=\"{turn}\" vert=\"horz\"/><a:lstStyle/><a:p><a:pPr><a:defRPr/></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>"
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
    // A title or legend that goes takes along what it said.
    let stays = |target: &str| match target {
        "title" => after.title.is_some() || after.title_formula.is_some() || after.automatic_title(),
        "legend" => after.legend.is_some(),
        "plot" => true,
        _ => after.axes.iter().any(|axis| target == format!("axis:{}", axis.id) || axis.title.is_some() && target == format!("axis-title:{}", axis.id)),
    };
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
    let order = |target: &str| if target == "legend" { LEGEND } else if target == "plot" { PLOT } else if target.starts_with("axis:") { AXIS } else { TITLE };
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
