//! The looks a macro gives the marks of a chart (dc-3zb90): the space between bars and their overlap, colors that vary
//! by point, a pie's first slice and a doughnut's hole; and of a series its markers, its smoothing, the color below zero,
//! the slices pulled out and the points painted by themselves.

use super::{C, Patch, Reader, SaveRefusal, colour, fresh_number};
use crate::xml::{XmlElement, XmlEvent, XmlName, XmlPart, XmlStr};
use calc_doc_model::{ChartBorder, ChartMarker, ChartPaint, ChartPlot, ChartSeries};

type Span = (usize, usize);

/// The records of a series in the order of `CT_BarSer`, `CT_LineSer`, `CT_PieSer` and their like.
const SERIES_ORDER: [&str; 21] = [
    "idx", "order", "tx", "spPr", "invertIfNegative", "pictureOptions", "marker", "explosion", "dPt", "dLbls", "trendline",
    "errBars", "cat", "xVal", "val", "yVal", "bubbleSize", "bubble3D", "smooth", "shape", "extLst",
];

fn rgb(color: &Option<String>) -> bool {
    color.as_deref().is_none_or(colour::known)
}

/// Whether the change from one paint to the other is of a plain fill and a plain outline.
pub(super) fn plain(before: &ChartPaint, after: &ChartPaint) -> bool {
    let mut kept = after.clone();
    kept.fill.clone_from(&before.fill);
    kept.gradient.clone_from(&before.gradient);
    kept.line.clone_from(&before.line);
    kept.dash.clone_from(&before.dash);
    kept.shadow.clone_from(&before.shadow);
    (kept.no_fill, kept.no_line, kept.width) = (before.no_fill, before.no_line, before.width);
    kept == *before && after.gradient.iter().flat_map(|own| &own.stops).all(|(_, color)| rgb(color)) && (before.fill == after.fill || rgb(&after.fill)) && (border(before) == border(after) || rgb(&after.line))
}

use colour::of_paint as filled;

fn border(paint: &ChartPaint) -> ChartBorder {
    ChartBorder { none: paint.no_line, color: paint.line.clone(), dash: paint.dash.clone(), width: paint.width }
}

/// The plot with the looks of `before` where this file saves a change of them.
pub(super) fn retain_plot(before: &ChartPlot, retained: &mut ChartPlot) -> Result<(), &'static str> {
    if before.vary_colors != retained.vary_colors && before.kind != "stockChart" {
        retained.vary_colors = before.vary_colors;
    }
    if matches!(before.kind.as_str(), "barChart" | "bar3DChart" | "ofPieChart") {
        if retained.bar_gap > 500 || !(-100..=100).contains(&retained.bar_overlap) {
            return Err("Use a gap from 0 to 500 and an overlap from -100 to 100");
        }
        (retained.bar_gap, retained.bar_overlap) = (before.bar_gap, before.bar_overlap);
    }
    if matches!(before.kind.as_str(), "pieChart" | "doughnutChart") {
        retained.first_slice = before.first_slice;
    }
    if before.kind == "bubbleChart" {
        (retained.bubble_scale, retained.bubble_width) = (before.bubble_scale, before.bubble_width);
    }
    retained.settings.clone_from(&before.settings);
    if before.kind == "doughnutChart" && before.hole != retained.hole {
        if !(10..=90).contains(&retained.hole) {
            return Err("Use a hole from 10 to 90 percent");
        }
        retained.hole = before.hole;
    }
    Ok(())
}

/// The series with the looks of `before` where this file saves a change of them.
pub(super) fn retain_series(kind: &str, before: &ChartSeries, retained: &mut ChartSeries) -> Result<(), &'static str> {
    let nothing = ChartPaint::default();
    if marked(kind) {
        if let Some(marker) = &retained.marker {
            let paint = before.marker.as_ref().map_or(&nothing, |marker| &marker.paint);
            if before.marker != retained.marker && !plain(paint, &marker.paint) {
                return Err("This paint of a marker is not modelled (dc-zjsg)");
            }
        }
        retained.marker.clone_from(&before.marker);
        let held = |index: u32| point_marker(before, index).map_or(&nothing, |marker| &marker.paint);
        if retained.point_markers.iter().any(|(index, marker)| {
            point_marker(before, *index) != Some(marker) && !plain(held(*index), &marker.paint)
        }) {
            return Err("This paint of a marker is not modelled (dc-zjsg)");
        }
        retained.point_markers.clone_from(&before.point_markers);
    }
    if matches!(kind, "lineChart" | "scatterChart") {
        retained.smooth = before.smooth;
    }
    if matches!(kind, "barChart" | "bubbleChart" | "bar3DChart") {
        retained.invert = before.invert;
        if matches!(kind, "barChart" | "bar3DChart") {
            if retained.invert_color.as_deref().is_some_and(|color| !colour::known(color)) {
                return Err("This color below zero is not modelled (dc-zjsg)");
            }
            retained.invert_color.clone_from(&before.invert_color);
        }
    }
    if matches!(kind, "pieChart" | "doughnutChart" | "pie3DChart" | "ofPieChart") {
        retained.exploded.clone_from(&before.exploded);
    }
    if matches!(kind, "barChart" | "bubbleChart" | "pieChart" | "doughnutChart" | "bar3DChart" | "pie3DChart" | "ofPieChart") {
        let held = |index: u32| before.points.iter().find(|(at, _)| *at == index).map_or(&nothing, |(_, paint)| paint);
        if retained.points.iter().any(|(index, paint)| !plain(held(*index), paint))
            || before.points.iter().any(|(index, _)| !retained.points.iter().any(|(at, _)| at == index))
        {
            return Err("This paint of a point is not modelled (dc-zjsg)");
        }
        retained.points.clone_from(&before.points);
    }
    Ok(())
}

fn marked(kind: &str) -> bool {
    matches!(kind, "lineChart" | "scatterChart" | "radarChart" | "stockChart")
}

fn flag(name: &str, on: bool) -> Vec<u8> {
    fresh_number(name, if on { "1" } else { "0" })
}

pub(super) fn paint_xml(paint: &ChartPaint) -> Vec<u8> {
    colour::with_shadow(colour::fresh_fill(filled(paint).as_deref(), &border(paint)), paint.shadow.as_ref())
}

/// A `c:marker` written anew.
pub(super) fn marker_xml(marker: &ChartMarker) -> Vec<u8> {
    let mut bytes = format!("<c:marker xmlns:c=\"{C}\">").into_bytes();
    bytes.extend(fresh_number("symbol", marker.symbol.as_deref().unwrap_or("auto")));
    if let Some(size) = marker.size {
        bytes.extend(fresh_number("size", &size.to_string()));
    }
    bytes.extend(paint_xml(&marker.paint));
    bytes.extend(b"</c:marker>");
    bytes
}

fn explosion(series: &ChartSeries, point: Option<u32>) -> Option<u32> {
    series.exploded.iter().find(|(at, _)| *at == point).map(|(_, percent)| *percent)
}

fn point_marker(series: &ChartSeries, point: u32) -> Option<&ChartMarker> {
    series.point_markers.iter().find(|(at, _)| *at == point).map(|(_, marker)| marker)
}

fn point_xml(kind: &str, series: &ChartSeries, index: u32) -> Vec<u8> {
    let mut bytes = format!("<c:dPt xmlns:c=\"{C}\">").into_bytes();
    bytes.extend(fresh_number("idx", &index.to_string()));
    if matches!(kind, "barChart" | "bubbleChart") {
        bytes.extend(flag("invertIfNegative", series.invert));
    }
    if let Some(marker) = point_marker(series, index) {
        bytes.extend(marker_xml(marker));
    }
    bytes.extend(flag("bubble3D", false));
    if let Some(percent) = explosion(series, Some(index)) {
        bytes.extend(fresh_number("explosion", &percent.to_string()));
    }
    if let Some((_, paint)) = series.points.iter().find(|(at, _)| *at == index) {
        bytes.extend(paint_xml(paint));
    }
    bytes.extend(b"</c:dPt>");
    bytes
}

/// The points of a series that have a record of their own, in order.
fn own_points(series: &ChartSeries) -> Vec<u32> {
    let mut points: Vec<_> = series.points.iter().map(|(at, _)| *at).chain(series.exploded.iter().filter_map(|(at, _)| *at))
        .chain(series.point_markers.iter().map(|(at, _)| *at)).collect();
    points.sort_unstable();
    points.dedup();
    points
}

/// The slices pulled out and the painted points of a series written anew. They stand before its labels.
pub(super) fn fresh_points(kind: &str, series: &ChartSeries) -> Vec<u8> {
    let whole = explosion(series, None).map(|percent| fresh_number("explosion", &percent.to_string())).unwrap_or_default();
    whole.into_iter().chain(own_points(series).into_iter().flat_map(|index| point_xml(kind, series, index))).collect()
}

/// The children of the element whose start tag was read, each seen by `inner` first, which says where it ends if it read
/// it; then where the element's end tag starts and stops.
pub(super) fn children(
    reader: &mut Reader<'_>,
    mut inner: impl FnMut(&mut Reader<'_>, &XmlElement, Span) -> Result<Option<usize>, SaveRefusal>,
) -> Result<(Vec<(XmlName, Span)>, Span), SaveRefusal> {
    let mut found = Vec::new();
    loop {
        match reader.expect()? {
            (XmlEvent::Start(e), span) => {
                let end = match inner(reader, &e, span)? {
                    Some(end) => end,
                    None => reader.element_end()?,
                };
                found.push((e.name, (span.0, end)));
            }
            (XmlEvent::End(_), span) => return Ok((found, span)),
            _ => {}
        }
    }
}

/// Writes `bytes` for the record `name`: in its place, or before the first of `following`.
pub(super) fn put(found: &[(XmlName, Span)], close: usize, name: &str, following: &[&str], bytes: Vec<u8>, patches: &mut Vec<Patch>) {
    let held = found.iter().find(|(n, _)| n.is(C, name)).map(|(_, span)| *span);
    let next = || found.iter().find(|(n, _)| following.iter().any(|next| n.is(C, next))).map_or(close, |(_, span)| span.0);
    let span = held.unwrap_or_else(|| {
        let at = next();
        (at, at)
    });
    if held.is_some() || !bytes.is_empty() {
        patches.push((span, bytes));
    }
}

/// The new `c:spPr` of a marker or a point that has one.
pub(super) fn painted(
    xml: &XmlPart, reader: &mut Reader<'_>, span: Span, before: &ChartPaint, after: &ChartPaint, patches: &mut Vec<Patch>,
) -> Result<Option<usize>, SaveRefusal> {
    if before == after {
        return Ok(None);
    }
    let (held, line) = (border(before), border(after));
    let fill = filled(after);
    let edit = colour::AreaEdit {
        fill: (filled(before) != fill).then_some(fill.as_deref()),
        border: (held != line).then_some((&held, &line)),
        shadow: colour::shadow_edit(before, after),
    };
    let (end, bytes) = colour::replace_area(xml, reader, span, edit)?;
    patches.push(((span.0, end), bytes));
    Ok(Some(end))
}

/// An element without content cannot take any, so it is written anew.
pub(super) fn empty(xml: &XmlPart, span: Span) -> bool {
    xml.bytes()[span.0..span.1].ends_with(b"/>")
}

/// The changes inside a series' `c:marker`, whose start tag was read; where it ends.
pub(super) fn patch_marker(
    xml: &XmlPart, reader: &mut Reader<'_>, span: Span, before: &ChartMarker, after: Option<&ChartMarker>, patches: &mut Vec<Patch>,
) -> Result<usize, SaveRefusal> {
    let whole = match after {
        None => Some(Vec::new()),
        Some(after) if empty(xml, span) => Some(marker_xml(after)),
        Some(_) => None,
    };
    if let Some(bytes) = whole {
        let end = reader.element_end()?;
        patches.push(((span.0, end), bytes));
        return Ok(end);
    }
    let after = after.expect("a marker that stays");
    let (found, (close, end)) = children(reader, |reader, e, at| {
        if e.name.is(C, "spPr") { painted(xml, reader, at, &before.paint, &after.paint, patches) } else { Ok(None) }
    })?;
    if before.symbol != after.symbol {
        put(&found, close, "symbol", &["size", "spPr", "extLst"], fresh_number("symbol", after.symbol.as_deref().unwrap_or("auto")), patches);
    }
    if before.size != after.size {
        let size = after.size.map(|size| fresh_number("size", &size.to_string())).unwrap_or_default();
        put(&found, close, "size", &["spPr", "extLst"], size, patches);
    }
    if before.paint != after.paint && !found.iter().any(|(n, _)| n.is(C, "spPr")) {
        put(&found, close, "spPr", &["extLst"], paint_xml(&after.paint), patches);
    }
    Ok(end)
}

/// The changes inside one `c:dPt`, whose start tag was read; where it ends.
pub(super) fn patch_point(
    xml: &XmlPart, reader: &mut Reader<'_>, before: &ChartSeries, after: &ChartSeries, patches: &mut Vec<Patch>,
) -> Result<usize, SaveRefusal> {
    let nothing = ChartPaint::default();
    let paint = |series: &ChartSeries, index: u32| series.points.iter().find(|(at, _)| *at == index).map_or(nothing.clone(), |(_, paint)| paint.clone());
    let mut index = 0;
    let (found, (close, end)) = children(reader, |reader, e, at| {
        if e.name.is(C, "idx") {
            index = e.attribute("val").and_then(|value| value.trim().parse().ok())
                .ok_or_else(|| reader.invalid("The chart point has no number (dc-zjsg)"))?;
        }
        let marker = point_marker(before, index);
        if e.name.is(C, "marker") && marker != point_marker(after, index) && let Some(marker) = marker {
            return patch_marker(xml, reader, at, marker, point_marker(after, index), patches).map(Some);
        }
        if e.name.is(C, "spPr") { painted(xml, reader, at, &paint(before, index), &paint(after, index), patches) } else { Ok(None) }
    })?;
    if explosion(before, Some(index)) != explosion(after, Some(index)) {
        let bytes = explosion(after, Some(index)).map(|percent| fresh_number("explosion", &percent.to_string())).unwrap_or_default();
        put(&found, close, "explosion", &["spPr", "pictureOptions", "extLst"], bytes, patches);
    }
    if point_marker(before, index).is_none() && let Some(marker) = point_marker(after, index) {
        put(&found, close, "marker", &["bubble3D", "explosion", "spPr", "pictureOptions", "extLst"], marker_xml(marker), patches);
    }
    let paint = paint(after, index);
    if paint != nothing && !found.iter().any(|(n, _)| n.is(C, "spPr")) {
        put(&found, close, "spPr", &["pictureOptions", "extLst"], paint_xml(&paint), patches);
    }
    Ok(end)
}

/// The changes to a series' own records that stand before its labels and are not in the file yet, or say one value.
pub(super) fn patch_series(
    kind: &str, found: &[(XmlName, Span)], close: usize, before: &ChartSeries, after: &ChartSeries, patches: &mut Vec<Patch>,
) {
    let after_it = |name: &str| {
        let at = SERIES_ORDER.iter().position(|known| *known == name).map_or(0, |at| at + 1);
        &SERIES_ORDER[at..]
    };
    if before.invert != after.invert {
        put(found, close, "invertIfNegative", after_it("invertIfNegative"), flag("invertIfNegative", after.invert), patches);
    }
    if before.marker.is_none() && let Some(marker) = &after.marker {
        put(found, close, "marker", after_it("marker"), marker_xml(marker), patches);
    }
    if explosion(before, None) != explosion(after, None) {
        let bytes = explosion(after, None).map(|percent| fresh_number("explosion", &percent.to_string())).unwrap_or_default();
        put(found, close, "explosion", after_it("explosion"), bytes, patches);
    }
    let held = own_points(before);
    let fresh: Vec<u8> = own_points(after).into_iter().filter(|index| !held.contains(index))
        .flat_map(|index| point_xml(kind, after, index)).collect();
    if !fresh.is_empty() {
        // After the points the file has.
        let at = found.iter().rfind(|(n, _)| n.is(C, "dPt")).map(|(_, span)| span.1).unwrap_or_else(|| {
            found.iter().find(|(n, _)| after_it("dPt").iter().any(|next| n.is(C, next))).map_or(close, |(_, span)| span.0)
        });
        patches.push(((at, at), fresh));
    }
}

/// `c:smooth`, which stands after the data.
pub(super) fn patch_smooth(found: &[(XmlName, Span)], close: usize, before: &ChartSeries, after: &ChartSeries, patches: &mut Vec<Patch>) {
    if before.smooth != after.smooth {
        put(found, close, "smooth", &["extLst"], flag("smooth", after.smooth), patches);
    }
}

/// The changes to a plot. `found` are its elements but its series, `open` is where its first one can stand, and `close`
/// where it ends.
pub(super) fn patch_plot(
    found: &[(XmlStr, Span)], open: usize, close: usize, before: &ChartPlot, after: &ChartPlot, patches: &mut Vec<Patch>,
) {
    let place = |name: &str| found.iter().find(|(n, _)| n == name).map(|(_, span)| *span);
    let mut put = |name: &str, at: usize, bytes: Vec<u8>| patches.push((place(name).unwrap_or((at, at)), bytes));
    let before_any = |names: &[&str]| found.iter().find(|(n, _)| names.iter().any(|name| n == name)).map_or(close, |(_, span)| span.0);
    if before.vary_colors != after.vary_colors {
        let head = ["barDir", "grouping", "ofPieType", "scatterStyle", "radarStyle", "wireframe"];
        let at = found.iter().filter(|(n, _)| head.iter().any(|name| n == name)).map(|(_, span)| span.1).max().unwrap_or(open);
        put("varyColors", at, flag("varyColors", after.vary_colors));
    }
    let bars = after.kind == "barChart";
    let gapped = |kind: &str| matches!(kind, "barChart" | "bar3DChart" | "ofPieChart");
    if gapped(&after.kind) && if gapped(&before.kind) { before.bar_gap != after.bar_gap } else { after.bar_gap != 150 } {
        put("gapWidth", before_any(&["overlap", "gapDepth", "shape", "splitType", "splitPos", "custSplit", "secondPieSize", "serLines", "axId", "extLst"]), fresh_number("gapWidth", &after.bar_gap.to_string()));
    }
    if bars && before.kind == after.kind && before.grouping == after.grouping && before.bar_overlap != after.bar_overlap {
        put("overlap", before_any(&["serLines", "axId", "extLst"]), fresh_number("overlap", &after.bar_overlap.to_string()));
    }
    if before.first_slice != after.first_slice {
        put("firstSliceAng", before_any(&["holeSize", "extLst"]), fresh_number("firstSliceAng", &after.first_slice.to_string()));
    }
    if before.kind == after.kind && before.hole != after.hole {
        put("holeSize", before_any(&["extLst"]), fresh_number("holeSize", &after.hole.to_string()));
    }
}
