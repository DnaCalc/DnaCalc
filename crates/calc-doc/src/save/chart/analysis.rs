//! What Add Chart Element adds to the marks (dc-sei2d): the trendlines and error bars of a series, and a plot's drop
//! lines, high-low lines and up/down bars. They are written as in charts Excel saved (the fixture chart-kinds.xlsx).

use super::looks::{children, put};
use super::{A, C, Patch, Reader, SaveRefusal, fresh_number};
use calc_doc_model::{ChartErrorBars, ChartPaint, ChartPlot, ChartSeries, ChartTrendline};

/// What follows a series' trendlines, and what follows its error bars (`CT_BarSer`, `CT_LineSer` and their like).
const AFTER_TRENDLINES: [&str; 9] = ["errBars", "cat", "val", "xVal", "yVal", "bubbleSize", "smooth", "shape", "extLst"];
/// A plot's records from its drop lines on, in the order of `CT_LineChart`; those of other plots stand in the same one.
const PLOT_ORDER: [&str; 7] = ["dropLines", "hiLowLines", "upDownBars", "marker", "smooth", "axId", "extLst"];

/// What follows the parts of a trendline that a change writes (`CT_Trendline`).
const TRENDLINE_ORDER: [&str; 12] = [
    "name", "spPr", "trendlineType", "order", "period", "forward", "backward", "intercept", "dispRSqr", "dispEq", "trendlineLbl",
    "extLst",
];

/// Where each trendline of the file is among those of the changed series, `None` for one taken away. With as many or
/// more lines each stays in its place, changed or not; of fewer, those left are the same as before.
fn trendline_places(before: &[ChartTrendline], after: &[ChartTrendline]) -> Option<Vec<Option<usize>>> {
    if after.len() >= before.len() {
        return Some((0..before.len()).map(Some).collect());
    }
    let mut left = 0;
    let places = before.iter().map(|line| {
        let same = after.get(left) == Some(line);
        left += usize::from(same);
        same.then(|| left - 1)
    }).collect();
    (left == after.len()).then_some(places)
}

/// Whether the change of a series' trendlines and error bars can be saved: trendlines change in place, are added after
/// those there or taken away, and error bars are replaced by plain ones.
pub(super) fn check_series(before: &ChartSeries, after: &ChartSeries) -> Result<(), &'static str> {
    let Some(places) = trendline_places(&before.trendlines, &after.trendlines) else {
        return Err("Changing and removing trendlines at once is not modelled (dc-zjsg)");
    };
    for (old, new) in before.trendlines.iter().zip(places).filter_map(|(old, place)| Some((old, &after.trendlines[place?]))) {
        if old != new && !valid_trendline(new) {
            return Err("This trendline is not supported (dc-zjsg)");
        }
        if old.colour != new.colour {
            return Err("Changing the color of a trendline is not modelled (dc-zjsg)");
        }
    }
    let added = after.trendlines.get(before.trendlines.len()..).unwrap_or_default();
    if added.iter().any(|line| !valid_trendline(line)) {
        return Err("This trendline is not supported (dc-zjsg)");
    }
    if before.error_bars != after.error_bars && after.error_bars.iter().any(|bars| !plain(bars)) {
        return Err("Changing these error bars is not modelled (dc-zjsg)");
    }
    Ok(())
}

fn number(text: &str) -> bool {
    text.parse::<f64>().is_ok_and(f64::is_finite)
}

fn valid_trendline(line: &ChartTrendline) -> bool {
    [&line.forward, &line.backward, &line.intercept].into_iter().flatten().all(|text| number(text))
        && match line.kind.as_str() {
            "linear" | "exp" | "log" | "power" => line.order.is_none() && line.period.is_none(),
            "poly" => line.order.is_some_and(|order| (2..=6).contains(&order)) && line.period.is_none(),
            "movingAvg" => line.period.is_some_and(|period| period >= 2) && line.order.is_none(),
            _ => false,
        }
}

fn plain(bars: &ChartErrorBars) -> bool {
    bars.plus.is_none()
        && bars.minus.is_none()
        && bars.paint == ChartPaint::default()
        && matches!(bars.direction.as_deref(), None | Some("x" | "y"))
        && matches!(bars.kind.as_deref(), Some("both" | "plus" | "minus"))
        && match bars.value_type.as_deref() {
            Some("stdErr") => bars.value.is_none(),
            Some("fixedVal" | "percentage" | "stdDev") => bars.value.as_deref().is_some_and(number),
            _ => false,
        }
}

fn trendline_xml(line: &ChartTrendline) -> Vec<u8> {
    let color = match line.colour.as_deref() {
        Some(rgb) if rgb.len() == 6 && rgb.bytes().all(|b| b.is_ascii_hexdigit()) => {
            format!("<a:solidFill><a:srgbClr val=\"{rgb}\"/></a:solidFill>")
        }
        Some(name) if name.bytes().all(|b| b.is_ascii_alphanumeric()) => {
            format!("<a:solidFill><a:schemeClr val=\"{name}\"/></a:solidFill>")
        }
        _ => String::new(),
    };
    let mut bytes = format!(
        "<c:trendline xmlns:c=\"{C}\"><c:spPr><a:ln xmlns:a=\"{A}\" w=\"19050\" cap=\"rnd\">{color}<a:prstDash val=\"sysDot\"/></a:ln></c:spPr>"
    )
    .into_bytes();
    for (name, value) in trendline_parts(line) {
        if let Some(value) = value {
            bytes.extend(fresh_number(name, &value));
        }
    }
    bytes.extend(b"</c:trendline>");
    bytes
}

/// What a trendline says, in the order its records stand.
fn trendline_parts(line: &ChartTrendline) -> [(&'static str, Option<String>); 8] {
    let flag = |on: bool| Some(if on { "1" } else { "0" }.to_owned());
    [
        ("trendlineType", Some(line.kind.clone())),
        ("order", line.order.map(|order| order.to_string())),
        ("period", line.period.map(|period| period.to_string())),
        ("forward", line.forward.clone()),
        ("backward", line.backward.clone()),
        ("intercept", line.intercept.clone()),
        ("dispRSqr", flag(line.shows_r_squared)),
        ("dispEq", flag(line.shows_equation)),
    ]
}

/// The changes to the `place`th `c:trendline` of a series, whose start tag was read; where it ends.
pub(super) fn patch_trendline(
    reader: &mut Reader<'_>, start: usize, place: usize, before: &ChartSeries, after: &ChartSeries, patches: &mut Vec<Patch>,
) -> Result<usize, SaveRefusal> {
    let (found, (close, end)) = children(reader, |_, _, _| Ok(None))?;
    let to = trendline_places(&before.trendlines, &after.trendlines).and_then(|places| places.get(place).copied()).flatten();
    let (Some(old), Some(new)) = (before.trendlines.get(place), to.map(|to| &after.trendlines[to])) else {
        patches.push(((start, end), Vec::new()));
        return Ok(end);
    };
    for ((name, old), (_, new)) in trendline_parts(old).into_iter().zip(trendline_parts(new)) {
        if old != new {
            let next = TRENDLINE_ORDER.iter().position(|known| *known == name).map_or(0, |at| at + 1);
            put(&found, close, name, &TRENDLINE_ORDER[next..], new.map(|new| fresh_number(name, &new)).unwrap_or_default(), patches);
        }
    }
    if old != new && !new.shows_equation && !new.shows_r_squared {
        put(&found, close, "trendlineLbl", &["extLst"], Vec::new(), patches);
    }
    Ok(end)
}

fn error_bars_xml(bars: &ChartErrorBars) -> Vec<u8> {
    let mut bytes = format!("<c:errBars xmlns:c=\"{C}\">").into_bytes();
    for (name, value) in [
        ("errDir", bars.direction.as_deref()),
        ("errBarType", bars.kind.as_deref()),
        ("errValType", bars.value_type.as_deref()),
        ("noEndCap", Some(if bars.end_cap { "0" } else { "1" })),
        ("val", bars.value.as_deref()),
    ] {
        if let Some(value) = value {
            bytes.extend(fresh_number(name, value));
        }
    }
    bytes.extend(b"</c:errBars>");
    bytes
}

/// The trendlines and error bars of a series that is written anew. They stand after its labels.
pub(super) fn fresh_series(series: &ChartSeries) -> Vec<u8> {
    let trendlines = series.trendlines.iter().flat_map(trendline_xml);
    trendlines.chain(series.error_bars.iter().filter(|bars| plain(bars)).flat_map(error_bars_xml)).collect()
}

/// The changes to the trendlines and error bars of a series in a file. `children` are its elements, and `close` is where
/// it ends.
pub(super) fn patch_series(
    children: &[(crate::xml::XmlName, (usize, usize))],
    close: usize,
    before: &ChartSeries,
    after: &ChartSeries,
    patches: &mut Vec<Patch>,
) {
    let mut put = |name: &str, following: &[&str], clear: bool, bytes: Vec<u8>| {
        if clear {
            patches.extend(children.iter().filter(|(n, _)| n.is(C, name)).map(|(_, span)| (*span, Vec::new())));
        }
        if !bytes.is_empty() {
            let at = children.iter().find(|(n, _)| following.iter().any(|next| n.is(C, next))).map_or(close, |(_, span)| span.0);
            patches.push(((at, at), bytes));
        }
    };
    if before.trendlines != after.trendlines {
        let added = after.trendlines.iter().skip(before.trendlines.len()).flat_map(trendline_xml).collect();
        put("trendline", &AFTER_TRENDLINES, false, added);
    }
    if before.error_bars != after.error_bars {
        put("errBars", &AFTER_TRENDLINES[1..], true, after.error_bars.iter().flat_map(error_bars_xml).collect());
    }
}

/// A plot's drop lines, high-low lines and up/down bars: their records, and whether it has each.
fn plot_lines(plot: &ChartPlot) -> [(&'static str, bool, Vec<u8>); 3] {
    let lines = |name: &str, paint: &ChartPaint| super::create::lines(name, None, paint, &format!(" xmlns:c=\"{C}\""));
    [
        ("dropLines", plot.drop_lines, lines("dropLines", &plot.drop_paint)),
        ("hiLowLines", plot.high_low_lines, lines("hiLowLines", &plot.high_low_paint)),
        (
            "upDownBars",
            plot.up_down_bars,
            format!("<c:upDownBars xmlns:c=\"{C}\"><c:gapWidth val=\"150\"/><c:upBars/><c:downBars/></c:upDownBars>").into_bytes(),
        ),
    ]
}

/// Those of a plot that is written anew. They stand after its labels.
pub(super) fn fresh_plot(plot: &ChartPlot) -> Vec<u8> {
    plot_lines(plot).into_iter().filter(|(_, shown, _)| *shown).flat_map(|(.., bytes)| bytes).collect()
}

/// The changes to those of a plot in a file. `children` are its elements after the series, and `close` is where it ends.
pub(super) fn patch_plot(
    children: &[(crate::xml::XmlStr, (usize, usize))],
    close: usize,
    before: &ChartPlot,
    after: &ChartPlot,
    patches: &mut Vec<Patch>,
) {
    let rank = |name: &str| PLOT_ORDER.iter().position(|known| *known == name);
    for ((name, had, _), (_, has, bytes)) in plot_lines(before).into_iter().zip(plot_lines(after)) {
        if had && !has {
            patches.extend(children.iter().filter(|(child, _)| child == name).map(|(_, span)| (*span, Vec::new())));
        } else if has && !had {
            let at = children.iter().find(|(child, _)| rank(child) > rank(name)).map_or(close, |(_, span)| span.0);
            patches.push(((at, at), bytes));
        }
    }
}
