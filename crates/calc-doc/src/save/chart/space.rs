//! Charts in space (`c:bar3DChart` and its like), surfaces and pies with a second plot that DNA Calc makes itself (dc-3zb90).
//!
//! The flat chart of the same data is written first. This gives its plot the other name, takes away what a plot in
//! space has no record for, and adds the view, the floor, the walls and the third axis.

use super::{C, SaveRefusal, details, fresh_number};
use crate::xml::{XmlLimits, XmlPart};
use calc_doc_model::Chart;

/// The flat plot for one in space.
fn flat_kind(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "bar3DChart" => "barChart",
        "line3DChart" => "lineChart",
        "area3DChart" => "areaChart",
        "surfaceChart" | "surface3DChart" => "areaChart",
        "pie3DChart" | "ofPieChart" => "pieChart",
        _ => return None,
    })
}

pub(super) fn stands(chart: &Chart) -> bool {
    chart.plots.iter().any(|plot| flat_kind(&plot.kind).is_some())
}

/// Takes the records `<c:name val="…"/>` out of `text`, which this program wrote.
fn without(text: &str, name: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    let open = format!("<c:{name} ");
    while let Some(at) = rest.find(&open) {
        out.push_str(&rest[..at]);
        rest = rest[at..].split_once("/>").map_or("", |(_, rest)| rest);
    }
    out + rest
}

fn number(name: &str, value: &str) -> String {
    String::from_utf8_lossy(&fresh_number(name, value)).into_owned()
}

pub(super) fn render(chart: &Chart) -> Result<Vec<u8>, SaveRefusal> {
    let refused = |detail: &str| SaveRefusal::ChartNotModelled { part: chart.part.clone(), detail: detail.into(), owner: "dc-3zb90" };
    let [plot] = chart.plots.as_slice() else { return Err(refused("A chart in space has one plot")) };
    let kind = flat_kind(&plot.kind).ok_or_else(|| refused("This chart in space cannot be written"))?;
    let depth = chart.axes.iter().find(|axis| axis.kind == "serAx");
    // What the flat chart has no place for; it is written into the finished one.
    let own = |key: &String| ["view3D/", "floor/", "sideWall/", "backWall/"].iter().any(|start| key.starts_with(start));
    let mut before = chart.clone();
    before.settings.retain(|key, _| !own(key));
    before.element_paint.retain(|key, _| !details::WALLS.contains(&key.as_str()));
    before.plots[0].settings.retain(|key, _| !matches!(key.as_str(), "gapDepth" | "shape" | "ofPieType" | "splitType" | "splitPos" | "custSplit" | "secondPieSize" | "serLines"));
    let mut flat = before.clone();
    flat.axes.retain(|axis| axis.kind != "serAx");
    let across: Vec<u32> = flat.axes.iter().map(|axis| axis.id).collect();
    let lying = &mut flat.plots[0];
    lying.kind = kind.into();
    lying.axis_ids.retain(|id| across.contains(id));
    if plot.grouping.as_deref() == Some("standard") && kind == "barChart" {
        lying.grouping = Some("clustered".into());
    }
    if plot.kind.starts_with("surface") {
        lying.grouping = Some("standard".into());
    }
    lying.markers = true;
    lying.series.iter_mut().for_each(|series| series.marker = None);

    let text = String::from_utf8(super::create::render(&flat)?).expect("a chart is written as UTF-8");
    let (open, close) = (format!("<c:{kind}>"), format!("</c:{kind}>"));
    let broken = || refused("The plot was not written");
    let (head, rest) = text.split_once(&open).ok_or_else(broken)?;
    let (body, foot) = rest.split_once(&close).ok_or_else(broken)?;
    let (mut series, mut tail) = match body.rfind("</c:ser>") {
        Some(at) => body.split_at(at + "</c:ser>".len()),
        None => body.split_at(body.find("<c:dLbls>").or_else(|| body.find("<c:axId ")).unwrap_or(body.len())),
    };
    // The grouping stands before the series, the only one of the plot.
    let grouped = series.replacen("val=\"clustered\"", "val=\"standard\"", 1);
    if lying_apart(plot) {
        series = &grouped;
    }
    let surface = plot.kind.starts_with("surface");
    let smooth;
    if surface {
        // A surface has a word for its lines in the place of all that a plot says before its series, and no labels.
        let first = series.find("<c:ser>").unwrap_or(series.len());
        smooth = number("wireframe", if plot.wireframe { "1" } else { "0" }) + &series[first..];
        series = &smooth;
        if let Some((_, rest)) = tail.split_once("</c:dLbls>") {
            tail = rest;
        }
    }
    let mut kept = String::new();
    for name in ["overlap", "marker", "smooth", "firstSliceAng", "holeSize"] {
        kept = without(tail, name);
        tail = &kept;
    }
    let mut tail = kept;
    if plot.kind == "ofPieChart" {
        tail.push_str(&number("gapWidth", &plot.bar_gap.to_string()));
    }
    if kind != "pieChart" {
        // The third axis; a plot without one says 0.
        let end = tail.rfind("<c:axId ").and_then(|at| tail[at..].find("/>").map(|end| at + end + 2)).ok_or_else(broken)?;
        tail.insert_str(end, &number("axId", &depth.map_or(0, |axis| axis.id).to_string()));
    }
    let mut foot = foot.to_owned();
    if let Some(axis) = depth {
        let end = foot.rfind("Ax>").map(|at| at + 3).ok_or_else(broken)?;
        let crossed = axis.cross_axis.or(plot.axis_ids.get(1).copied()).unwrap_or(1);
        foot.insert_str(end, &[
            "<c:serAx>".to_owned(), number("axId", &axis.id.to_string()), "<c:scaling><c:orientation val=\"minMax\"/></c:scaling>".to_owned(),
            number("delete", if axis.deleted { "1" } else { "0" }), number("axPos", axis.position.as_deref().unwrap_or("b")),
            number("majorTickMark", axis.major_tick.as_deref().unwrap_or("out")), number("minorTickMark", "none"), number("tickLblPos", "nextTo"),
            number("crossAx", &crossed.to_string()), number("crosses", "autoZero"), "</c:serAx>".to_owned(),
        ].concat());
    }
    let name = &plot.kind;
    let bytes = format!("{head}<c:{name}>{series}{tail}</c:{name}>{foot}").into_bytes();
    let part = XmlPart::new(chart.part.clone(), bytes.clone(), XmlLimits::default());
    details::apply(&part, bytes, &before, chart)
}

/// Whether the series stand behind each other and not beside.
fn lying_apart(plot: &calc_doc_model::ChartPlot) -> bool {
    plot.kind == "bar3DChart" && plot.grouping.as_deref() == Some("standard")
}
