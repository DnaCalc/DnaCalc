//! Authored charts drawn as SVG (dc-6yw): calc-host's [`ChartView`] (its series as the workbook
//! holds them now) laid out in the chart's frame as Excel's default style lays it out: the title
//! at the top, the legend at the right, a value axis from a rounded range with gridlines, and the
//! plot's marks — clustered or stacked columns and bars, lines, areas, pie and doughnut slices,
//! scatter markers. A kind not drawn here says so in its frame.
//!
//! Every mark carries `data-series`, `data-point` and `data-value`, so what a chart shows can be
//! read off the page. Text from the workbook (titles, names, labels) is escaped.

use calc_host::chart::text_of;
use calc_host::{ChartKind, ChartView, PlotView};
use std::fmt::Write;

const AXIS: &str = "#595959";
/// Text a file gives no colour: black, 10 points and an 18 point title that is not bold
/// (Excel 16.0 pictures of 2026-12-22, dc-a5pyx).
const TEXT: &str = "#000000";
const GRID: &str = "#d9d9d9";

/// `text` with XML's special characters escaped.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// General numeric labels retain fractional bounds and units without binary arithmetic tails.
fn label(value: f64, step: f64) -> String {
    let _ = step;
    calc_func::general_format(
        &calc_host::FormatProfile::for_culture("en-US").expect("en-US format profile"),
        value,
    )
}

/// What the labels of an axis count in, and how Excel calls it.
fn display_unit(axis: Option<&calc_host::chart::ChartAxis>) -> Option<(f64, String)> {
    const UNITS: [(&str, f64, &str); 9] = [
        ("hundreds", 1e2, "Hundreds"),
        ("thousands", 1e3, "Thousands"),
        ("tenThousands", 1e4, "x 10000"),
        ("hundredThousands", 1e5, "x 100000"),
        ("millions", 1e6, "Millions"),
        ("tenMillions", 1e7, "x 10000000"),
        ("hundredMillions", 1e8, "x 100000000"),
        ("billions", 1e9, "Billions"),
        ("trillions", 1e12, "Trillions"),
    ];
    let unit = axis?.display_unit.as_deref()?.trim();
    if let Some((_, value, name)) = UNITS.iter().find(|(known, ..)| *known == unit) {
        return Some((*value, (*name).to_owned()));
    }
    unit.parse::<f64>().ok().filter(|value| value.is_finite() && *value > 0.).map(|value| (value, format!("x {value}")))
}

/// Format a numeric tick with an explicit workbook axis format when supported.
fn axis_label(chart: &ChartView, axis_id: u32, value: f64, step: f64) -> String {
    let unit = display_unit(chart.axes.iter().find(|axis| axis.id == axis_id)).map_or(1., |(unit, _)| unit);
    let (value, step) = (value / unit, step / unit);
    let format = chart.axes.iter().find(|axis| axis.id == axis_id).and_then(|axis| axis.number_format.as_deref())
        .or_else(|| chart.linked_formats.get(&axis_id).map(String::as_str));
    format.and_then(|code| calc_func::cell_text(&chart.format_profile, chart.date_system,
        &calc_value::CalcValue::number(value), code).ok())
        .unwrap_or_else(|| {
            if chart.plots.iter().any(|plot| plot.percent && plot.axis_ids.contains(&axis_id)) {
                format!("{}%", (value * 100.).round())
            } else {
                label(value, step)
            }
        })
}
/// A bar's width and how far the next series' bar starts after it, for `count` bars side by side in `band`: the gap
/// and the overlap are shares of a bar.
fn bar_widths(plot: &PlotView, band: f64, count: usize) -> (f64, f64) {
    let step = 1. - plot.bar_overlap;
    let width = band / (1. + (count.max(1) - 1) as f64 * step + plot.bar_gap);
    (width, width * step)
}

/// Whether each point has its own color: a plot of one series, alone in its chart, that states no color. `shown` is the
/// number of series that are the chart's own.
fn varied(chart: &ChartView, plot: &PlotView, shown: Option<usize>) -> bool {
    plot.vary_colors
        && chart.plots.len() == 1
        && shown.unwrap_or(plot.series.len()) == 1
        && !plot.series[0].explicit_color
        && matches!(
            plot.kind,
            ChartKind::Column | ChartKind::Bar | ChartKind::Line | ChartKind::Scatter | ChartKind::Bubble
        )
}
/// The color of a point: its series', or its own where the points vary.
fn point_color(chart: &ChartView, series: &calc_host::chart::SeriesView, point: usize, varied: bool) -> String {
    if varied {
        calc_host::chart::automatic_colour(&chart.palette, point, series.values.len())
    } else {
        series.color.clone()
    }
}

/// A validated explicit gridline RGB, or the chart's default.
fn gridline_color(chart: &ChartView, axis_id: u32) -> String {
    chart.axes.iter().find(|axis| axis.id == axis_id)
        .and_then(|axis| axis.major_gridline_color.as_deref().or(axis.major_gridlines.as_ref()?.line.as_deref()))
        .filter(|color| color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|color| format!("#{color}"))
        .unwrap_or_else(|| format!("#{}", chart.defaults.grid))
}

/// An axis over `low..=high`: steps of 1, 2 or 5 times a power of ten, at most about eight over
/// the values, from zero when the values allow it, and a twentieth of the range of room past the
/// highest value (as Excel's 0 to 45 for values up to 40). Category plots' value axes use
/// `calc_host::chart::fitted_axis` instead, fitted to the chart's height as Excel is (dc-zjsg.13).
#[cfg(test)]
pub use calc_host::chart::axis;

/// The look of an up or down bar: its own, over a thin gray outline.
fn up_down_edge(paint: &calc_host::chart::PaintView) -> calc_host::chart::PaintView {
    calc_host::chart::PaintView {
        line: Some(paint.line.clone().unwrap_or_else(|| AXIS[1..].into())),
        width: paint.width.or(paint.line.is_none().then_some(0.75)),
        ..paint.clone()
    }
}

fn font_pixels(chart: &ChartView) -> f64 {
    chart
        .text_style
        .size
        .filter(|n| (100..=40900).contains(n))
        .map_or(10. * 96. / 72., |n| f64::from(n) / 100. * 96. / 72.)
}
/// The pixels of one element's text: its own size, or the chart's.
fn element_pixels(chart: &ChartView, target: &str) -> f64 {
    chart
        .element_text
        .get(target)
        .and_then(|style| style.size)
        .filter(|n| (100..=40900).contains(n))
        .map_or_else(|| font_pixels(chart), |n| f64::from(n) / 100. * 96. / 72.)
}
/// How much larger than 11 pixels an axis's labels are: the layout's distances are for 11.
/// Whether an axis is drawn. The scale and the gridlines of a deleted axis stay.
fn axis_drawn(chart: &ChartView, id: u32) -> bool {
    !chart.axes.iter().any(|axis| axis.id == id && axis.deleted)
}
/// Whether an axis shows its numbers or names.
fn axis_named(chart: &ChartView, id: u32) -> bool {
    !chart.axes.iter().any(|axis| axis.id == id && (axis.deleted || axis.tick_labels_hidden))
}
/// The width of a gridline or an axis line. A thin one is drawn sharp, one pixel wide, as Excel does.
fn thickness(width: f64) -> String {
    if (width - 1.).abs() < 0.01 {
        String::new()
    } else if width < 1.5 {
        " shape-rendering=\"crispEdges\"".to_owned()
    } else {
        format!(" stroke-width=\"{width:.2}\"")
    }
}
/// How far an axis' tick marks reach out of the plot, in pixels.
fn tick_length(chart: &ChartView, id: u32) -> f64 {
    let Some(axis) = chart.axes.iter().find(|axis| axis.id == id) else { return 0. };
    let out = |tick: &Option<String>| matches!(tick.as_deref(), Some("out" | "cross"));
    if out(&axis.major_tick) { 4. } else if out(&axis.minor_tick) { 3. } else { 0. }
}
/// Whether an axis' labels stand at the far end of the other axis: above the plot, or right of it. `beside` says it of
/// labels that stand beside their axis.
fn labels_far(chart: &ChartView, id: u32, beside: bool) -> bool {
    match chart.axes.iter().find(|axis| axis.id == id).and_then(|axis| axis.labels_at.as_deref()) {
        Some("high") => true,
        Some("low") => false,
        _ => beside || chart.axes.iter().any(|axis| axis.id == id && axis.kind != "valAx" && stands_at_maximum(axis)),
    }
}
/// How far the text of an element is turned, in degrees clockwise, where it says so.
fn turned(chart: &ChartView, target: &str) -> Option<f64> {
    chart.element_turn.get(target).map(|turn| f64::from(*turn) / 60_000.).filter(|turn| turn.abs() <= 90.)
}
/// The fill and the outline behind an element, turned with its text around its middle.
fn behind(svg: &mut String, chart: &ChartView, target: &str, (x, y): (f64, f64), (width, height): (f64, f64), turn: f64) {
    let Some(paint) = chart.element_paint.get(target) else { return };
    let fill = match (&paint.gradient, &paint.fill) {
        _ if paint.no_fill => None,
        (Some(gradient), _) => Some(gradient_fill(gradient)),
        (None, fill) => fill.as_ref().map(|fill| format!("#{fill}")),
    };
    let line = paint.line.as_ref().filter(|_| !paint.no_line);
    if fill.is_none() && line.is_none() && paint.shadow.is_none() {
        return;
    }
    let turn = if turn == 0. { String::new() } else { format!(" transform=\"rotate({turn:.1} {:.1} {:.1})\"", x + width / 2., y + height / 2.) };
    box_shadow(svg, paint.shadow.as_ref(), (x, y), (width, height), &turn);
    if fill.is_none() && line.is_none() {
        return;
    }
    let line_width = paint.width.unwrap_or(1.);
    let _ = write!(
        svg,
        "<rect data-dnacalc=\"chart-element-paint\" data-element=\"{target}\" x=\"{x:.1}\" y=\"{y:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{line_width:.2}\"{}{turn}/>",
        fill.as_deref().unwrap_or("none"),
        line.map_or_else(|| "none".to_owned(), |line| format!("#{line}")),
        dashes(paint.dash.as_deref(), line_width)
    );
}
fn stands_at_maximum(axis: &calc_host::chart::ChartAxis) -> bool {
    axis.crosses_at.is_none() && axis.crosses.as_deref() == Some("max")
}
/// The value of the axis `across` where the axis `id` stands: the one it states, else zero or the nearest value to it.
fn crossing(chart: &ChartView, id: u32, across: &calc_host::chart::ChartScale) -> f64 {
    let axis = chart.axes.iter().find(|axis| axis.id == id);
    let stated = axis.and_then(|axis| axis.crosses_at.as_deref()?.trim().parse::<f64>().ok()).filter(|at| at.is_finite());
    match (stated, axis.and_then(|axis| axis.crosses.as_deref())) {
        (Some(at), _) => at.clamp(across.minimum, across.maximum),
        (None, Some("max")) => across.maximum,
        (None, Some("min")) => across.minimum,
        _ if across.log_base.is_some() => across.minimum,
        _ => 0f64.clamp(across.minimum, across.maximum),
    }
}
/// Whether the names of a category axis, or the numbers of a scatter's X axis, stand inside the plot: beside the axis
/// where it crosses, with values below it.
fn labels_inside(chart: &ChartView, id: u32, across: &calc_host::chart::ChartScale) -> bool {
    !across.reversed
        && across.minimum < crossing(chart, id, across)
        && !chart.axes.iter().any(|axis| axis.id == id && stands_at_maximum(axis))
        && chart.axes.iter().any(|axis| axis.id == id && axis.labels_at.is_none())
}
/// The line of an axis from `from` to `to` with a tick mark at each of `ticks`, and a shorter one at each of the minor
/// places. `outward` is 1 where out of the plot is down or to the right, -1 where it is up or to the left.
fn axis_svg(svg: &mut String, chart: &ChartView, id: u32, from: (f64, f64), to: (f64, f64), [ticks, minor]: [&[f64]; 2], outward: f64) {
    let Some(axis) = chart.axes.iter().find(|axis| axis.id == id) else { return };
    if axis.deleted || axis.line_hidden || axis.paint.no_line {
        return;
    }
    let color = axis.line_color.as_deref()
        .filter(|color| color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or(&chart.defaults.axis);
    let width = axis.paint.width.map_or(chart.defaults.grid_width, |emu| f64::from(emu) / 9525.);
    let thickness = thickness(width);
    let _ = write!(
        svg,
        "<line data-dnacalc=\"chart-axis-line\" data-axis=\"{id}\" x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#{color}\"{thickness}{}/>",
        from.0, from.1, to.0, to.1, dashes(axis.paint.dash.as_deref(), width)
    );
    let along = from.1 == to.1;
    let mut d = String::new();
    for (style, length, places) in [(&axis.minor_tick, 3., minor), (&axis.major_tick, 4., ticks)] {
        let (inside, outside) = match style.as_deref() {
            Some("out") => (0., length),
            Some("in") => (length, 0.),
            Some("cross") => (length, length),
            _ => continue,
        };
        for at in places {
            let _ = if along {
                write!(d, "M{at:.1} {:.1}V{:.1}", from.1 - inside * outward, from.1 + outside * outward)
            } else {
                write!(d, "M{:.1} {at:.1}H{:.1}", from.0 - inside * outward, from.0 + outside * outward)
            };
        }
    }
    if !d.is_empty() {
        let _ = write!(svg, "<path data-dnacalc=\"chart-axis-ticks\" data-axis=\"{id}\" d=\"{d}\" stroke=\"#{color}\"{thickness}/>");
    }
}
/// The dash pattern of an `a:prstDash` for a line of this width.
fn dashes(dash: Option<&str>, width: f64) -> String {
    let parts: &[f64] = match dash {
        Some("sysDot") => &[1., 1.],
        Some("sysDash") => &[3., 1.],
        Some("dot") => &[1., 3.],
        Some("dash") => &[4., 3.],
        Some("lgDash") => &[8., 3.],
        Some("dashDot") => &[4., 3., 1., 3.],
        Some("lgDashDot") => &[8., 3., 1., 3.],
        Some("lgDashDotDot") => &[8., 3., 1., 3., 1., 3.],
        Some("sysDashDot") => &[3., 1., 1., 1.],
        Some("sysDashDotDot") => &[3., 1., 1., 1., 1., 1.],
        _ => return String::new(),
    };
    let parts = parts.iter().map(|part| format!("{:.1}", part * width.max(1.))).collect::<Vec<_>>();
    format!(" stroke-dasharray=\"{}\"", parts.join(" "))
}
/// The gridlines of an axis: the stroke of its major lines, or its minor ones. `None` where it has none.
fn gridline_stroke(chart: &ChartView, id: u32, minor: bool) -> Option<String> {
    let axis = chart.axes.iter().find(|axis| axis.id == id)?;
    let lines = if minor { axis.minor_gridlines.as_ref() } else { axis.major_gridlines.as_ref() };
    // A color set in this session has no gridline element of its own yet.
    if lines.is_none() && (minor || axis.major_gridline_color.is_none()) {
        return None;
    }
    let paint = lines.cloned().unwrap_or_default();
    if paint.no_line {
        return None;
    }
    let color = if minor {
        format!("#{}", paint.line.as_ref().unwrap_or(&chart.defaults.minor_grid))
    } else if axis.major_gridline_color.is_some() {
        gridline_color(chart, id)
    } else {
        format!("#{}", paint.line.as_ref().unwrap_or(&chart.defaults.grid))
    };
    let width = paint.width.map_or(chart.defaults.grid_width, |emu| f64::from(emu) / 9525.);
    let thickness = thickness(width);
    Some(format!("stroke=\"{color}\"{thickness}{}", dashes(paint.dash.as_deref(), width)))
}
/// The strokes of high-low and drop lines: black and three quarters of a point wide, unless the file states them.
fn plot_line(paint: &calc_host::chart::PaintView) -> String {
    if paint.no_line {
        return "stroke=\"none\"".into();
    }
    let width = paint.width.unwrap_or(1.);
    format!("stroke=\"#{}\" stroke-width=\"{width}\"{}", paint.line.as_deref().unwrap_or("000000"), dashes(paint.dash.as_deref(), width)) + &shadow_look(paint.shadow.as_ref())
}
/// The minor values between the major ones of a linear scale: the axis' own unit, or a fifth of the major one.
fn minor_ticks(chart: &ChartView, id: u32, scale: &calc_host::chart::ChartScale) -> Vec<f64> {
    let axis = chart.axes.iter().find(|axis| axis.id == id);
    if axis.is_none_or(|axis| axis.log_base.is_some()) {
        return Vec::new();
    }
    let unit = axis.and_then(|axis| axis.minor_unit.as_deref()?.trim().parse::<f64>().ok())
        .filter(|unit| unit.is_finite() && *unit > 0.).unwrap_or(scale.step / 5.);
    let count = (scale.maximum - scale.minimum) / unit;
    if !(1.0..=1000.).contains(&count) {
        return Vec::new();
    }
    (1..count.ceil() as usize).map(|k| scale.minimum + k as f64 * unit)
        .filter(|v| {
            let place = (v - scale.minimum) / scale.step;
            (place - place.round()).abs() > 1e-6
        })
        .collect()
}
/// `fill` and `stroke` of a bar, slice or area in `color` unless its paint says otherwise.
/// What stands for a gradient until [`with_gradients`] defines it.
const GRADIENT: &str = "gradient:";
/// A gradient as the text [`with_gradients`] reads: its angle or `from` and where it begins, then each stop's place and color.
fn gradient_fill(gradient: &calc_host::chart::GradientView) -> String {
    let mut text = GRADIENT.to_owned();
    match gradient.angle {
        _ if gradient.pattern.is_some() => {
            let _ = write!(text, "={}", gradient.pattern.as_deref().unwrap_or_default());
        }
        Some(angle) => { let _ = write!(text, "{angle}"); }
        None => { let _ = write!(text, "from {} {}", gradient.focus.0, gradient.focus.1); }
    }
    for (at, color) in &gradient.stops {
        let _ = write!(text, ";{at},{color}");
    }
    text
}
/// Defines each gradient the markup names, once.
fn with_gradients(svg: String) -> String {
    let named = format!("\"{GRADIENT}");
    let mut parts = svg.split(&named);
    let mut drawn = parts.next().unwrap_or_default().to_owned();
    let mut known: Vec<&str> = Vec::new();
    for part in parts {
        let (gradient, rest) = part.split_once('"').unwrap_or((part, ""));
        let at = known.iter().position(|one| *one == gradient).unwrap_or_else(|| {
            known.push(gradient);
            known.len() - 1
        });
        let _ = write!(drawn, "\"url(#gradient-{at})\"{rest}");
    }
    let mut defs = String::new();
    for (at, gradient) in known.iter().enumerate() {
        let mut parts = gradient.split(';');
        let first = parts.next().unwrap_or_default();
        if let Some(preset) = first.strip_prefix('=') {
            // Eight by eight points of a pattern, as it shows on a screen.
            let mut colors = parts.filter_map(|stop| stop.split_once(','));
            let (lines, ground) = (colors.next().map_or("000000", |(_, color)| color), colors.next().map_or("FFFFFF", |(_, color)| color));
            let _ = write!(defs, "<pattern id=\"gradient-{at}\" width=\"8\" height=\"8\" patternUnits=\"userSpaceOnUse\"><rect width=\"8\" height=\"8\" fill=\"#{ground}\"/><path fill=\"#{lines}\" d=\"");
            for (y, row) in calc_skin::pattern_cells(preset).into_iter().enumerate() {
                for x in (0..8).filter(|x| row & 0x80 >> x != 0) {
                    let _ = write!(defs, "M{x} {y}h1v1h-1z");
                }
            }
            defs.push_str("\"/></pattern>");
            continue;
        }
        // It runs over the box of what it fills, from edge to edge in its direction.
        let kind = match first.parse::<f64>() {
            Ok(angle) => {
                let (y, x) = angle.to_radians().sin_cos();
                let half = (x.abs() + y.abs()) / 2.;
                let _ = write!(defs, "<linearGradient id=\"gradient-{at}\" x1=\"{:.4}\" y1=\"{:.4}\" x2=\"{:.4}\" y2=\"{:.4}\">",
                    0.5 - x * half, 0.5 - y * half, 0.5 + x * half, 0.5 + y * half);
                "linearGradient"
            }
            Err(_) => {
                let mut focus = first.split(' ').skip(1).map(|place| place.parse::<f64>().unwrap_or(0.5));
                let (x, y) = (focus.next().unwrap_or(0.5), focus.next().unwrap_or(0.5));
                // It reaches the corner that is farthest away.
                let reach = x.max(1. - x).hypot(y.max(1. - y));
                let _ = write!(defs, "<radialGradient id=\"gradient-{at}\" cx=\"{x}\" cy=\"{y}\" r=\"{reach:.4}\">");
                "radialGradient"
            }
        };
        for (place, color) in parts.filter_map(|stop| stop.split_once(',')) {
            let (color, clear) = color.split_once('/').map_or((color, String::new()), |(color, part)| (color, format!(" stop-opacity=\"{part}\"")));
            let _ = write!(defs, "<stop offset=\"{place}\" stop-color=\"#{color}\"{clear}/>");
        }
        let _ = write!(defs, "</{kind}>");
    }
    if !defs.is_empty() && let Some(start) = drawn.find('>') {
        drawn.insert_str(start + 1, &format!("<defs>{defs}</defs>"));
    }
    drawn
}
fn filled(paint: &calc_host::chart::PaintView, own: Option<&calc_host::chart::PaintView>, color: &str) -> String {
    let fill = match own {
        Some(own) if own.no_fill => "none".to_owned(),
        Some(calc_host::chart::PaintView { gradient: Some(gradient), .. }) => gradient_fill(gradient),
        Some(calc_host::chart::PaintView { fill: Some(fill), .. }) => format!("#{fill}"),
        _ if paint.no_fill => "none".to_owned(),
        _ => paint.gradient.as_ref().map_or_else(|| format!("#{color}"), gradient_fill),
    };
    let opacity = match own {
        Some(own) if own.fill.is_some() || own.gradient.is_some() => own.opacity,
        _ => paint.opacity,
    };
    let opacity = opacity.filter(|opacity| *opacity < 1. && fill.starts_with('#')).map(|opacity| format!(" fill-opacity=\"{opacity}\"")).unwrap_or_default();
    let edge = own.filter(|own| own.line.is_some() || own.no_line).unwrap_or(paint);
    let stroke = match &edge.line {
        Some(line) if !edge.no_line => {
            let width = edge.width.unwrap_or(1.);
            format!(" stroke=\"#{line}\" stroke-width=\"{width:.2}\"{}", dashes(edge.dash.as_deref(), width))
        }
        _ => String::new(),
    };
    let shadow = shadow_look(own.and_then(|own| own.shadow.as_ref()).or(paint.shadow.as_ref()));
    format!("fill=\"{fill}\"{opacity}{stroke}{shadow}")
}
/// What stands for a shadow until [`with_shadows`] defines it: of a mark, and of a box.
const SHADOW: &str = "shadow:";
const BOX_SHADOW: &str = "box-shadow:";
/// Where the shadows of the marks that follow are drawn, beneath all of them (Excel 16.0.20729's pictures of 27 December).
const SHADOWS: &str = "<g data-dnacalc=\"chart-shadows\"/>";
fn shadow_words(shadow: &calc_host::chart::ShadowView) -> String {
    format!("{:.2},{:.2},{:.2},{},{:.3}", shadow.offset.0, shadow.offset.1, shadow.blur, shadow.color, shadow.opacity)
}
/// The attribute that gives a mark its shadow; empty for none.
fn shadow_look(shadow: Option<&calc_host::chart::ShadowView>) -> String {
    shadow.map_or_else(String::new, |shadow| format!(" filter=\"{SHADOW}{}\"", shadow_words(shadow)))
}
/// The shadow of a box, drawn around it alone: what is behind a box without a fill shows no shadow (the same pictures).
fn box_shadow(svg: &mut String, shadow: Option<&calc_host::chart::ShadowView>, (x, y): (f64, f64), (width, height): (f64, f64), turn: &str) {
    if let Some(shadow) = shadow {
        let _ = write!(
            svg,
            "<rect data-dnacalc=\"chart-shadow\" x=\"{x:.1}\" y=\"{y:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" fill=\"#000000\" filter=\"{BOX_SHADOW}{}\"{turn}/>",
            shadow_words(shadow)
        );
    }
}
/// The markup with its shadows: each mark that has one is drawn once more beneath all marks, as its shadow alone, and
/// what the shadows look like is defined once.
///
/// The region of a filter is said in numbers for the whole chart, of `width` by `height`: a percentage would be of the
/// plot area, which is a drawing of its own.
fn with_shadows(svg: String, width: f64, height: f64) -> String {
    if !svg.contains(SHADOW) {
        return svg.replace(SHADOWS, "");
    }
    let mut known: Vec<String> = Vec::new();
    let mut place_of = |words: &str| {
        known.iter().position(|one| one == words).unwrap_or_else(|| {
            known.push(words.to_owned());
            known.len() - 1
        })
    };
    let mark = format!(" filter=\"{SHADOW}");
    let mut parts = svg.split(SHADOWS).enumerate();
    let mut drawn = String::with_capacity(svg.len() * 2);
    for (at, part) in svg.split(SHADOWS).enumerate() {
        // What comes before the first place for shadows has none of its marks.
        let (mut shadows, mut marks) = (String::new(), String::with_capacity(part.len()));
        let mut rest = part;
        while let Some(found) = rest.find(&mark) {
            let words = &rest[found + mark.len()..];
            let (Some(start), Some(quote)) = (rest[..found].rfind('<'), words.find('"')) else { break };
            let after = &words[quote + 1..];
            marks.push_str(&rest[..found]);
            if at > 0 {
                let _ = write!(shadows, "{}", without_data(&rest[start..found]));
                let _ = write!(shadows, " filter=\"url(#shadow-{})\"", place_of(&words[..quote]));
                let tail = &after[..after.find('>').unwrap_or(after.len())];
                shadows.push_str(&without_data(tail.trim_end_matches('/')));
                shadows.push_str("/>");
            }
            rest = after;
        }
        marks.push_str(rest);
        if !shadows.is_empty() {
            let _ = write!(drawn, "<g data-dnacalc=\"chart-shadows\">{shadows}</g>");
        }
        drawn.push_str(&marks);
    }
    let named = format!("\"{BOX_SHADOW}");
    let mut boxes = drawn.split(&named);
    let mut whole = boxes.next().unwrap_or_default().to_owned();
    for part in boxes {
        let (words, rest) = part.split_once('"').unwrap_or((part, ""));
        let _ = write!(whole, "\"url(#shadow-{})\"{rest}", place_of(&format!("{BOX_SHADOW}{words}")));
    }
    let mut defs = String::new();
    for (at, words) in known.iter().enumerate() {
        let around = words.strip_prefix(BOX_SHADOW);
        let mut words = around.unwrap_or(words).split(',');
        let mut next = || words.next().unwrap_or("0");
        let (across, down, blur, color, opacity) = (next(), next(), next().parse::<f64>().unwrap_or(0.), next(), next());
        let _ = write!(
            defs,
            "<filter id=\"shadow-{at}\" filterUnits=\"userSpaceOnUse\" x=\"{:.0}\" y=\"{:.0}\" width=\"{:.0}\" height=\"{:.0}\" color-interpolation-filters=\"sRGB\"><feGaussianBlur in=\"SourceAlpha\" stdDeviation=\"{:.2}\"/><feOffset dx=\"{across}\" dy=\"{down}\" result=\"cast\"/><feFlood flood-color=\"#{color}\" flood-opacity=\"{opacity}\"/><feComposite in2=\"cast\" operator=\"in\"/>{}</filter>",
            -width / 2., -height / 2., width * 2., height * 2.,
            // The shadow fades out at Excel's blur radius (measured in its pictures of 27 December).
            blur / 3.,
            if around.is_some() { "<feComposite in2=\"SourceAlpha\" operator=\"out\"/>" } else { "" }
        );
    }
    if let Some(start) = whole.find('>') {
        whole.insert_str(start + 1, &format!("<defs>{defs}</defs>"));
    }
    whole
}
/// A part of a tag without the attributes that say what it stands for.
fn without_data(tag: &str) -> String {
    let mut words = tag.split(" data-");
    let mut kept = words.next().unwrap_or_default().to_owned();
    for word in words {
        // The attribute ends at its second quotation mark.
        kept.push_str(word.splitn(3, '"').nth(2).unwrap_or_default());
    }
    kept
}
/// The paint of a column or bar below zero, where the series gives it one.
fn negative_paint(series: &calc_host::chart::SeriesView, point: usize) -> Option<&calc_host::chart::PaintView> {
    series.negative.as_ref().filter(|_| series.values.get(point).copied().flatten().is_some_and(|value| value < 0.))
}
/// The paint a point has by itself.
fn point_paint(series: &calc_host::chart::SeriesView, point: usize) -> Option<&calc_host::chart::PaintView> {
    series.points.iter().find(|(at, _)| *at == point).map(|(_, paint)| paint)
}
/// A series' line through its points, or the curve Excel draws where it is smoothed; a `None` breaks it.
fn series_line(points: &[Option<(f64, f64)>], smooth: bool) -> String {
    series_steps(points, smooth).into_iter().map(|(_, step)| step).collect()
}
/// [`series_line`] point by point: the index of each and what it adds to the path.
fn series_steps(points: &[Option<(f64, f64)>], smooth: bool) -> Vec<(usize, String)> {
    let mut steps = Vec::new();
    let mut start = 0;
    for run in points.split(|point| point.is_none()) {
        let first = start;
        start += run.len() + 1;
        let run: Vec<(f64, f64)> = run.iter().flatten().copied().collect();
        for (k, &(x, y)) in run.iter().enumerate() {
            let mut d = String::new();
            if k == 0 {
                let _ = write!(d, "M{x:.1} {y:.1} ");
            } else if smooth && run.len() > 2 {
                // A curve through the points whose direction at each one is that of its neighbors.
                let (before, from) = (run[k.saturating_sub(2)], run[k - 1]);
                let after = run[(k + 1).min(run.len() - 1)];
                let _ = write!(
                    d,
                    "C{:.1} {:.1} {:.1} {:.1} {x:.1} {y:.1} ",
                    from.0 + (x - before.0) / 6.,
                    from.1 + (y - before.1) / 6.,
                    x - (after.0 - from.0) / 6.,
                    y - (after.1 - from.1) / 6.
                );
            } else {
                let _ = write!(d, "L{x:.1} {y:.1} ");
            }
            steps.push((first + k, d));
        }
    }
    steps
}
/// A series' line; where its points vary, each part of it has the color of the point it leads to.
fn line_svg(
    chart: &ChartView,
    series: &calc_host::chart::SeriesView,
    points: &[Option<(f64, f64)>],
    varied: bool,
    attributes: &str,
) -> String {
    let mut svg = String::new();
    // The points that the line passes or breaks at, without those it goes straight past.
    let at: Vec<usize> = (0..points.len())
        .filter(|at| points[*at].is_some() || !(chart.blanks_spanned || series.passed.contains(at)))
        .collect();
    let points: Vec<_> = at.iter().map(|at| points[*at]).collect();
    let mut write = |d: &str, color: &str| {
        if let Some(stroke) = line_stroke(chart, series, color) {
            let _ = write!(svg, "<path d=\"{d}\" fill=\"none\" {stroke} stroke-linecap=\"round\" stroke-linejoin=\"round\"{attributes}/>");
        }
    };
    if varied {
        for (point, step) in series_steps(&points, series.smooth) {
            if let Some((x, y)) = point.checked_sub(1).and_then(|before| points[before])
                && !step.starts_with('M')
            {
                write(&format!("M{x:.1} {y:.1} {step}"), &point_color(chart, series, at[point], true));
            }
        }
    } else if series.points.iter().any(|(_, own)| lined(own)) {
        // The outline of a point is that of the line that leads to it. Parts that look the same are one line.
        let mut parts: Vec<(String, Option<String>)> = Vec::new();
        for (point, step) in series_steps(&points, series.smooth) {
            let Some((x, y)) = point.checked_sub(1).and_then(|before| points[before]).filter(|_| !step.starts_with('M')) else {
                parts.push((String::new(), None));
                continue;
            };
            let own = point_paint(series, at[point]).filter(|own| lined(own));
            let paint = calc_host::chart::PaintView {
                width: own.and_then(|own| own.width).or(series.paint.width),
                dash: own.and_then(|own| own.dash.clone()).or_else(|| series.paint.dash.clone()),
                shadow: own.and_then(|own| own.shadow.clone()).or_else(|| series.paint.shadow.clone()),
                no_line: own.map_or(series.paint.no_line, |own| own.no_line || own.line.is_none() && series.paint.no_line),
                ..Default::default()
            };
            let stroke = stroke_of(chart, &paint, own.and_then(|own| own.line.as_deref()).unwrap_or(&series.color));
            match parts.last_mut() {
                Some((path, same)) if *same == stroke && !path.is_empty() => path.push_str(&step),
                _ => parts.push((format!("M{x:.1} {y:.1} {step}"), stroke)),
            }
        }
        for (d, stroke) in parts {
            if let Some(stroke) = stroke {
                let _ = write!(svg, "<path d=\"{d}\" fill=\"none\" {stroke} stroke-linecap=\"round\" stroke-linejoin=\"round\"{attributes}/>");
            }
        }
    } else {
        write(&series_line(&points, series.smooth), &series.color);
    }
    svg
}
/// Whether a point says how its line looks.
fn lined(own: &calc_host::chart::PaintView) -> bool {
    own.line.is_some() || own.no_line || own.width.is_some() || own.dash.is_some()
}
/// A marker at a point: its element without the closing bracket, for the caller's own attributes.
fn marker_svg(chart: &ChartView, series: &calc_host::chart::SeriesView, varied: bool, point: usize, x: f64, y: f64) -> String {
    let color = &point_color(chart, series, point, varied);
    let marker = series.point_markers.iter().find(|(at, _)| *at == point).map_or(&series.marker, |(_, marker)| marker);
    let Some(marker) = marker else {
        return format!("<circle data-dnacalc=\"chart-mark\" cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"0\" fill=\"#{color}\"");
    };
    let own = point_paint(series, point);
    let color = marker.paint.fill.as_deref().unwrap_or(color);
    let r = marker.size / 2.;
    let symbol = if varied && marker.automatic { calc_host::chart::automatic_symbol(point) } else { marker.symbol.as_str() };
    let open = matches!(symbol, "x" | "star" | "plus");
    let look = if open {
        let color = marker.paint.line.as_deref().unwrap_or(color);
        format!("fill=\"none\" stroke=\"#{color}\" stroke-width=\"{:.2}\"", marker.paint.width.unwrap_or(1.))
    } else {
        filled(&marker.paint, own, color)
    };
    let d = match symbol {
        "circle" => {
            return format!("<circle data-dnacalc=\"chart-mark\" cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{r:.1}\" {look}");
        }
        "square" => format!("M{:.1} {:.1}h{:.1}v{:.1}h{:.1}z", x - r, y - r, 2. * r, 2. * r, -2. * r),
        "triangle" => format!("M{x:.1} {:.1}L{:.1} {:.1}H{:.1}z", y - r, x + r, y + r, x - r),
        "x" => format!("M{:.1} {:.1}L{:.1} {:.1}M{:.1} {:.1}L{:.1} {:.1}", x - r, y - r, x + r, y + r, x + r, y - r, x - r, y + r),
        "star" => format!(
            "M{:.1} {:.1}L{:.1} {:.1}M{:.1} {:.1}L{:.1} {:.1}M{x:.1} {:.1}V{:.1}",
            x - r, y - r, x + r, y + r, x + r, y - r, x - r, y + r, y - r, y + r
        ),
        "plus" => format!("M{x:.1} {:.1}V{:.1}M{:.1} {y:.1}H{:.1}", y - r, y + r, x - r, x + r),
        "dash" => format!("M{:.1} {:.1}h{:.1}v{:.1}h{:.1}z", x - r, y - r / 4., 2. * r, r / 2., -2. * r),
        "dot" => format!("M{x:.1} {:.1}h{r:.1}v{:.1}h{:.1}z", y - r / 4., r / 2., -r),
        _ => format!("M{x:.1} {:.1}l{r:.1} {r:.1}-{r:.1} {r:.1}-{r:.1}-{r:.1}z", y - r),
    };
    format!("<path data-dnacalc=\"chart-mark\" d=\"{d}\" {look}")
}
/// The width and dashes of a line series, or `None` where it has markers alone.
fn line_stroke(chart: &ChartView, series: &calc_host::chart::SeriesView, color: &str) -> Option<String> {
    stroke_of(chart, &series.paint, color)
}
fn stroke_of(chart: &ChartView, paint: &calc_host::chart::PaintView, color: &str) -> Option<String> {
    let width = paint.width.unwrap_or(chart.defaults.series_width);
    (!paint.no_line).then(|| format!("stroke=\"#{color}\" stroke-width=\"{width}\"{}{}", dashes(paint.dash.as_deref(), width), shadow_look(paint.shadow.as_ref())))
}
/// About how wide `text` is, at `pixels` high: enough for the fonts of charts, whose measures the drawing doesn't have.
pub(crate) fn text_width(text: &str, pixels: f64) -> f64 {
    let wide = |c: char| match c {
        'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' => 0.3,
        'f' | 'r' | 't' | ' ' | '-' | '(' | ')' | '[' | ']' | '/' => 0.4,
        'm' | 'w' | 'M' | 'W' | '%' | '@' => 0.92,
        c if c.is_ascii_uppercase() => 0.7,
        c if c.is_ascii() => 0.58,
        c if (c as u32) < 0x1100 => 0.7,
        _ => 1.,
    };
    text.chars().map(wide).sum::<f64>() * pixels
}
/// How wide `text` is at `pixels` high in the fonts that Excel gives charts: for what depends on whether a text fits,
/// where the generous [`text_width`] would break and turn texts that Excel leaves alone.
fn set_width(text: &str, pixels: f64) -> f64 {
    let wide = |c: char| match (c as u32).checked_sub(32).and_then(|at| calc_host::CALIBRI_WIDTHS.get(at as usize)) {
        Some(width) => f64::from(*width) / 1000.,
        None if c == '\u{2026}' => 0.69,
        None if (c as u32) < 0x1100 => 0.53,
        None => 1.,
    };
    text.chars().map(wide).sum::<f64>() * pixels
}
/// The size at which [`set_width`] gives about the width of a text of `target`: its own, larger for a wider font.
fn set_pixels(chart: &ChartView, target: &str, pixels: f64) -> f64 {
    let own = chart.element_text.get(target);
    wide_pixels(chart, own, if target == "title" { chart.title_bold } else { chart.text_style.bold == Some(true) }, pixels)
}
/// The same for a text with the style `own`, which is `bold` where that does not say.
fn wide_pixels(chart: &ChartView, own: Option<&calc_host::chart::ChartTextStyle>, bold: bool, pixels: f64) -> f64 {
    let family = own.and_then(|style| style.family.as_ref()).or(chart.text_style.family.as_ref()).unwrap_or(&chart.body_font).to_ascii_lowercase();
    let wider = [("verdana", 1.28), ("courier", 1.22), ("arial narrow", 0.92), ("arial", 1.1), ("helvetica", 1.1), ("segoe", 1.1), ("tahoma", 1.1)]
        .into_iter().find(|(name, _)| family.contains(name)).map_or(1., |(_, wider)| wider);
    pixels * wider * if own.and_then(|style| style.bold).unwrap_or(bold) { 1.04 } else { 1. }
}
fn axis_room(chart: &ChartView, axis: u32) -> f64 {
    element_pixels(chart, &format!("axis:{axis}")) / 11.
}
/// How the names along a category axis are drawn.
#[derive(Clone, Copy)]
struct CategoryLabels {
    /// How far they are turned, in degrees clockwise.
    turned: Option<f64>,
    /// One name in this many is drawn.
    every: usize,
    /// The room under the plot.
    height: f64,
    /// The longest a line of a name may be, and the most lines of names that lie.
    room: f64,
    rows: usize,
    /// The size to measure them with.
    size: f64,
    /// The height of a row of names.
    tier: f64,
    /// The least place of the plot's left side at which the first turned names stay in the chart.
    left: f64,
}
/// Names that fit beside each other lie, in several lines where a line would be wider than its band. Where a word is wider
/// than the band all are turned by 45 degrees, and stand upright where those would be too close to each other. What is
/// turned has about half of the chart's height, and a longer name ends in an ellipsis (Excel 16.0.20729, 16 charts with
/// 3 to 12 names, 180 to 540 points wide, dc-zjsg.6). `right` is the plot's right side.
fn category_labels(chart: &ChartView, axis: u32, categories: &Categories, area: &Area, (left, right): (f64, f64)) -> CategoryLabels {
    let lying = CategoryLabels { turned: None, every: 1, height: 6., room: f64::INFINITY, rows: usize::MAX, size: 0., tier: 0., left: f64::NEG_INFINITY };
    if !axis_named(chart, axis) {
        return lying;
    }
    let target = format!("axis:{axis}");
    let pixels = element_pixels(chart, &target);
    let size = set_pixels(chart, &target, pixels);
    let numbers = [categories.bands.to_string()];
    let names = || categories.names.iter().flatten().chain(numbers.iter().filter(|_| categories.names.is_empty()));
    let widest = names().map(|name| lines(name, size).0).fold(0., f64::max);
    let band = (right - left).max(1.) / categories.bands as f64;
    let level = 18. / 11. * pixels;
    // Each level of names above the last one has a row of its own under it.
    let tiers = level * categories.outer.len() as f64;
    let skip = chart.axes.iter().find(|one| one.id == axis).and_then(|one| one.label_skip).filter(|skip| *skip > 0).map(|skip| skip as usize);
    let own = turned(chart, &target);
    // Under a plot that someone placed there is what lies between it and the chart's edge. Excel makes the
    // plot smaller when someone gives the names less than they need; for a file that says so all the same it is ASSUMED
    // that the last line which has room is shortened.
    let whole = PLACES.with_borrow(|places| places.get("chart").copied());
    let under = whole.filter(|_| chart.element_place.get("plot").is_some_and(|place| place.inner)).map_or(f64::INFINITY, |[_, _, width, height]| {
        let [_, y, _, h] = placed(chart, "plot", [area.left, area.top, area.right - area.left, area.bottom - area.top], (width, height));
        height - y - h - 2.
    });
    let most = ((area.bottom - area.top) * 0.525).min(under - tiers).max(level);
    let lying = CategoryLabels { height: level + tiers, size, tier: level, ..lying };
    if own.is_none() || own == Some(0.) {
        if categories.dates {
            // Dates that have no room beside each other are left out, and the others stay upright.
            let every = ((widest + pixels * 0.55) / band.max(0.001)).ceil().max(1.) as usize;
            return CategoryLabels { every: skip.unwrap_or(every), ..lying };
        }
        let room = band * skip.unwrap_or(1) as f64;
        let word = names().flat_map(|name| pieces(name)).map(|word| set_width(word.trim_end(), size)).fold(0., f64::max);
        let rows = if under.is_finite() { ((most - level) / (pixels * LINE)).max(0.) as usize + 1 } else { usize::MAX };
        let more = names().map(|name| lines(&short_name(name, size, room, rows), pixels).1).fold(0., f64::max);
        if word <= room * 1.03 && level + more <= most {
            return CategoryLabels { every: skip.unwrap_or(1), height: level + more + tiers, room, rows, ..lying };
        }
        if own.is_some() {
            return CategoryLabels { every: skip.unwrap_or(((widest + pixels * 0.55) / band.max(0.001)).ceil().max(1.) as usize), ..lying };
        }
    }
    let line = pixels * LINE;
    // As many are left out as upright names need; where those that stay have room enough they are turned by 45 degrees
    // alone (Excel turned 32 of 1.46 lines for each and set 12 of 1.14 upright; where between them it changes is ASSUMED).
    const STEEP: f64 = 1.3;
    let upright = skip.unwrap_or(((line / band.max(0.01) - 0.01).ceil() as usize).max(1));
    let turn = own.unwrap_or(if band * (upright as f64) < line * STEEP { -90. } else { -45. });
    let (slope, along) = (turn.to_radians().sin().abs().max(0.1), turn.to_radians().cos().abs());
    // Beside the turned text: its own height, and half a line between it and the axis.
    let beside = line * along + pixels * 0.5;
    let room = (most - beside).max(pixels) / slope;
    let long = names().map(|name| set_width(&cut_to(name, size, room), size)).fold(0., f64::max);
    let every = skip.unwrap_or(if own.is_none() { upright } else { ((line / slope / band.max(0.01)).ceil() as usize).max(1) });
    // Turned back, a name ends under its category and begins left of it, but not outside of the chart.
    let first = if turn > -80. && turn < 0. {
        categories.names.iter().enumerate().step_by(every).filter_map(|(at, name)| {
            let share = (categories.slot(at) as f64 + 0.5) / categories.bands as f64;
            let reach = set_width(&cut_to(name.as_ref()?, size, room), size) * along + line * slope / 2.;
            Some((area.left - 6. + reach - right * share) / (1. - share))
        }).fold(f64::NEG_INFINITY, f64::max)
    } else {
        f64::NEG_INFINITY
    };
    CategoryLabels {
        turned: Some(turn),
        // Turned lines need their own height between them, measured along the axis.
        every,
        height: (long * slope + beside).max(level) + tiers,
        room,
        left: first.min(area.left + (right - area.left) * 0.5),
        ..lying
    }
}
/// `text`, or as many of its words as `room` holds with an ellipsis; of a first word that is too long its beginning.
fn cut_to(text: &str, size: f64, room: f64) -> String {
    let text = text.replace('\n', " ");
    if set_width(&text, size) <= room {
        return text;
    }
    let fits = |part: &str| set_width(part, size) + set_width("\u{2026}", size) <= room;
    let word = text.char_indices().filter(|(_, c)| *c == ' ').map(|(at, _)| text[..at].trim_end()).filter(|part| !part.is_empty() && fits(part)).last();
    let part = word.unwrap_or_else(|| {
        text.char_indices().map(|(at, c)| &text[..at + c.len_utf8()]).take_while(|part| fits(part)).last()
            .unwrap_or_else(|| text.chars().next().map_or("", |c| &text[..c.len_utf8()]))
    });
    format!("{part}\u{2026}")
}
/// The lines of a text whose first stands at `x` and `y`.
fn line_spans(text: &str, x: f64) -> String {
    if !text.contains('\n') {
        return escape(text);
    }
    text.split('\n').enumerate().map(|(at, line)| {
        format!("<tspan x=\"{x:.1}\" dy=\"{}em\">{}</tspan>", if at == 0 { 0. } else { LINE }, escape(line))
    }).collect()
}
/// What stands along a plot's category axis: a band for each category, or for each day, month or year of a date axis.
struct Categories {
    bands: usize,
    /// The band of each point; empty where the points stand one after the other.
    places: Vec<usize>,
    /// The name of each band, as far as it has one.
    names: Vec<Option<String>>,
    /// The levels of names above those, the nearest first: a name with the bands it stands for.
    outer: Vec<Vec<(String, usize, usize)>>,
    dates: bool,
    /// The first category stands at the far end.
    reversed: bool,
}
impl Categories {
    fn of(chart: &ChartView, plot: &PlotView, axis: u32, count: usize) -> Categories {
        let held = chart.axes.iter().find(|held| held.id == axis);
        let named = plot.series.iter().find(|series| !series.categories.is_empty());
        let mut categories = Categories {
            bands: count.max(1),
            places: Vec::new(),
            names: named.map_or_else(Vec::new, |series| {
                series.categories.iter().map(|name| name.as_ref().map(|name| category_name(chart, axis, name))).collect()
            }),
            outer: Vec::new(),
            dates: false,
            reversed: held.is_some_and(|axis| axis.reversed),
        };
        if let Some(held) = held.filter(|axis| axis.kind == "dateAx")
            && let Some((names, unit)) = date_line(chart, held)
        {
            let first = names.iter().map(|(at, _)| *at).min().unwrap_or(0);
            let last = names.iter().map(|(at, _)| *at).max().unwrap_or(0);
            categories.bands = (last - first) as usize + 1;
            categories.places = named.map_or_else(Vec::new, |series| {
                series.categories.iter().flatten().filter_map(number_of).map(|date| (unit.index(chart, date) - first) as usize).collect()
            });
            // A day with a point is named by its date there, the others by their first day.
            let known: std::collections::BTreeMap<i64, f64> = names.into_iter().rev().collect();
            categories.names = (first..=last)
                .map(|at| {
                    let date = known.get(&at).copied().unwrap_or_else(|| unit.first_day(chart, at));
                    Some(category_name(chart, axis, &calc_value::CalcValue::number(date)))
                })
                .collect();
            categories.dates = true;
        } else if let Some(series) = named {
            for level in &series.outer_levels {
                let mut groups: Vec<(String, usize, usize)> = Vec::new();
                for at in 0..categories.bands {
                    match (level.get(at).cloned().flatten(), groups.last_mut()) {
                        (Some(name), _) => groups.push((name, at, at + 1)),
                        (None, Some(group)) => group.2 = at + 1,
                        (None, None) => groups.push((String::new(), at, at + 1)),
                    }
                }
                categories.outer.push(groups);
            }
        }
        categories
    }
    /// The band of the point `j`, counted from the near end of the axis.
    fn band(&self, j: usize) -> usize {
        self.slot(self.places.get(j).copied().unwrap_or(j).min(self.bands - 1))
    }
    fn slot(&self, band: usize) -> usize {
        if self.reversed { self.bands - 1 - band } else { band }
    }
}
fn number_of(value: &calc_value::CalcValue) -> Option<f64> {
    match value.core_ref() {
        calc_value::CoreRef::Number(number) if number.is_finite() => Some(number),
        _ => None,
    }
}
/// A category as its axis shows it: a number in the axis' format.
fn category_name(chart: &ChartView, axis: u32, value: &calc_value::CalcValue) -> String {
    let format = chart.axes.iter().find(|held| held.id == axis).and_then(|axis| axis.number_format.as_deref());
    format
        .filter(|code| !code.eq_ignore_ascii_case("general") && number_of(value).is_some())
        .and_then(|code| calc_func::cell_text(&chart.format_profile, chart.date_system, value, code).ok())
        .unwrap_or_else(|| text_of(value))
}
/// The unit that the points of a date axis are counted in.
#[derive(Clone, Copy, PartialEq)]
enum DateUnit {
    Days,
    Months,
    Years,
}
impl DateUnit {
    fn index(self, chart: &ChartView, date: f64) -> i64 {
        let (year, month, _) = calendar(civil_day(chart, date));
        match self {
            DateUnit::Days => date.floor() as i64,
            DateUnit::Months => year * 12 + month - 1,
            DateUnit::Years => year,
        }
    }
    fn first_day(self, chart: &ChartView, at: i64) -> f64 {
        let (year, month) = match self {
            DateUnit::Days => return at as f64,
            DateUnit::Months => (at.div_euclid(12), at.rem_euclid(12) + 1),
            DateUnit::Years => (at, 1),
        };
        (day_of(year, month, 1) - civil_day(chart, 0.)) as f64
    }
}
/// The days since 1 January 1970 of a date of the workbook.
fn civil_day(chart: &ChartView, date: f64) -> i64 {
    let first = if chart.date_system == calc_func::locale::DateSystem::System1904 { -24_107 } else { -25_569 };
    date.floor() as i64 + first
}
/// Year, month and day of a day counted from 1 January 1970.
fn calendar(day: i64) -> (i64, i64, i64) {
    let day = day + 719_468;
    let (era, of_era) = (day.div_euclid(146_097), day.rem_euclid(146_097));
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let part = (5 * of_year + 2) / 153;
    let month = if part < 10 { part + 3 } else { part - 9 };
    (year + era * 400 + i64::from(month <= 2), month, of_year - (153 * part + 2) / 5 + 1)
}
fn day_of(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}
/// The dates of the chart's categories, each with its place in the axis' unit. Without a stated unit it is the largest
/// that keeps the dates apart. `None` where the categories are not dates: such an axis is drawn as one of names.
fn date_line(chart: &ChartView, axis: &calc_host::chart::ChartAxis) -> Option<(Vec<(i64, f64)>, DateUnit)> {
    let mut dates = Vec::new();
    for plot in chart.plots.iter().filter(|plot| !is_scatter(plot)) {
        if let Some(series) = plot.series.iter().find(|series| !series.categories.is_empty()) {
            for name in &series.categories {
                dates.push(number_of(name.as_ref()?).filter(|date| (0. ..3_000_000.).contains(date))?);
            }
        }
    }
    let mut days: Vec<i64> = dates.iter().map(|date| date.floor() as i64).collect();
    days.sort_unstable();
    days.dedup();
    let apart = |unit: DateUnit| {
        let mut at: Vec<i64> = days.iter().map(|day| unit.index(chart, *day as f64)).collect();
        at.dedup();
        at.len() == days.len()
    };
    let unit = match axis.base_unit.as_deref() {
        Some("days") => DateUnit::Days,
        Some("months") => DateUnit::Months,
        Some("years") => DateUnit::Years,
        _ if days.len() > 1 && apart(DateUnit::Years) => DateUnit::Years,
        _ if days.len() > 1 && apart(DateUnit::Months) => DateUnit::Months,
        _ => DateUnit::Days,
    };
    (!dates.is_empty()).then(|| (dates.into_iter().map(|date| (unit.index(chart, date), date)).collect(), unit))
}
/// A name cut to `most` characters, the last an ellipsis.
fn shortened(text: String, most: usize) -> String {
    if text.chars().count() <= most {
        return text;
    }
    text.chars().take(most.saturating_sub(1)).chain(['\u{2026}']).collect()
}
/// Generated SVG attributes are double quoted; only text tags enter this formatter.
fn svg_attribute(tag: &mut String, name: &str, value: &str) {
    let key = format!(" {name}=\"");
    if let Some(start) = tag.find(&key) {
        let value_start = start + key.len();
        if let Some(end) = tag[value_start..].find('"') {
            tag.replace_range(value_start..value_start + end, value);
            return;
        }
    }
    let at = tag.len().saturating_sub(1);
    tag.insert_str(at, &format!(" {name}=\"{value}\""));
}
/// Whether this is one of the charts that came with Excel 2016.
fn modern(chart: &ChartView) -> bool {
    use ChartKind::{BoxWhisker, Funnel, Histogram, Sunburst, Treemap, Waterfall};
    chart.plots.iter().any(|plot| matches!(plot.kind, BoxWhisker | Funnel | Histogram | Sunburst | Treemap | Waterfall))
}
/// The axis of such a chart that holds names or values, at that side.
fn modern_axis(chart: &ChartView, kind: &str, side: &str) -> Option<u32> {
    chart.axes.iter().find(|axis| axis.kind == kind && axis.position.as_deref() == Some(side)).map(|axis| axis.id)
}
/// The place of the marks of such a chart, and its scale.
struct Frame {
    scale: calc_host::chart::ChartScale,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    /// How much larger than 11 pixels the text is.
    room: f64,
    /// The axis of the names.
    names: Option<u32>,
}
impl Frame {
    fn y(&self, value: f64) -> f64 {
        self.y1 - self.scale.position(value).unwrap_or(0.0) * (self.y1 - self.y0)
    }
}
/// A name or a number of an axis that shows them.
fn axis_name(svg: &mut String, chart: &ChartView, axis: Option<u32>, (x, y): (f64, f64), anchor: &str, text: &str) {
    if let Some(id) = axis.filter(|id| axis_named(chart, *id)) {
        let _ = write!(svg, "<text data-chart-text=\"axis:{id}\" x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"{anchor}\" fill=\"{TEXT}\">{}</text>", escape(text));
    }
}
/// The stroke of gridlines of such a chart. Excel's style part gives major and minor ones the same gray, and that one to
/// the lines of the axes too (Excel 16.0.20625, 23 December 2026, dc-zjsg.6).
fn modern_stroke(lines: &calc_host::chart::ChartPaint) -> String {
    if lines.no_line {
        return "stroke=\"none\"".into();
    }
    let width = lines.width.map_or(1., |emu| f64::from(emu) / 9525.);
    let color = lines.line.as_deref().filter(|color| color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit()))
        .map_or_else(|| GRID.to_owned(), |color| format!("#{color}"));
    let thickness = if lines.width.is_some() { thickness(width) } else { String::new() };
    format!("stroke=\"{color}\"{thickness}{}", dashes(lines.dash.as_deref(), width))
}
/// The gridlines of the axis of `count` names stand between them, and the minor ones at them, as in the other charts.
fn names_gridlines(svg: &mut String, chart: &ChartView, names: Option<u32>, [x0, x1, y0, y1]: [f64; 4], count: usize) {
    let Some(axis) = chart.axes.iter().find(|axis| Some(axis.id) == names) else { return };
    let upright = axis.position.as_deref() == Some("l");
    let (from, to) = if upright { (y0, y1) } else { (x0, x1) };
    let band = (to - from) / count.max(1) as f64;
    for (lines, first, number) in [(&axis.minor_gridlines, 0.5, count), (&axis.major_gridlines, 0., count + 1)] {
        let Some(lines) = lines.as_ref().filter(|lines| !lines.no_line) else { continue };
        for at in (0..number).map(|at| from + band * (at as f64 + first)) {
            let [xa, xb, ya, yb] = if upright { [x0, x1, at, at] } else { [at, at, y0, y1] };
            let _ = write!(svg, "<line data-dnacalc=\"chart-gridline\" data-axis=\"{}\" x1=\"{xa:.1}\" y1=\"{ya:.1}\" x2=\"{xb:.1}\" y2=\"{yb:.1}\" {}/>", axis.id, modern_stroke(lines));
        }
    }
}
fn modern_axis_line(svg: &mut String, [x0, x1, y0, y1]: [f64; 4]) {
    let _ = write!(svg, "<line data-dnacalc=\"chart-axis-line\" x1=\"{x0:.1}\" y1=\"{y0:.1}\" x2=\"{x1:.1}\" y2=\"{y1:.1}\" stroke=\"{GRID}\"/>");
}
/// Draws the gridlines and the numbers of such a chart of `count` names, with values from `low` to `high`. The automatic axis goes from
/// zero with about ten steps (Excel 16.0.20625: 9 goes to 10 by ones, 12 to 14 by twos and 23 to 25 by fives;
/// dc-zjsg.6). An axis that is not shown leaves its room to the marks.
fn modern_frame(svg: &mut String, chart: &ChartView, area: Area, [low, high]: [f64; 2], count: usize) -> Option<Frame> {
    let (names, values, shares) = (modern_axis(chart, "catAx", "b"), modern_axis(chart, "valAx", "l"), modern_axis(chart, "valAx", "r"));
    let fit = calc_host::chart::AxisFit { intervals: 10., pad_maximum: true, bubble_room: None };
    let axis = chart.axes.iter().find(|axis| Some(axis.id) == values);
    let scale = calc_host::chart::fitted_scale(low.min(0.), high.max(0.), axis, Some(fit)).ok()?;
    let room = font_pixels(chart) / 11.;
    let beside = |axis: Option<u32>, shown: f64, bare: f64| room * if axis.is_some_and(|id| axis_named(chart, id)) { shown } else { bare };
    let frame = Frame {
        scale,
        x0: area.left + beside(values, 40., 4.),
        x1: area.right - beside(shares, 36., 0.),
        y0: area.top,
        y1: area.bottom - beside(names, 18., 4.),
        room,
        names,
    };
    let Frame { x0, x1, y0, y1, .. } = frame;
    plot_look(svg, chart, [x0, x1, y0, y1]);
    let ticks = frame.scale.ticks();
    if let Some(axis) = axis {
        let minor = minor_ticks(chart, axis.id, &frame.scale);
        for (lines, places) in [(&axis.minor_gridlines, &minor), (&axis.major_gridlines, &ticks)] {
            let Some(lines) = lines.as_ref().filter(|lines| !lines.no_line) else { continue };
            for y in places.iter().map(|value| frame.y(*value)) {
                let _ = write!(svg, "<line data-dnacalc=\"chart-gridline\" data-axis=\"{}\" x1=\"{x0:.1}\" y1=\"{y:.1}\" x2=\"{x1:.1}\" y2=\"{y:.1}\" {}/>", axis.id, modern_stroke(lines));
            }
        }
        for value in &ticks {
            axis_name(svg, chart, values, (x0 - 4., frame.y(*value) + 4. * room), "end", &axis_label(chart, axis.id, *value, frame.scale.step));
        }
    }
    names_gridlines(svg, chart, names, [x0, x1, y0, y1], count);
    if values.is_some_and(|id| axis_drawn(chart, id)) {
        modern_axis_line(svg, [x0, x0, y0, y1]);
    }
    Some(frame)
}
fn text_colour(svg: String, chart: &ChartView) -> String {
    let mut result = String::with_capacity(svg.len());
    let mut rest = svg.as_str();
    while let Some(start) = rest.find("<text ") {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let mut tag = rest[..=end].to_owned();
        // The charts of 2016 write in the gray of their style.
        let gray = modern(chart).then(|| AXIS.trim_start_matches('#').to_owned());
        if let Some(color) = chart.text_style.color.as_ref().or(gray.as_ref()) {
            if tag.contains(&format!("fill=\"{TEXT}\"")) {
                svg_attribute(&mut tag, "fill", &format!("#{}", escape(color)));
            }
        }
        let target = tag
            .split(" data-chart-text=\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .map(str::to_owned);
        if let Some(id) = target.as_deref().and_then(|s| s.strip_prefix("axis:"))
            .and_then(|s| s.parse::<u32>().ok())
            && chart.axes.iter().any(|axis| axis.id == id && (axis.tick_labels_hidden || axis.deleted))
        {
            svg_attribute(&mut tag, "visibility", "hidden");
        }
        if target.as_deref() == Some("title") && let Some(bold) = chart.text_style.bold {
            svg_attribute(&mut tag, "font-weight", if bold { "700" } else { "400" });
        }
        // An entry of the legend can have letters of its own.
        let entry = tag.split(" data-chart-entry=\"").nth(1).and_then(|s| s.split('"').next()).map(|entry| format!("legend-entry:{entry}"));
        for style in [&target, &entry].into_iter().flatten().filter_map(|key| chart.element_text.get(key)) {
            if let Some(size) = style.size.filter(|n| (100..=40900).contains(n)) {
                svg_attribute(
                    &mut tag,
                    "font-size",
                    &format!("{:.2}", f64::from(size) / 100. * 96. / 72.),
                );
            }
            if let Some(family) = &style.family {
                svg_attribute(
                    &mut tag,
                    "font-family",
                    &escape(&format!(
                        "\"{}\",Calibri,'Segoe UI',system-ui,sans-serif",
                        family.replace('\\', "\\\\").replace('"', "\\\"")
                    )),
                );
            }
            if let Some(bold) = style.bold {
                svg_attribute(&mut tag, "font-weight", if bold { "700" } else { "400" });
            }
            if let Some(italic) = style.italic {
                svg_attribute(
                    &mut tag,
                    "font-style",
                    if italic { "italic" } else { "normal" },
                );
            }
            if let Some(color) = &style.color {
                svg_attribute(&mut tag, "fill", &format!("#{}", escape(color)));
            }
        }
        result.push_str(&tag);
        rest = &rest[end + 1..];
    }
    result.push_str(rest);
    result
}

type Places = std::collections::BTreeMap<String, [f64; 4]>;

thread_local! {
    /// Where the parts of the chart that is drawn stand: left, top, width and height.
    static PLACES: std::cell::RefCell<Places> = const { std::cell::RefCell::new(Places::new()) };
}

fn note(target: &str, place: [f64; 4]) {
    PLACES.with_borrow_mut(|places| places.insert(target.to_owned(), place));
}

/// Where the title, the legend, the titles of the axes and the plot of a chart of this size stand, in pixels; with
/// `points` also the marks and the labels of its points ([`marks`]).
pub fn places(chart: &ChartView, width: f64, height: f64, points: bool) -> Places {
    if points {
        return marks(chart, width, height);
    }
    PLACES.with_borrow_mut(Places::clear);
    render_chart(chart, width, height, None);
    let mut places = PLACES.take();
    if let Some(plot) = places.get("plot").copied() {
        places.entry("plot-inside".into()).or_insert(plot);
    }
    places
}

/// The place of an element that stands at `own` by itself, after what someone said of it.
fn placed(chart: &ChartView, target: &str, own: [f64; 4], (width, height): (f64, f64)) -> [f64; 4] {
    let Some(place) = chart.element_place.get(target) else { return own };
    let edge = |edge: &Option<calc_host::chart::ChartEdge>, own: f64, whole: f64| match edge {
        Some(edge) => edge.at.parse::<f64>().map_or(own, |at| at * whole + if edge.shifted { own } else { 0. }),
        None => own,
    };
    let size = |size: &Option<String>, own: f64, whole: f64| {
        size.as_deref().and_then(|size| size.parse::<f64>().ok()).map_or(own, |size| size * whole).clamp(0., whole)
    };
    [edge(&place.x, own[0], width), edge(&place.y, own[1], height), size(&place.width, own[2], width), size(&place.height, own[3], height)]
}

/// The room of the plot with the labels of its axes: `area`, or what someone said. Where they said the place of the plot
/// alone, `draw` tells how much room the labels take.
fn plot_place(chart: &ChartView, area: Area, whole: (f64, f64), draw: impl Fn(Area)) -> Area {
    let Some(place) = chart.element_place.get("plot") else { return area };
    let [x, y, w, h] = placed(chart, "plot", [area.left, area.top, area.right - area.left, area.bottom - area.top], whole);
    if w < 1. || h < 1. {
        return area;
    }
    let mut own = Area { left: x, top: y, right: x + w, bottom: y + h, ..area };
    if !place.inner {
        return own;
    }
    // The labels need a little more or less room in another plot, so look again until it settles.
    for _ in 0..8 {
        PLACES.with_borrow_mut(|places| places.remove("plot-inside"));
        draw(own);
        let Some([left, top, width, height]) = PLACES.with_borrow(|places| places.get("plot-inside").copied()) else { return own };
        if [x - left, y - top, w - width, h - height].iter().all(|off| off.abs() < 0.05) {
            break;
        }
        own = Area {
            left: own.left + x - left,
            top: own.top + y - top,
            right: own.right + (x + w) - (left + width),
            bottom: own.bottom + (y + h) - (top + height),
            ..own
        };
    }
    own
}

/// The number in the attribute `name` of a tag.
fn number_in(tag: &str, name: &str) -> Option<f64> {
    let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
    rest.split_once('"')?.0.parse().ok()
}

/// The series and the point of a mark or of a label.
fn point_of(tag: &str) -> Option<(usize, usize)> {
    let point = number_in(tag, "data-point")?;
    Some((number_in(tag, "data-series").unwrap_or(0.) as usize, point as usize))
}

/// From line to line of a text, in heights of its letters.
const LINE: f64 = 1.22;
/// `text` with a new line where it would be wider than `room`. Between words and after hyphens alone: a word that is too
/// long stays whole.
/// The widths are those of [`set_width`], a little more than those of the narrowest font.
fn wrapped(text: &str, pixels: f64, room: f64) -> String {
    let room = room.max(pixels) * 1.03;
    let mut result = String::with_capacity(text.len());
    for paragraph in text.split('\n') {
        if !result.is_empty() {
            result.push('\n');
        }
        let mut line = String::new();
        for word in pieces(paragraph) {
            if !line.is_empty() && set_width(&line, pixels) + set_width(word.trim_end(), pixels) > room {
                result.push_str(line.trim_end());
                result.push('\n');
                line.clear();
            }
            line.push_str(word);
        }
        result.push_str(&line);
    }
    result
}
/// The parts of `text` between which a line may end: after a space, and after a hyphen that no number follows. Excel does so in
/// "off-site"; that "2011-12" stays whole is ASSUMED, from the line breaking rules of Unicode (UAX 14, LB25).
fn pieces(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest.char_indices().find_map(|(at, c)| {
            let next = at + c.len_utf8();
            let ends = c == ' ' || c == '-' && !rest[next..].starts_with(|c: char| c.is_ascii_digit());
            ends.then_some(next)
        }).unwrap_or(rest.len());
        let (piece, more) = rest.split_at(end);
        rest = more;
        Some(piece)
    })
}
/// How wide the widest line of `text` is, and how much higher it is than one line.
fn lines(text: &str, pixels: f64) -> (f64, f64) {
    let wide = text.split('\n').map(|line| set_width(line, pixels)).fold(0., f64::max);
    (wide, text.matches('\n').count() as f64 * LINE * pixels)
}

/// The labels whose text has several lines, each line below the one before, about the place of a single one.
fn lines_of_labels(svg: String) -> String {
    let mut result = String::with_capacity(svg.len());
    let mut rest = svg.as_str();
    while let Some(start) = rest.find("<text data-dnacalc=\"chart-") {
        let Some((tag, end)) = rest[start..].find('>').zip(rest[start..].find("</text>")).map(|(tag, end)| (start + tag + 1, start + end)) else { break };
        result.push_str(&rest[..tag]);
        let text = &rest[tag..end];
        match number_in(&rest[start..tag], "x").filter(|_| text.contains('\n') && !text.contains('<')) {
            Some(x) => for (at, line) in text.split('\n').enumerate() {
                let down = if at == 0 { -(text.matches('\n').count() as f64) * LINE / 2. } else { LINE };
                let _ = write!(result, "<tspan x=\"{x:.1}\" dy=\"{down:.2}em\">{line}</tspan>");
            },
            None => result.push_str(text),
        }
        rest = &rest[end..];
    }
    result.push_str(rest);
    result
}

/// The labels of single points that someone moved, at their places.
fn moved_labels(svg: String, chart: &ChartView, width: f64, height: f64) -> String {
    let moved: std::collections::HashMap<(usize, usize), (f64, f64)> = chart.plots.iter().flat_map(|plot| &plot.series).enumerate()
        .flat_map(|(i, series)| series.labels.iter().flat_map(|labels| &labels.points).filter_map(move |(at, label)| {
            let (x, y) = label.moved.as_ref()?;
            Some(((i, *at as usize), (x.parse::<f64>().ok()? * width, y.parse::<f64>().ok()? * height)))
        }))
        .collect();
    if moved.is_empty() {
        return svg;
    }
    let all: Vec<_> = chart.plots.iter().flat_map(|plot| &plot.series).map(|series| series.labels.as_ref()).collect();
    let mut result = String::with_capacity(svg.len());
    let mut rest = svg.as_str();
    while let Some(start) = rest.find("<text data-dnacalc=\"chart-") {
        let Some(end) = rest[start..].find('>').map(|end| start + end) else { break };
        result.push_str(&rest[..start]);
        let mut tag = rest[start..=end].to_owned();
        if (tag.contains("chart-value-label") || tag.contains("chart-data-label"))
            && let Some((dx, dy)) = point_of(&tag).and_then(|point| moved.get(&point))
            && let (Some(x), Some(y)) = (number_in(&tag, "x"), number_in(&tag, "y"))
        {
            svg_attribute(&mut tag, "x", &format!("{:.1}", x + dx));
            svg_attribute(&mut tag, "y", &format!("{:.1}", y + dy));
            if let Some(from) = tag.find(LEADER)
                && let Some(length) = tag[from + LEADER.len()..].find('"')
            {
                let words = tag[from + LEADER.len()..][..length].to_owned();
                tag.replace_range(from..from + LEADER.len() + length + 1, "");
                let text = rest[end + 1..].split("</text>").next().unwrap_or_default();
                if dx.hypot(*dy) > 0.5
                    && let Some((series, point)) = point_of(&tag)
                    && let Some(labels) = all.get(series).copied().flatten()
                {
                    let size = label_size(labels, point);
                    result.push_str(&leader_svg(chart, labels, &words, label_box(&tag, (x + dx, y + dy), text, size)));
                }
            }
        }
        result.push_str(&tag);
        rest = &rest[end + 1..];
    }
    result.push_str(rest);
    result
}

/// The labels that show the key of their series, each with the key before its text.
fn keyed_labels(svg: String, chart: &ChartView) -> String {
    const KEY: f64 = 7.;
    let all: Vec<_> = chart.plots.iter().flat_map(|plot| plot.series.iter().map(move |series| (plot, series))).collect();
    if !all.iter().filter_map(|(_, series)| series.labels.as_ref()).any(|labels| labels.legend_key || labels.points.iter().any(|(_, own)| own.legend_key)) {
        return svg;
    }
    let mut result = String::with_capacity(svg.len());
    let mut rest = svg.as_str();
    while let Some(start) = rest.find("<text data-dnacalc=\"chart-") {
        let Some((end, close)) = rest[start..].find('>').zip(rest[start..].find("</text>")).map(|(end, close)| (start + end + 1, start + close)) else { break };
        result.push_str(&rest[..start]);
        let tag = &rest[start..end];
        if (tag.contains("chart-value-label") || tag.contains("chart-data-label"))
            && let Some((at, point)) = point_of(tag)
            && let Some((plot, series)) = all.get(at)
            && let Some(labels) = &series.labels
            && labels.points.iter().find(|(own, _)| *own as usize == point).map_or(labels, |(_, own)| own).legend_key
            && let (Some(x), Some(y)) = (number_in(tag, "x"), number_in(tag, "y"))
        {
            let (text, size) = (&rest[end..close], label_size(labels, point));
            let [left, top, right, bottom] = label_box(tag, (x, y), text, size);
            // The box is generous, for fonts wider than the one asked for. The key stands beside the text itself.
            let own = labels.points.iter().find(|(own, _)| *own as usize == point).map(|(_, own)| &own.text);
            let letters = wide_pixels(chart, own.filter(|own| own.family.is_some() || own.bold.is_some()).or(Some(&labels.text)), chart.text_style.bold == Some(true), size);
            let spare = (right - left - lines(text, letters).0 - 8.).max(0.);
            let left = left + if tag.contains("text-anchor=\"middle\"") { spare / 2. } else if tag.contains("text-anchor=\"end\"") { spare } else { 0. };
            let color = point_paint(series, point).and_then(|paint| paint.fill.clone()).unwrap_or_else(|| {
                if plot.vary_colors && !series.explicit_color { calc_host::chart::automatic_colour(&chart.palette, point, series.values.len()) } else { series.color.clone() }
            });
            // The key of a line is a line.
            let height = if matches!(plot.kind, ChartKind::Line | ChartKind::Scatter) { 2. } else { KEY };
            let _ = write!(
                result,
                "<rect data-dnacalc=\"chart-label-key\" x=\"{:.1}\" y=\"{:.1}\" width=\"{KEY}\" height=\"{height}\" fill=\"#{color}\"/>",
                left - KEY, (top + bottom - height) / 2.
            );
        }
        result.push_str(&rest[start..close]);
        rest = &rest[close..];
    }
    result.push_str(rest);
    result
}

/// What says, on a label that was moved and has a line to its point, where that point is and what stands there.
const LEADER: &str = " data-leader=\"";
/// The attribute for the label of point `j`: the place its line goes to, then its mark: a slice as its middle, two radii,
/// start and sweep, or the left, top, right and bottom of a bar.
fn leader_of(series: &calc_host::chart::SeriesView, j: usize, (x, y): (f64, f64), mark: &[f64]) -> String {
    let labels = series.labels.as_ref().filter(|labels| labels.leaders);
    if labels.is_none_or(|labels| !labels.points.iter().any(|(at, own)| *at as usize == j && own.moved.is_some())) {
        return String::new();
    }
    let mark: String = mark.iter().map(|number| format!(" {number:.4}")).collect();
    format!("{LEADER}{x:.1} {y:.1}{mark}\"")
}
/// How large the text of a point's label is, in pixels.
fn label_size(labels: &calc_host::ChartLabels, point: usize) -> f64 {
    let own = labels.points.iter().find(|(at, _)| *at as usize == point).map_or(labels, |(_, own)| own);
    own.text.size.or(labels.text.size).map_or(12., |size| f64::from(size) / 75.)
}
/// The box of a label written at a place: its left, top, right and bottom, a little outside the text.
fn label_box(tag: &str, (x, y): (f64, f64), text: &str, size: f64) -> [f64; 4] {
    let lines: Vec<&str> = text.split('\n').collect();
    let width = lines.iter().map(|line| text_width(line, size)).fold(0., f64::max) + size * 0.7;
    let height = size * (1.2 * lines.len() as f64 + 0.35);
    let left = match (tag.contains("text-anchor=\"middle\""), tag.contains("text-anchor=\"end\"")) {
        (true, _) => x - width / 2.,
        (_, true) => x - width + size * 0.35,
        _ => x - size * 0.35,
    };
    let top = y - size * 0.36 - height / 2.;
    [left, top, left + width, top + height]
}
/// The line from a moved label to its point, as Excel 16.0.20729's pictures of 27 December have it: five points straight
/// out of the label's side, then to the point; from the middle of its top or bottom where the point is not beside it.
/// A label that lies on its own mark has none, nor has one whose line would cross its own slice of a pie.
fn leader_svg(chart: &ChartView, labels: &calc_host::ChartLabels, words: &str, [left, top, right, bottom]: [f64; 4]) -> String {
    const STUB: f64 = 20. / 3.;
    let numbers: Vec<f64> = words.split(' ').filter_map(|word| word.parse().ok()).collect();
    let [x, y, ref mark @ ..] = numbers[..] else { return String::new() };
    if labels.leader_paint.no_line {
        return String::new();
    }
    let middle = (top + bottom) / 2.;
    let (from, bend) = if x < left - STUB {
        ((left, middle), Some((left - STUB, middle)))
    } else if x > right + STUB {
        ((right, middle), Some((right + STUB, middle)))
    } else if y > bottom {
        (((left + right) / 2., bottom), None)
    } else if y < top {
        (((left + right) / 2., top), None)
    } else {
        return String::new();
    };
    // Whether a place is on the mark, `deep` pixels inside its edge.
    let on_mark = |px: f64, py: f64, deep: f64| match *mark {
        [l, t, r, b] => px > l + deep && px < r - deep && py > t + deep && py < b - deep,
        [cx, cy, hole, r, start, sweep] => {
            let away = (px - cx).hypot(py - cy);
            let turned = ((px - cx).atan2(cy - py) - start).rem_euclid(std::f64::consts::TAU);
            away > hole + deep && away < r - deep && turned < sweep
        }
        _ => false,
    };
    let part = |k: i32, from: f64, to: f64| from + (to - from) * f64::from(k) / 8.;
    if (0..=8).any(|k| (0..=8).any(|n| on_mark(part(k, left, right), part(n, top, bottom), 0.))) {
        return String::new();
    }
    let (bx, by) = bend.unwrap_or(from);
    if matches!(*mark, [_, _, 0., ..]) && mark.len() == 6 && (0..8).any(|k| on_mark(part(k, bx, x), part(k, by, y), 2.)) {
        return String::new();
    }
    let width = labels.leader_paint.width.map_or(1., |emu| f64::from(emu) / 9525.);
    let bend = bend.map_or_else(String::new, |(x, y)| format!("L{x:.1} {y:.1}"));
    format!(
        "<path data-dnacalc=\"chart-leader-line\" d=\"M{:.1} {:.1}{bend}L{x:.1} {y:.1}\" fill=\"none\" stroke=\"#{}\" stroke-width=\"{width:.2}\"{}/>",
        from.0, from.1,
        labels.leader_paint.line.as_deref().unwrap_or(&chart.defaults.axis),
        dashes(labels.leader_paint.dash.as_deref(), width)
    )
}

/// The labels that are turned, each about its middle.
fn turned_labels(svg: String, chart: &ChartView) -> String {
    let all: Vec<_> = chart.plots.iter().flat_map(|plot| &plot.series).map(|series| series.labels.as_ref()).collect();
    if all.iter().flatten().all(|labels| labels.turn.is_none() && labels.points.iter().all(|(_, point)| point.turn.is_none())) {
        return svg;
    }
    let mut result = String::with_capacity(svg.len() * 2);
    let mut rest = svg.as_str();
    while let Some(start) = rest.find("<text data-dnacalc=\"chart-") {
        let Some((open, end)) = rest[start..].find('>').zip(rest[start..].find("</text>")).map(|(open, end)| (start + open, start + end)) else { break };
        result.push_str(&rest[..open]);
        let tag = &rest[start..open];
        if (tag.contains("chart-value-label") || tag.contains("chart-data-label"))
            && let Some((series, point)) = point_of(tag)
            && let Some(labels) = all.get(series).copied().flatten()
            && let (Some(x), Some(y)) = (number_in(tag, "x"), number_in(tag, "y"))
        {
            let own = labels.points.iter().find(|(at, _)| *at as usize == point).map_or(labels, |(_, own)| own);
            let turn = own.turn.or(labels.turn).filter(|turn| *turn != 0);
            if let Some(turn) = turn {
                let size = own.text.size.or(labels.text.size).map_or(12., |size| f64::from(size) / 75.);
                let width = rest[open + 1..end].split('\n').map(|line| text_width(line, size)).fold(0., f64::max);
                let middle = match (tag.contains("text-anchor=\"middle\""), tag.contains("text-anchor=\"end\"")) {
                    (true, _) => x,
                    (_, true) => x - width / 2.,
                    _ => x + width / 2.,
                };
                // A label that stands on its bar keeps to it when it is higher than wide.
                let angle = f64::from(turn) / 60_000.;
                let reach = (width * angle.to_radians().sin().abs() + size * angle.to_radians().cos().abs() - size) / 2.;
                let up = if matches!(own.position.as_deref().or(labels.position.as_deref()), Some("ctr" | "l" | "r")) { 0. } else { reach.max(0.) };
                let _ = write!(result, " transform=\"translate(0 {:.1}) rotate({angle:.1} {middle:.1} {:.1})\"", -up, y - size * 0.36);
            }
        }
        result.push_str(&rest[open..end]);
        rest = &rest[end..];
    }
    result.push_str(rest);
    result
}

/// What is behind and around the labels that say so: a box with a little room on each side of the text.
fn behind_labels(svg: String, chart: &ChartView) -> String {
    let all: Vec<_> = chart.plots.iter().flat_map(|plot| &plot.series).map(|series| series.labels.as_ref()).collect();
    if all.iter().flatten().all(|labels| labels.paint == Default::default() && labels.points.iter().all(|(_, point)| point.paint == Default::default())) {
        return svg;
    }
    let mut result = String::with_capacity(svg.len() * 2);
    let mut rest = svg.as_str();
    while let Some(start) = rest.find("<text data-dnacalc=\"chart-") {
        let Some((open, end)) = rest[start..].find('>').zip(rest[start..].find("</text>")).map(|(open, end)| (start + open, start + end)) else { break };
        result.push_str(&rest[..start]);
        let tag = &rest[start..open];
        if (tag.contains("chart-value-label") || tag.contains("chart-data-label"))
            && let Some((series, point)) = point_of(tag)
            && let Some(labels) = all.get(series).copied().flatten()
            && let (Some(x), Some(y)) = (number_in(tag, "x"), number_in(tag, "y"))
        {
            let own = labels.points.iter().find(|(at, _)| *at as usize == point).map_or(labels, |(_, own)| own);
            let fill = own.paint.fill.as_ref().filter(|_| !own.paint.no_fill);
            let line = own.paint.line.as_ref().filter(|_| !own.paint.no_line);
            let shadow = own.paint.shadow.as_ref().and_then(calc_host::chart::ShadowView::of);
            if fill.is_some() || line.is_some() || shadow.is_some() {
                let [left, top, right, bottom] = label_box(tag, (x, y), &rest[open + 1..end], label_size(labels, point));
                let (width, height) = (right - left, bottom - top);
                box_shadow(&mut result, shadow.as_ref(), (left, top), (width, height), "");
                let stroke = own.paint.width.map_or(1., |emu| f64::from(emu) / 9525.);
                let clear = own.paint.alpha.map(|alpha| format!(" fill-opacity=\"{:.2}\"", f64::from(alpha) / 100_000.)).unwrap_or_default();
                let _ = write!(
                    result,
                    "<rect data-dnacalc=\"chart-label-paint\" x=\"{left:.1}\" y=\"{:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" fill=\"{}\"{clear} stroke=\"{}\" stroke-width=\"{stroke:.2}\"{}/>",
                    top,
                    fill.map_or_else(|| "none".to_owned(), |color| format!("#{color}")),
                    line.map_or_else(|| "none".to_owned(), |color| format!("#{color}")),
                    dashes(own.paint.dash.as_deref(), stroke),
                );
            }
        }
        result.push_str(&rest[start..end]);
        rest = &rest[end..];
    }
    result.push_str(rest);
    result
}

/// Where the marks and the labels of the points stand, by `mark:SERIES:POINT` and `label:SERIES:POINT`: the boxes of what
/// is drawn, texts in the bundled font.
fn marks(chart: &ChartView, width: f64, height: f64) -> Places {
    let svg = chart_svg(chart, width, height);
    let mut named = String::with_capacity(svg.len() * 2);
    let mut rest = svg.as_str();
    while let Some(start) = rest.find(" data-dnacalc=\"chart-") {
        let end = rest[start..].find('>').map_or(rest.len(), |end| start + end);
        let tag = &rest[start..end];
        named.push_str(&rest[..start]);
        let kind = if tag.contains("\"chart-mark\"") {
            Some("mark")
        } else if tag.contains("\"chart-value-label\"") || tag.contains("\"chart-data-label\"") {
            Some("label")
        } else {
            None
        };
        if let (Some(kind), Some((series, point))) = (kind, point_of(tag)) {
            let _ = write!(named, " id=\"{kind}:{series}:{point}\"");
        }
        named.push_str(tag);
        rest = &rest[end..];
    }
    named.push_str(rest);
    crate::raster::boxes(&named)
}

/// The chart's markup, `width` by `height` pixels.
pub fn chart_svg(chart: &ChartView, width: f64, height: f64) -> String {
    PLACES.with_borrow_mut(Places::clear);
    let mut svg = with_shadows(lines_of_labels(keyed_labels(turned_labels(behind_labels(moved_labels(with_gradients(render_chart(chart, width, height, None)), chart, width, height), chart), chart), chart)), width, height);
    if !chart.shapes.is_empty()
        && let Some(end) = svg.rfind("</svg>")
    {
        svg.insert_str(end, &crate::shapes::markup(chart, width, height));
    }
    // Where the parts stand that are more than what is painted of them, for the window that lets a person choose them.
    if let Some(end) = svg.rfind("</svg>") {
        let mut frames = String::new();
        for (name, [x, y, w, h]) in PLACES.take() {
            let _ = write!(frames, "<rect data-place=\"{name}\" x=\"{x:.1}\" y=\"{y:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\"/>", w.max(0.), h.max(0.));
        }
        svg.insert_str(end, &frames);
    }
    svg
}

/// Overlay matching line series from a pinned publication on the active chart's axes.
pub fn chart_comparison_svg(
    chart: &ChartView,
    baseline: &ChartView,
    width: f64,
    height: f64,
) -> Option<String> {
    let [active] = chart.plots.as_slice() else { return None; };
    let [previous] = baseline.plots.as_slice() else { return None; };
    if active.kind != ChartKind::Line
        || previous.kind != ChartKind::Line
        || active.stacked
        || previous.stacked
        || active.percent
        || previous.percent
        || active.series.is_empty()
        || active.series.len() != previous.series.len()
        || active.series.iter().zip(&previous.series).any(|(active, old)| {
            active.cached || old.cached || active.categories != old.categories
                || active.values.len() != old.values.len()
        })
    {
        return None;
    }
    let mark = active.series.len();
    let overlays: Vec<_> = active.series.iter().zip(&previous.series).map(|(active, old)| {
        let mut series = old.clone();
        series.color.clone_from(&active.color);
        series.error_bars.clear();
        series.trendlines.clear();
        series.labels = None;
        series.value_labels.clear();
        series
    }).collect();
    let mut combined = chart.clone();
    combined.plots[0].series.extend(overlays);
    Some(with_shadows(with_gradients(render_chart(&combined, width, height, Some(mark))), width, height))
}

fn render_chart(chart: &ChartView, width: f64, height: f64, baseline: Option<usize>) -> String {
    let mut svg = String::new();
    note("chart", [0., 0., width, height]);
    let text_pixels = font_pixels(chart);
    let family = format!(
        "\"{}\",Calibri,'Segoe UI',system-ui,sans-serif",
        chart.text_style.family.as_ref().unwrap_or(&chart.body_font).replace('\\', "\\\\").replace('"', "\\\"")
    );
    let weight = if chart.text_style.bold == Some(true) {
        "700"
    } else {
        "400"
    };
    let italic = if chart.text_style.italic == Some(true) {
        "italic"
    } else {
        "normal"
    };
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100%\" height=\"100%\" viewBox=\"0 0 {width:.1} {height:.1}\" preserveAspectRatio=\"none\" font-family=\"{}\" font-size=\"{text_pixels:.2}\" font-weight=\"{weight}\" font-style=\"{italic}\">",
        escape(&family)
    );
    // A wide outline lies within the chart as a whole.
    let edge = chart.area_paint.width.unwrap_or(1.);
    let inset = edge.max(1.) / 2.;
    let _ = write!(
        svg,
        "<rect x=\"{inset}\" y=\"{inset}\" width=\"{:.1}\" height=\"{:.1}\"{} fill=\"{}\" stroke=\"{}\"{}{}/>",
        (width - 2. * inset).max(0.0),
        (height - 2. * inset).max(0.0),
        if chart.rounded { " rx=\"10\"" } else { "" },
        match &chart.area_paint {
            paint if paint.no_fill => "none".to_owned(),
            paint => match (&paint.gradient, &paint.fill) {
                (Some(gradient), _) => gradient_fill(gradient),
                (None, Some(fill)) => format!("#{fill}"),
                (None, None) => "#fff".to_owned(),
            },
        },
        match &chart.area_paint {
            paint if paint.no_line => "none".to_owned(),
            paint => format!("#{}", paint.line.as_ref().unwrap_or(&chart.defaults.border)),
        },
        if (edge - 1.).abs() < 0.01 { String::new() } else { format!(" stroke-width=\"{edge:.2}\"") },
        dashes(chart.area_paint.dash.as_deref(), edge)
    );
    // Excel leaves a chart that has no series yet blank.
    if !chart.plots.is_empty() && chart.plots.iter().all(|plot| plot.series.is_empty()) {
        svg.push_str("</svg>");
        return svg;
    }
    let mut top = 10.0;
    // What lies over the plot is drawn after it.
    let mut over = String::new();
    if let Some(title) = &chart.title {
        let pixels = chart
            .element_text
            .get("title")
            .and_then(|style| style.size)
            .or(chart.text_style.size.map(|size| size.saturating_mul(6) / 5))
            .filter(|n| (100..=40900).contains(n))
            .map_or(24., |n| f64::from(n) / 100. * 96. / 72.);
        let before = svg.len();
        let turn = turned(chart, "title").filter(|turn| *turn != 0.);
        // A title that is too long goes on in another line; one that someone moved has no more than the room right of it.
        let from = placed(chart, "title", [0.; 4], (width, height))[0];
        // It has four fifths of the chart's width with its margins, wherever it stands (Excel 16.0.20729, dc-zjsg.6). Its
        // letters are 5% narrower than those of `WIDTHS`, 2% more than `wrapped` allows for.
        let size = set_pixels(chart, "title", pixels);
        let title = &wrapped(title, size, ((width * 0.8 - 8.) * 1.02).min(width - from - 12.));
        let ((wide, _), (_, more)) = (lines(title, size), lines(title, pixels));
        let high = pixels + more + 6.;
        let [x, y, ..] = placed(chart, "title", [(width - wide) / 2. - 6., 7., wide + 12., high], (width, height));
        note("title", [x, y, wide + 12., high]);
        behind(&mut svg, chart, "title", (x, y), (wide + 12., high), turn.unwrap_or(0.));
        let (middle, y) = (x + 6. + wide / 2., y + 3. + pixels * 0.86 + more / 2.);
        let _ = write!(
            svg,
            "<text data-dnacalc=\"chart-title\" data-chart-text=\"title\" x=\"{middle:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"{pixels:.2}\" font-weight=\"{}\"{} fill=\"{TEXT}\">{}</text>",
            y,
            if chart.title_bold { "700" } else { "400" },
            turn.map(|turn| format!(" transform=\"rotate({turn:.1} {middle:.1} {:.1})\"", y - pixels * 0.36)).unwrap_or_default(),
            escape(title)
        );
        if chart.title_over { over = svg.split_off(before) } else { top = pixels * LINE + more + 26.67 }
    }
    if !calc_host::chart::axes_associated(chart) {
        axis_notice(
            &mut svg,
            &Area {
                left: 0.,
                top: 0.,
                right: width,
                bottom: height,
                names: 0.,
            },
            "Unassociated chart axes are preserved but not drawn here (dc-zjsg)",
        );
        svg.push_str("</svg>");
        return text_colour(svg, chart);
    }
    let rings = chart.plots.len() > 1 && chart.plots.iter().all(|plot| matches!(plot.kind, ChartKind::Pie | ChartKind::Doughnut));
    if chart.plots.len() > 1 && !rings && !combination_drawn(chart) {
        let _ = write!(
            svg,
            "<text data-dnacalc=\"chart-notice\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{TEXT}\">Combination chart preserved; its plots are not drawn here</text></svg>",
            width / 2.,
            height / 2.
        );
        return text_colour(svg, chart);
    }
    let cached = chart.plots.iter().flat_map(|p| &p.series).any(|s| s.cached);
    if cached {
        let _ = write!(
            svg,
            "<desc data-dnacalc=\"chart-cache\">Includes saved chart values</desc>"
        );
    }
    let Some(plot) = chart.plots.first() else {
        svg.push_str("</svg>");
        return text_colour(svg, chart);
    };
    // A pie with a doughnut lists its series, and so does one of a single color per series; a pie or doughnut alone
    // its slices.
    let pie = chart.plots.len() == 1 && plot.vary_colors && matches!(plot.kind, ChartKind::Pie | ChartKind::Doughnut);
    // The legend's entries: the series, or the points where each has its own color.
    let varies = varied(chart, plot, baseline);
    let beside = !matches!(chart.legend.as_deref(), Some("t" | "b"));
    // Areas come first, then columns, lines and scatters, and of one kind the plot on the secondary axes last.
    let mut plots: Vec<&PlotView> = chart.plots.iter().collect();
    plots.sort_by_key(|plot| (drawing_rank(&plot.kind), on_secondary(chart, plot)));
    let listed: Vec<(&PlotView, &calc_host::chart::SeriesView)> = plots
        .into_iter()
        .flat_map(|plot| {
            let mut series: Vec<_> = plot.series.iter().take(baseline.unwrap_or(usize::MAX)).collect();
            if listed_backwards(plot, beside) {
                series.reverse();
            }
            series.into_iter().map(move |series| (plot, series))
        })
        .collect();
    let mut entries: Vec<(String, String)> = if pie || varies {
        let series = plot.series.first();
        let count = series.map_or(0, |s| s.values.len());
        (0..count)
            .map(|j| {
                let name = series
                    .and_then(|s| s.categories.get(j).cloned().flatten())
                    .map(|v| text_of(&v))
                    .unwrap_or_else(|| (j + 1).to_string());
                (
                    name,
                    if let Some(series) = series.filter(|_| varies) {
                        point_paint(series, j).and_then(|paint| paint.fill.clone()).unwrap_or_else(|| point_color(chart, series, j, true))
                    } else if let Some(fill) = series.and_then(|s| point_paint(s, j)?.fill.clone()) {
                        fill
                    } else if plot.vary_colors && !series.is_some_and(|s| s.explicit_color) {
                        calc_host::chart::automatic_colour(&chart.palette, j, count + usize::from(plot.second.is_some()))
                    } else {
                        series.map(|s| s.color.clone()).unwrap_or_default()
                    },
                )
            })
            .collect()
    } else if plot.kind == ChartKind::Waterfall {
        // Excel's waterfall lists what its colors say, whether or not a point has them.
        ["Increase", "Decrease", "Total"].iter().enumerate()
            .map(|(at, name)| ((*name).to_owned(), chart.palette[at % chart.palette.len()].clone())).collect()
    } else if matches!(plot.kind, ChartKind::Treemap | ChartKind::Sunburst) {
        // A hierarchy lists its branches.
        plot.series.first().map(crate::hierarchy::hierarchy).unwrap_or_default().into_iter().enumerate()
            .map(|(at, branch)| (branch.name, chart.palette[at % chart.palette.len()].clone())).collect()
    } else {
        listed.iter().map(|(_, s)| (s.name.clone(), s.color.clone())).collect()
    };
    // Trendlines follow what they are fitted to, each under the name Excel gives it.
    let trends_from = entries.len();
    if !pie && !varies {
        entries.extend(listed.iter().flat_map(|(_, series)| {
            series.trendlines.iter().map(|(line, color)| (trendline_name(line, &series.name), trendline_stroke(line, color)))
        }));
    }
    // The key of a line is a line, with the series' marker; of all else a square in its fill.
    let keys: Vec<Option<&calc_host::chart::SeriesView>> = if pie {
        vec![None; entries.len()]
    } else {
        let key = |(plot, series): &(&PlotView, &'_ _)| -> bool {
            let series: &calc_host::chart::SeriesView = series;
            matches!(plot.kind, ChartKind::Line | ChartKind::Scatter | ChartKind::Stock)
                || plot.kind == ChartKind::Radar && plot.style.as_deref() != Some("filled")
                || series.paint.no_fill
        };
        if varies {
            vec![listed.first().filter(|entry| key(entry)).map(|(_, series)| *series); entries.len()]
        } else {
            listed.iter().map(|entry| key(entry).then_some(entry.1)).collect()
        }
    };
    // An entry that was taken out of the legend goes with its key. Entries have the numbers of their series, or of the
    // points, and those of trendlines follow.
    let number_of = |entry: usize| match listed.get(entry).filter(|_| !pie && !varies) {
        Some((_, series)) => chart.plots.iter().flat_map(|plot| &plot.series).position(|one| std::ptr::eq(one, *series)).unwrap_or(entry),
        None => entry,
    };
    let shown: Vec<usize> = (0..entries.len()).filter(|entry| !chart.legend_hidden.contains(&(number_of(*entry) as u32))).collect();
    // Room for the longest key: a line with its marker, or a square.
    let key_width = if entries.len() > trends_from || keys.iter().flatten().any(|series| !series.paint.no_line && !series.paint.no_fill) { 27. } else { 7. };
    let key = |entry: usize, color: &str, middle: f64| match keys.get(entry).copied().flatten() {
        _ if entry >= trends_from => {
            format!("<line x1=\"1\" y1=\"{middle:.1}\" x2=\"{key_width}\" y2=\"{middle:.1}\" {color}/>")
        }
        Some(series) if series.paint.no_fill && series.marker.is_none() => {
            format!("<rect x=\"0\" y=\"{:.1}\" width=\"7\" height=\"7\" {}/>", middle - 3.5, filled(&calc_host::chart::PaintView { shadow: None, ..series.paint.clone() }, None, color))
        }
        Some(series) => {
            let mut key = String::new();
            if let Some(stroke) = line_stroke(chart, series, color) {
                let _ = write!(key, "<line x1=\"0\" y1=\"{middle:.1}\" x2=\"{key_width}\" y2=\"{middle:.1}\" {stroke}/>");
            }
            if let Some(marker) = &series.marker {
                let mut small = series.clone();
                small.points.clear();
                small.marker = Some(calc_host::chart::MarkerView { size: marker.size.min(8.), ..marker.clone() });
                key.push_str(&marker_svg(chart, &small, varies, if varies { entry } else { 0 }, key_width / 2., middle).replace(" data-dnacalc=\"chart-mark\"", ""));
                key.push_str("/>");
            }
            key
        }
        // The key of a point that stands below zero has the paint it has there.
        None => {
            let below = varies.then(|| negative_paint(&plot.series[0], entry)).flatten();
            // A series' key has its gradient, but not its outline.
            let whole = listed.get(entry).filter(|_| !pie && !varies).and_then(|(_, series)| series.paint.gradient.as_ref());
            let paint = match (below, whole) {
                (Some(paint), _) => filled(paint, Some(paint), color),
                (None, Some(gradient)) => format!("fill=\"{}\"", gradient_fill(gradient)),
                (None, None) => format!("fill=\"#{color}\""),
            };
            // The key of a bubble is round.
            let rounding = if plot.kind == ChartKind::Bubble { " rx=\"3.5\"" } else { "" };
            format!("<rect x=\"0\" y=\"{:.1}\" width=\"{key_width}\" height=\"7\"{rounding} {paint}/>", middle - 3.5)
        }
    };
    let mut left = 10.;
    let mut right = width - 10.;
    let mut bottom = height - if cached { 26. } else { 10. };
    let (before, room) = (svg.len(), (left, top, right, bottom));
    if chart.legend.is_some() && !shown.is_empty() {
        let entries: Vec<&(String, String)> = shown.iter().map(|entry| &entries[*entry]).collect();
        let legend_pixels = element_pixels(chart, "legend");
        let position = match chart.legend.as_deref() {
            Some("l") => "l",
            Some("t") => "t",
            Some("b") => "b",
            Some("tr") => "tr",
            _ => "r",
        };
        // Bound the legend before laying out the plot. Long labels are clipped in their own
        // nested SVG, with the complete names retained in text and accessible descriptions.
        let horizontal = matches!(position, "t" | "b");
        let available_h = (bottom - top).max(1.);
        let max_h = if horizontal {
            available_h * 0.4
        } else {
            available_h
        };
        let max_w = if horizontal {
            (width - 20.).max(1.)
        } else {
            // Excel 16.0.20729: 81.4 of 240 points (dc-zjsg.6).
            width * 0.34
        };
        // One that someone sized fills that box, and one that is wider than it is high lists its entries in lines.
        let sized = chart.element_place.contains_key("legend")
            .then(|| placed(chart, "legend", [0.; 4], (width, height)))
            .filter(|[_, _, w, h]| *w >= 24. && *h >= 12.);
        let (horizontal, max_w, max_h) = sized.map_or((horizontal, max_w, max_h), |[_, _, w, h]| (w > h, w - 6., h));
        let _ = write!(
            svg,
            "<desc data-dnacalc=\"chart-legend-description\">Legend: {}</desc>",
            escape(
                &entries
                    .iter()
                    .map(|(n, _)| n.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        );
        let row_height = (legend_pixels * 1.5 + 2.).max(18.);
        let baseline = legend_pixels + 2.;
        if max_h >= row_height && max_w >= 24. {
            let size = set_pixels(chart, "legend", legend_pixels);
            let desired = entries
                .iter()
                .map(|(n, _)| lines(n, size).0 * 1.05 + key_width + 13.)
                .fold(if horizontal { 80. } else { 40. }, f64::max)
                .min(max_w);
            let rows = (max_h / row_height).floor().max(1.) as usize;
            let max_columns = (max_w / 80.).floor().max(1.) as usize;
            let columns = if horizontal {
                ((max_w / desired).floor().max(1.) as usize)
                    .max(entries.len().div_ceil(rows))
                    .min(max_columns)
            } else {
                entries.len().div_ceil(rows).min(max_columns).max(1)
            };
            let slot = (if horizontal {
                max_w / columns as f64
            } else {
                desired.min(max_w / columns as f64)
            })
            .max(1.);
            // On top or below, entries that fit on one line stand together in the middle.
            let widths: Vec<f64> = entries.iter().map(|(name, _)| lines(name, size).0 * 1.05 + key_width + 14.).collect();
            // The place that a drag wrote is rounded, and the entries that fitted before still do.
            let slack = if sized.is_some() { 1. } else { 0. };
            let line = Some(widths.iter().sum::<f64>()).filter(|total| horizontal && *total <= max_w + slack);
            // In a single column a long name goes on in another line, and all entries have the height of the highest. Those
            // for which there is no room are left out, without a word (Excel 16.0.20729, dc-zjsg.6).
            let words: Vec<String> = entries.iter().map(|(name, _)| {
                if columns == 1 && line.is_none() { wrapped(name, size, slot - key_width - 6.) } else { name.clone() }
            }).collect();
            let single = row_height;
            let row_height = single + words.iter().map(|name| lines(name, legend_pixels).1).fold(0., f64::max).min((max_h - single).max(0.));
            let rows = if line.is_some() { 1 } else { entries.len().div_ceil(columns).min((max_h / row_height).floor().max(1.) as usize).max(1) };
            let visible = if line.is_some() { entries.len() } else { entries.len().min(columns * rows) };
            let legend_w = slot * columns as f64;
            let legend_h = rows as f64 * row_height;
            let own_x = match position {
                "l" => {
                    left += legend_w + 6.;
                    10.
                }
                "t" | "b" => line.map_or(10., |total| ((width - total) / 2.).max(10.)),
                _ => {
                    right = width - legend_w - 6.;
                    right + 6.
                }
            };
            let own_y = match position {
                "t" => {
                    let y = top;
                    top += legend_h + 6.;
                    y
                }
                "b" => {
                    bottom -= legend_h + 6.;
                    bottom + 6.
                }
                "tr" => top,
                _ => top + (available_h - legend_h).max(0.) / 2.,
            };
            let own = [own_x - 4., own_y - 1., line.unwrap_or(legend_w) + 6., legend_h + 2.];
            let [box_x, box_y, box_w, box_h] = placed(chart, "legend", own, (width, height));
            note("legend", [box_x, box_y, box_w, box_h]);
            // The entries stand in the middle of a box that is larger than they need.
            let (x, y) = (box_x + 4. + ((box_w - own[2]) / 2.).max(0.) * f64::from(u8::from(line.is_some())), box_y + 1. + ((box_h - own[3]) / 2.).max(0.));
            behind(&mut svg, chart, "legend", (box_x, box_y), (box_w, box_h), 0.);
            for (i, ((name, color), words)) in entries.iter().zip(&words).take(visible).enumerate() {
                let col = if horizontal { i % columns } else { i / rows };
                let row = if horizontal { i / columns } else { i % rows };
                let (x, y, slot) = match line {
                    Some(_) => (x + widths[..i].iter().sum::<f64>(), y, widths[i]),
                    None => (x + col as f64 * slot, y + row as f64 * row_height, slot),
                };
                let (number, middle) = (number_of(shown[i]), baseline - legend_pixels * 0.32);
                note(&format!("legend-entry:{number}"), [x, y, (key_width + 4. + lines(words, size).0).min(slot), row_height]);
                note(&format!("legend-key:{number}"), [x, y + middle - 3.5, key_width, 7.]);
                let _ = write!(
                    svg,
                    "<g data-dnacalc=\"chart-legend\" data-position=\"{position}\" data-entry=\"{}\" aria-label=\"{}\"><svg x=\"{x:.1}\" y=\"{y:.1}\" width=\"{slot:.1}\" height=\"{row_height:.1}\" overflow=\"hidden\">{}<text data-chart-text=\"legend\"{} x=\"{:.0}\" y=\"{baseline:.1}\" fill=\"{TEXT}\">{}</text></svg></g>",
                    number,
                    escape(name),
                    key(shown[i], color, middle),
                    Some(number).filter(|entry| chart.element_text.contains_key(&format!("legend-entry:{entry}")))
                        .map_or_else(String::new, |entry| format!(" data-chart-entry=\"{entry}\"")),
                    key_width + 4.,
                    line_spans(words, key_width + 4.)
                );
            }
        }
    }
    if chart.legend_over {
        over.push_str(&svg.split_off(before));
        (left, top, right, bottom) = room;
    }
    if !pie {
        // Reserve a strip for each associated axis title, outside the tick labels.
        // The precise Excel text metrics are not modelled here.
        for axis in chart.axes.iter().filter(|axis| !axis.deleted) {
            let Some(title) = axis.title.as_deref().filter(|s| !s.is_empty()) else { continue };
            if !chart.plots.iter().any(|plot| plot.axis_ids.contains(&axis.id)) {
                continue;
            }
            let target = format!("axis-title:{}", axis.id);
            let pixels = element_pixels(chart, &target);
            let k = pixels / 11.;
            let own = turned(chart, &target);
            let across = own.map_or(matches!(axis.position.as_deref(), Some("t" | "b")), |turn| turn.abs() < 45.);
            let size = set_pixels(chart, &target, pixels);
            let title = &wrapped(title, size, if across { width } else { height } - 8.);
            let ((wide, _), (_, more)) = (lines(title, size), lines(title, pixels));
            // A title that lies takes its width beside the plot, one that stands its length above or below it.
            let lying = own.is_some_and(|turn| turn.abs() < 45.);
            let standing = own.is_some_and(|turn| turn.abs() >= 45.);
            let (x, y, rotation) = match axis.position.as_deref() {
                Some("l") if lying && right - left > 80. + wide => {
                    let x = left + wide / 2. + 4.;
                    left += wide + 8.;
                    (x, (top + bottom) / 2., 0)
                }
                Some("r") if lying && right - left > 80. + wide => {
                    let x = right - wide / 2. - 4.;
                    right -= wide + 8.;
                    (x, (top + bottom) / 2., 0)
                }
                Some("t") if standing && bottom - top > 80. + wide => {
                    let y = top + wide / 2. + 4.;
                    top += wide + 8.;
                    ((left + right) / 2., y, 0)
                }
                Some("b") if standing && bottom - top > 80. + wide => {
                    let y = bottom - wide / 2. - 4.;
                    bottom -= wide + 8.;
                    ((left + right) / 2., y, 0)
                }
                Some("l") if right - left > 80. => {
                    let x = left + 11. * k + more / 2.;
                    left += 20. * k + more;
                    (x, (top + bottom) / 2., -90)
                }
                Some("r") if right - left > 80. => {
                    let x = right - 7. * k - more / 2.;
                    right -= 20. * k + more;
                    (x, (top + bottom) / 2., 90)
                }
                Some("t") if bottom - top > 80. => {
                    let y = top + 12. * k + more / 2.;
                    top += 20. * k + more;
                    ((left + right) / 2., y, 0)
                }
                Some("b") if bottom - top > 80. => {
                    let y = bottom - 3. * k - more / 2.;
                    bottom -= 20. * k + more;
                    ((left + right) / 2., y, 0)
                }
                _ => continue,
            };
            let rotation = own.unwrap_or(f64::from(rotation));
            // The box around the text as it stands turned.
            let (half_w, half_h, middle) = (wide / 2. + 4., pixels * 0.675 + more / 2., y - pixels * 0.325);
            let (sin, cos) = (rotation.to_radians().sin().abs(), rotation.to_radians().cos().abs());
            // The text turns around its foot in the middle.
            let (centre_x, centre_y) = (x + rotation.to_radians().sin() * (y - middle), y - rotation.to_radians().cos() * (y - middle));
            let (box_w, box_h) = (2. * (half_w * cos + half_h * sin), 2. * (half_w * sin + half_h * cos));
            let own = [centre_x - box_w / 2., centre_y - box_h / 2., box_w, box_h];
            let [to_x, to_y, ..] = placed(chart, &target, own, (width, height));
            note(&target, [to_x, to_y, box_w, box_h]);
            let (x, y) = (x + to_x - own[0], y + to_y - own[1]);
            behind(&mut svg, chart, &target, (x - wide / 2. - 4., y - pixels - more / 2.), (wide + 8., pixels * 1.35 + more), rotation);
            let _ = write!(svg,
                "<text data-dnacalc=\"chart-axis-title\" data-chart-text=\"axis-title:{}\" data-axis=\"{}\" x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"middle\" transform=\"rotate({rotation} {x:.1} {y:.1})\" fill=\"{TEXT}\">{}</text>",
                axis.id, axis.id, escape(title));
        }
        // What an axis counts in stands at its end, inside of its title.
        for axis in chart.axes.iter().filter(|axis| !axis.deleted && axis.display_unit_label) {
            let Some((_, name)) = display_unit(Some(axis)) else { continue };
            let pixels = element_pixels(chart, &format!("axis:{}", axis.id));
            let wide = text_width(&name, pixels);
            let (x, y, rotation) = match axis.position.as_deref() {
                Some("l") if right - left > 80. => {
                    left += pixels * 1.6;
                    (left - pixels * 0.6, top + wide / 2., -90)
                }
                Some("r") if right - left > 80. => {
                    right -= pixels * 1.6;
                    (right + pixels * 0.6, top + wide / 2., 90)
                }
                Some("t") if bottom - top > 80. => {
                    top += pixels * 1.6;
                    (right - wide / 2., top - pixels * 0.4, 0)
                }
                Some("b") if bottom - top > 80. => {
                    bottom -= pixels * 1.6;
                    (right - wide / 2., bottom + pixels * 1.2, 0)
                }
                _ => continue,
            };
            let _ = write!(svg,
                "<text data-dnacalc=\"chart-axis-unit\" data-chart-text=\"axis:{}\" x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"middle\" transform=\"rotate({rotation} {x:.1} {y:.1})\" fill=\"{TEXT}\">{}</text>",
                axis.id, escape(&name));
        }
    }
    let table = chart.data_table.as_ref()
        .filter(|_| chart.plots.iter().all(|plot| matches!(plot.kind, ChartKind::Column | ChartKind::Bar | ChartKind::Line | ChartKind::Area | ChartKind::Stock)))
        .map(|table| {
            let rows = chart.plots.iter().flat_map(|plot| {
                let mut series: Vec<_> = plot.series.iter().take(baseline.unwrap_or(usize::MAX)).collect();
                if listed_backwards(plot, true) {
                    series.reverse();
                }
                series
            }).map(|series| {
                let at = listed.iter().position(|(_, one)| std::ptr::eq(*one, series)).unwrap_or(0);
                (series, key(at, &series.color, 0.))
            }).collect();
            Table::new(chart, table, rows, key_width, (right - left) * 0.4)
        });
    let own = table.is_some().then(|| over_table(chart));
    let chart = own.as_ref().unwrap_or(chart);
    let plot = &chart.plots[0];
    // Names that are not shown leave six pixels under the plot.
    let bars = plot.kind == ChartKind::Bar;
    let area = Area {
        left,
        top,
        right,
        bottom: table.as_ref().map_or(bottom, |table| (bottom - table.height() + if bars { -TABLE_APART } else { 6. }).max(top + 1.)),
        names: table.as_ref().map_or(0., |table| table.names),
    };
    let draw = |svg: &mut String, area: Area| -> Option<[f64; 3]> {
        let mut frame = None;
        if rings {
            // Each has the full size, in the order of the file.
            let mut offset = 0;
            for (i, plot) in chart.plots.iter().enumerate() {
                let _ = write!(svg, "<g data-plot=\"{i}\">");
                pie_marks(svg, chart, plot, &area, offset);
                svg.push_str("</g>");
                offset += plot.series.len();
            }
        } else if chart.plots.len() > 1 {
            match combination_layouts(chart, area) {
                Ok(layouts) => {
                    // Of two plots of one kind, the one on the secondary axes is on top.
                    let mut order: Vec<usize> = (0..chart.plots.len()).collect();
                    order.sort_by_key(|&i| (drawing_rank(&chart.plots[i].kind), on_secondary(chart, &chart.plots[i])));
                    if let Some(first) = layouts.first() {
                        let (from, to) = match first {
                            PlotLayout::Category(l) => ((l.x0, l.y0), (l.x1, l.y1)),
                            PlotLayout::Scatter(l) => ((l.x0, l.y0), (l.x1, l.y1)),
                        };
                        plot_background(svg, chart, from, to);
                        frame = Some([from.0, to.0, to.1]);
                    }
                    for i in order {
                        let p = &chart.plots[i];
                        let _ = write!(svg, "<g data-plot=\"{i}\">");
                        match layouts[i] {
                            PlotLayout::Category(layout) => category_marks(svg, chart, p, area, Some(layout), None, &mut None),
                            PlotLayout::Scatter(layout) => scatter_marks(svg, chart, p, area, Some(layout)),
                        }
                        svg.push_str("</g>");
                    }
                }
                Err(message) => axis_notice(svg, &area, &message),
            }
        } else {
            match &plot.kind {
                ChartKind::Pie | ChartKind::Doughnut => {
                    pie_marks(svg, chart, plot, &area, 0);
                }
                ChartKind::Scatter | ChartKind::Bubble => scatter_marks(svg, chart, plot, area, None),
                ChartKind::Radar => radar_marks(svg, chart, plot, area),
                ChartKind::Waterfall => waterfall_marks(svg, chart, plot, area),
                ChartKind::Funnel => funnel_marks(svg, chart, plot, area),
                ChartKind::BoxWhisker => box_marks(svg, chart, plot, area),
                ChartKind::Histogram => histogram_marks(svg, chart, plot, area),
                ChartKind::Surface => surface_marks(svg, chart, plot, area),
                ChartKind::Treemap => treemap_marks(svg, chart, plot, area),
                ChartKind::Sunburst => sunburst_marks(svg, chart, plot, area),
                ChartKind::Column | ChartKind::Bar | ChartKind::Line | ChartKind::Area | ChartKind::Stock => {
                    category_marks(svg, chart, plot, area, None, baseline, &mut frame);
                }
                ChartKind::Other(kind) if kind.starts_with("cx:") => {
                    let _ = write!(
                        svg,
                        "<text data-dnacalc=\"chart-notice\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{TEXT}\">An Excel 2016 {} chart is preserved but not drawn here (dc-zjsg.6)</text>",
                        width / 2.0,
                        height / 2.0,
                        escape(&kind[3..])
                    );
                }
                ChartKind::Other(kind) => {
                    let _ = write!(
                        svg,
                        "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{TEXT}\">A {} is not drawn here</text>",
                        width / 2.0,
                        height / 2.0,
                        escape(kind)
                    );
                }
            }
        }
        frame
    };
    let area = plot_place(chart, area, (width, height), |area| {
        draw(&mut String::new(), area);
    });
    let frame = draw(&mut svg, area);
    // A pie is all of its plot.
    let pie = matches!(plot.kind, ChartKind::Pie | ChartKind::Doughnut).then(|| PLACES.with_borrow_mut(|places| places.remove("pie"))).flatten();
    note("plot", pie.unwrap_or([area.left, area.top, area.right - area.left, area.bottom - area.top]));
    if let (Some(table), Some([x0, x1, low])) = (&table, frame) {
        // The numbers of bars stand between the plot and the table.
        table.draw(&mut svg, chart, [x0, x1, if bars { area.bottom + TABLE_APART } else { low }]);
    }
    svg.push_str(&over);
    svg.push_str("</svg>");
    text_colour(svg, chart)
}

#[derive(Clone, Copy)]
struct Area {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    /// The room left of the plot for the names in the table under it.
    names: f64,
}

/// The room between the numbers under a bar chart and its data table, in pixels.
const TABLE_APART: f64 = 14.5;

/// Whether a legend, or a data table, names the last series of `plot` first. The table and a legend `beside` the plot
/// list a stack as it lies, the last one on top; clustered bars are listed as they lie everywhere (Excel 16.0.20625,
/// dc-zjsg.6).
fn listed_backwards(plot: &PlotView, beside: bool) -> bool {
    match plot.kind {
        ChartKind::Bar => !plot.stacked,
        ChartKind::Column | ChartKind::Line | ChartKind::Area => beside && plot.stacked,
        _ => false,
    }
}

/// The table under a plot: a row with the names of the categories and one for each series, which begins with the
/// series' name left of the plot. Its rows have the heights of Excel's at 9 and 14 points (dc-zjsg.6).
struct Table<'a> {
    table: &'a calc_host::chart::ChartDataTable,
    /// Each series with its legend key, where the table shows them.
    rows: Vec<(&'a calc_host::chart::SeriesView, String)>,
    key_width: f64,
    pixels: f64,
    row: f64,
    /// The height of the row of names, which is lower, and more so under bars.
    head: f64,
    /// The room its first column takes.
    names: f64,
}
impl<'a> Table<'a> {
    fn new(
        chart: &'a ChartView,
        table: &'a calc_host::chart::ChartDataTable,
        rows: Vec<(&'a calc_host::chart::SeriesView, String)>,
        key_width: f64,
        most: f64,
    ) -> Self {
        let pixels = table.text.size.filter(|n| (100..=40900).contains(n)).map_or_else(|| font_pixels(chart), |n| f64::from(n) / 100. * 96. / 72.);
        let key_width = if table.keys { key_width + 4. } else { 0. };
        let widest = rows.iter().map(|(series, _)| text_width(&series.name, pixels)).fold(0., f64::max);
        let bars = chart.plots.iter().any(|plot| plot.kind == ChartKind::Bar);
        let head = pixels * 1.35 + if bars { -1.7 } else { 1.8 };
        Self { table, rows, key_width, pixels, row: pixels * 1.16 + 5.3, head, names: (widest + key_width + 10.).min(most) }
    }
    fn height(&self) -> f64 {
        self.head + self.row * self.rows.len() as f64
    }
    /// Draws it under the plot from `x0` to `x1`, whose lower edge is `top`.
    fn draw(&self, svg: &mut String, chart: &ChartView, [x0, x1, top]: [f64; 3]) {
        let count = self.rows.iter().map(|(series, _)| series.values.len()).max().unwrap_or(0).max(1);
        let band = (x1 - x0) / count as f64;
        let (left, bottom) = (x0 - self.names, top + self.height());
        let look = text_look(&self.table.text);
        let fitted = |text: String, room: f64| shortened(text, ((room - 4.) / (self.pixels * 0.5)).max(1.) as usize);
        let names = top + self.head;
        let middle = |row: usize| names + self.row * (row as f64 + 0.5) + self.pixels * 0.35;
        let _ = write!(svg, "<g data-dnacalc=\"chart-data-table\">");
        let paint = &self.table.paint;
        if !paint.no_line {
            let mut d = String::new();
            if self.table.horizontal {
                for row in 0..self.rows.len() {
                    let _ = write!(d, "M{left:.1} {:.1}H{x1:.1}", names + self.row * row as f64);
                }
            }
            if self.table.vertical {
                for column in 0..count {
                    let _ = write!(d, "M{:.1} {top:.1}V{bottom:.1}", x0 + band * column as f64);
                }
            }
            if self.table.outline {
                let _ = write!(d, "M{x0:.1} {top:.1}H{x1:.1}V{bottom:.1}H{left:.1}V{names:.1}H{x0:.1}Z");
            }
            let color = paint.line.as_ref().unwrap_or(&chart.defaults.axis);
            let width = paint.width.map_or(chart.defaults.grid_width, |emu| f64::from(emu) / 9525.);
            if !d.is_empty() {
                let _ = write!(svg, "<path d=\"{d}\" fill=\"none\" stroke=\"#{}\"{}{}/>", escape(color), thickness(width), dashes(paint.dash.as_deref(), width));
            }
        }
        let categories = self.rows.iter().map(|(series, _)| &series.categories).find(|categories| !categories.is_empty());
        for column in 0..count {
            let name = categories.and_then(|names| names.get(column)).cloned().flatten().map_or_else(|| (column + 1).to_string(), |name| text_of(&name));
            let x = x0 + band * (column as f64 + 0.5);
            let _ = write!(svg, "<text data-dnacalc=\"chart-table-name\" x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\"{look}>{}</text>", top + self.head / 2. + self.pixels * 0.35, escape(&fitted(name, band)));
        }
        for (at, (series, key)) in self.rows.iter().enumerate() {
            let y = middle(at);
            if self.table.keys {
                let _ = write!(svg, "<g transform=\"translate({:.1} {:.1})\">{key}</g>", left + 4., y - self.pixels * 0.35);
            }
            let room = self.names - self.key_width - 4.;
            let _ = write!(svg, "<text data-dnacalc=\"chart-table-series\" x=\"{:.1}\" y=\"{y:.1}\"{look}>{}</text>", left + 4. + self.key_width, escape(&fitted(series.name.clone(), room)));
            for (column, value) in series.values.iter().enumerate() {
                let Some(value) = value else { continue };
                // As its cell shows it, where its number format is known.
                let text = series.label_values.get(column).cloned().flatten().unwrap_or_else(|| label(*value, 0.));
                let _ = write!(svg, "<text data-dnacalc=\"chart-table-value\" x=\"{:.1}\" y=\"{y:.1}\" text-anchor=\"middle\"{look}>{}</text>", x0 + band * (column as f64 + 0.5), escape(&fitted(text, band)));
            }
        }
        svg.push_str("</g>");
    }
}
/// The chart over its data table: the table names the categories of upright plots, which stand in the middle of its
/// columns.
fn over_table(chart: &ChartView) -> ChartView {
    let mut chart = chart.clone();
    let upright: Vec<u32> = chart.plots.iter().filter(|plot| plot.kind != ChartKind::Bar).flat_map(|plot| plot.axis_ids.clone()).collect();
    for axis in &mut chart.axes {
        if axis.kind == "valAx" {
            axis.cross_between = Some("between".into());
        } else if upright.contains(&axis.id) {
            (axis.tick_labels_hidden, axis.major_tick, axis.minor_tick) = (true, None, None);
        }
    }
    chart
}

/// The points (in data units) of a series' trendline over its points `xy`, from `low` to `high` along x: a least-squares
/// fit of its kind (linear, exponential, logarithmic, power, a polynomial of its order) or a moving average of its
/// period, as Excel draws one (dc-zjsg.6). `None` when the data does not admit the fit (too few points, or zero or
/// negative values a logarithm needs).
fn trendline_points(t: &calc_host::ChartTrendline, xy: &[(f64, f64)], low: f64, high: f64) -> Option<Vec<(f64, f64)>> {
    let number = |v: &Option<String>| v.as_deref().and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
    let (low, high) = (low - number(&t.backward).unwrap_or(0.0), high + number(&t.forward).unwrap_or(0.0));
    if t.kind == "movingAvg" {
        let period = t.period.unwrap_or(2).max(2) as usize;
        if xy.len() < period {
            return None;
        }
        return Some((period - 1..xy.len()).map(|i| (xy[i].0, xy[i + 1 - period..=i].iter().map(|p| p.1).sum::<f64>() / period as f64)).collect());
    }
    let fitted = calc_host::trendline::Fitted::new(t, xy)?;
    if fitted.straight() {
        return Some(vec![(low, fitted.at(low)), (high, fitted.at(high))]);
    }
    let from = if fitted.above_zero() { low.max(f64::MIN_POSITIVE) } else { low };
    Some((0..=64).map(|i| from + (high - from) * i as f64 / 64.0).map(|x| (x, fitted.at(x))).filter(|p| p.1.is_finite()).collect())
}

/// One error bar from `from` to `to` (pixels), along x when `across`, with end caps of `cap` pixels.
fn error_bar_svg(svg: &mut String, series: usize, point: usize, from: (f64, f64), to: (f64, f64), cap: Option<f64>, bars: &calc_host::ChartErrorBars) {
    let paint = &bars.paint;
    if paint.no_line {
        return;
    }
    let _ = write!(
        svg,
        "<path data-dnacalc=\"chart-error-bar\" data-series=\"{series}\" data-point=\"{point}\" d=\"M{:.1} {:.1}L{:.1} {:.1}",
        from.0, from.1, to.0, to.1
    );
    if let Some(cap) = cap {
        let across = (from.1 - to.1).abs() < 1e-9;
        for (x, y) in [from, to] {
            if across {
                let _ = write!(svg, "M{x:.1} {:.1}L{x:.1} {:.1}", y - cap, y + cap);
            } else {
                let _ = write!(svg, "M{:.1} {y:.1}L{:.1} {y:.1}", x - cap, x + cap);
            }
        }
    }
    let width = paint.width.map_or(1., |emu| f64::from(emu) / 9525.);
    let _ = write!(svg, "\" fill=\"none\" stroke=\"#{}\" stroke-width=\"{width:.2}\"{}/>", paint.line.as_deref().unwrap_or("000000"), dashes(paint.dash.as_deref(), width));
}

/// The name of a trendline in the legend.
fn trendline_name(line: &calc_host::ChartTrendline, series: &str) -> String {
    if let Some(name) = &line.name {
        return name.clone();
    }
    let kind = match line.kind.as_str() {
        "exp" => "Expon.".to_owned(),
        "log" => "Log.".to_owned(),
        "poly" => "Poly.".to_owned(),
        "power" => "Power".to_owned(),
        "movingAvg" => format!("{} per. Mov. Avg.", line.period.unwrap_or(2)),
        _ => "Linear".to_owned(),
    };
    format!("{kind} ({series})")
}

const TRENDLINE_STROKE: &str = "stroke-width=\"2\" stroke-dasharray=\"0 4\" stroke-linecap=\"round\"";

/// How a trendline's line is drawn. One that states nothing is dotted and 1.5 points wide.
fn trendline_stroke(line: &calc_host::ChartTrendline, color: &str) -> String {
    let paint = &line.paint;
    if paint.no_line {
        return "stroke=\"none\"".into();
    }
    if *paint == Default::default() || paint.width == Some(19_050) && paint.dash.as_deref() == Some("sysDot") {
        return format!("stroke=\"#{color}\" {TRENDLINE_STROKE}");
    }
    let width = paint.width.map_or(1., |emu| f64::from(emu) / 9525.);
    let cap = if paint.dash.as_deref() == Some("sysDot") { " stroke-linecap=\"round\"" } else { "" };
    format!("stroke=\"#{color}\" stroke-width=\"{width:.2}\"{}{cap}", dashes(paint.dash.as_deref(), width))
}

/// The equation and the R² of a trendline over its last point, within `right`.
fn trendline_label(out: &mut String, chart: &ChartView, line: &calc_host::ChartTrendline, xy: &[(f64, f64)], drawn: &[(f64, f64)], right: f64) {
    if !line.shows_equation && !line.shows_r_squared {
        return;
    }
    let (Some(fitted), Some((x, y))) = (calc_host::trendline::Fitted::new(line, xy), drawn.last()) else { return };
    let lines = fitted.label(line, &chart.format_profile, chart.date_system);
    let pixels = font_pixels(chart);
    let wide = lines.iter().map(|line| text_width(&line.iter().map(|(text, _)| text.as_str()).collect::<String>(), pixels)).fold(0., f64::max);
    let x = x.min(right - wide / 2. - 2.);
    let top = y - pixels * (1.25 * lines.len() as f64 - 0.65);
    for (at, line) in lines.iter().enumerate() {
        let _ = write!(
            out, "<text data-dnacalc=\"chart-trendline-label\" x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{TEXT}\">", top + at as f64 * pixels * 1.25
        );
        let mut raised = false;
        for (text, up) in line {
            let shift = match (raised, *up) { (false, true) => -0.35 * pixels, (true, false) => 0.35 * pixels, _ => 0. };
            let size = if *up { format!(" font-size=\"{:.1}\"", pixels * 0.7) } else { String::new() };
            let _ = write!(out, "<tspan dy=\"{shift:.1}\"{size}>{}</tspan>", escape(text));
            raised = *up;
        }
        out.push_str("</text>");
    }
}

/// A trendline's path in the plot: Excel's default look, a dotted line 1.5 points wide in the series' colour.
fn trendline_svg(svg: &mut String, (series, place): (usize, usize), line: &calc_host::ChartTrendline, colour: &str, points: &[(f64, f64)]) {
    let mut d = String::new();
    for (k, (x, y)) in points.iter().enumerate() {
        let _ = write!(d, "{}{x:.1} {y:.1} ", if k == 0 { "M" } else { "L" });
    }
    let _ = write!(
        svg,
        "<path data-dnacalc=\"chart-trendline\" data-series=\"{series}\" data-line=\"{place}\" d=\"{d}\" fill=\"none\" {}/>", trendline_stroke(line, colour)
    );
}

fn mark(svg: &mut String, series: usize, point: usize, value: f64) {
    let _ = write!(
        svg,
        " data-series=\"{series}\" data-point=\"{point}\" data-value=\"{value}\""
    );
}

#[derive(Clone, Copy)]
struct CategoryLayout {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    count: usize,
    offset: usize,
    secondary: bool,
    ticks: bool,
    /// This plot draws the names along the category axis, and the axis itself.
    names: bool,
}
/// A scatter plot's place in a combination.
#[derive(Clone, Copy)]
struct ScatterLayout {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    /// `None`: X counts the categories of the columns or lines beside it, 1 for the first.
    x: Option<calc_host::chart::ChartScale>,
    y: calc_host::chart::ChartScale,
    /// How far under the plot its X axis stands, below the X axis of another.
    under: f64,
    count: usize,
    /// The first and last category stand at the plot's edges.
    edges: bool,
    offset: usize,
    secondary: bool,
    ticks: [bool; 2],
}
enum PlotLayout {
    Category(CategoryLayout),
    Scatter(ScatterLayout),
}
fn is_scatter(plot: &PlotView) -> bool {
    matches!(plot.kind, ChartKind::Scatter | ChartKind::Bubble)
}
/// The axis a plot's categories or X values run along, and its value axis.
fn plot_axes<'a>(chart: &'a ChartView, plot: &PlotView) -> Result<[&'a calc_host::chart::ChartAxis; 2], String> {
    if is_scatter(plot) && let Ok(axes) = calc_host::chart::value_axes(&chart.axes, &plot.axis_ids, true) {
        return Ok([axes[0], axes[1]]);
    }
    let axes = calc_host::chart::value_axes(&chart.axes, &plot.axis_ids, false)?;
    let along = chart.axes.iter().find(|axis| axis.id != axes[0].id && plot.axis_ids.contains(&axis.id));
    Ok([along.ok_or("The plot has no category axis")?, axes[0]])
}
/// Excel draws area plots under column and bar plots, those under line plots and scatter plots on top, whatever order the
/// plots were made in (UI28 combos-created.xlsx).
fn drawing_rank(kind: &ChartKind) -> u8 {
    match kind {
        ChartKind::Area => 0,
        ChartKind::Column | ChartKind::Bar => 1,
        ChartKind::Scatter | ChartKind::Bubble => 3,
        _ => 2,
    }
}
fn on_secondary(chart: &ChartView, plot: &PlotView) -> bool {
    plot_axes(chart, plot).is_ok_and(|[_, value]| matches!(value.position.as_deref(), Some("r" | "t")))
}
/// Whether the plots of a chart can be drawn over each other: columns, lines, areas, stock and scatter plots on one or
/// two pairs of axes, and bars on a pair of their own, whose values run across.
fn combination_drawn(chart: &ChartView) -> bool {
    if !matches!(chart.axes.len(), 2 | 4)
        || chart.plots.iter().any(|plot| {
            plot.series.is_empty()
                || !matches!(
                    plot.kind,
                    ChartKind::Column | ChartKind::Bar | ChartKind::Line | ChartKind::Area | ChartKind::Stock | ChartKind::Scatter | ChartKind::Bubble
                )
        })
    {
        return false;
    }
    let mut sides = std::collections::BTreeMap::new();
    let mut shares = std::collections::BTreeMap::new();
    chart.plots.iter().all(|plot| {
        let Ok([_, value]) = plot_axes(chart, plot) else { return false };
        let side = value.position.as_deref().unwrap_or_default();
        // One value axis on each side, and an axis of shares holds shares alone.
        (if plot.kind == ChartKind::Bar { matches!(side, "b" | "t") } else { matches!(side, "l" | "r") })
            && *sides.entry(side).or_insert(value.id) == value.id
            && *shares.entry(value.id).or_insert(plot.percent) == plot.percent
    })
}
fn combination_layouts(chart: &ChartView, area: Area) -> Result<Vec<PlotLayout>, String> {
    use calc_host::chart::ChartScale;
    // UI28 midCat answers: with crossBetween absent, an area plot alone crosses at the category
    // edges but an area and a line plot together cross between categories. Three plots are unmeasured.
    if chart.plots.len() > 2
        && chart.plots.iter().any(|p| p.kind == ChartKind::Area)
        && chart.plots.iter().any(|p| plot_axes(chart, p).is_ok_and(|[_, value]| value.cross_between.is_none()))
    {
        return Err("Three-plot category crossing with an area is preserved but needs an Excel measurement before drawing (dc-zjsg)".into());
    }
    let axes = chart.plots.iter().map(|plot| plot_axes(chart, plot)).collect::<Result<Vec<_>, _>>()?;
    let extent = |axis: u32| {
        chart.plots.iter().zip(&axes).filter(|(plot, axes)| is_scatter(plot) && axes[0].id == axis)
            .map(|(plot, axes)| calc_host::chart::scatter_scale_ranges(plot, axes[0].log_base.is_some(), axes[1].log_base.is_some()).0)
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .unwrap_or((0., 0.))
    };
    // A value axis fits every plot on it.
    let value_scale = |axis: &calc_host::chart::ChartAxis| -> Result<ChartScale, String> {
        match chart.plots.iter().zip(&axes).find(|(plot, axes)| !is_scatter(plot) && axes[1].id == axis.id) {
            Some((plot, _)) => calc_host::chart::category_scale(chart, plot),
            None => {
                let plots: Vec<&PlotView> = chart.plots.iter().zip(&axes)
                    .filter(|(plot, axes)| is_scatter(plot) && axes[1].id == axis.id).map(|(plot, _)| plot).collect();
                calc_host::chart::scatter_scale(chart, &plots, axis)
            }
        }
    };
    let categories = chart.plots.iter().zip(&axes).find(|(plot, _)| !is_scatter(plot));
    // A scatter plot whose own X axis is deleted runs along the axis that is shown: the categories, or the X values
    // of the other scatter plots.
    let x_scale = |axis: &calc_host::chart::ChartAxis| -> Result<Option<ChartScale>, String> {
        if axis.kind != "valAx" || axis.deleted && categories.is_some() {
            return Ok(None);
        }
        let along = || axes.iter().map(|axes| axes[0]).filter(|other| other.kind == "valAx");
        let first = along().find(|other| !other.deleted);
        let shown = first.filter(|_| axis.deleted).unwrap_or(axis);
        let (mut low, mut high) = extent(shown.id);
        // The first X axis that is shown covers the plots of the deleted ones too.
        if first.is_none_or(|first| first.id == shown.id) {
            for other in along().filter(|other| other.deleted) {
                let (from, to) = extent(other.id);
                (low, high) = (low.min(from), high.max(to));
            }
        }
        calc_host::chart::chart_scale(low, high, Some(shown)).map(Some)
    };
    let label_width = |id: u32, scale: ChartScale| {
        numbers_wide(chart, id, &scale) + BESIDE_NUMBERS + tick_length(chart, id)
    };
    // Bars count their own categories, upwards.
    let count_of = |bars: bool| chart
        .plots
        .iter()
        .filter(|plot| !is_scatter(plot) && (plot.kind == ChartKind::Bar) == bars)
        .flat_map(|p| &p.series)
        .map(|s| s.values.len())
        .max()
        .unwrap_or(1)
        .max(1);
    let count = count_of(false);
    // A scatter that runs along the categories adds to them as far as its X values reach.
    let reach = chart.plots.iter().zip(&axes)
        .filter(|(plot, axes)| is_scatter(plot) && matches!(x_scale(axes[0]), Ok(None)))
        .flat_map(|(plot, _)| &plot.series)
        .flat_map(|series| calc_host::chart::scatter_x_values(series).into_iter().zip(&series.values).filter_map(|(x, y)| y.and(x)))
        .filter(|x| x.is_finite())
        .fold(0., f64::max);
    let count = count.max(reach.round().min(10_000.) as usize);
    // The plot whose category axis is shown names the categories, and that of the bars theirs.
    let names = [false, true].map(|bars| {
        chart.plots.iter().zip(&axes).position(|(plot, axes)| !is_scatter(plot) && (plot.kind == ChartKind::Bar) == bars && !axes[0].deleted)
    });
    let (mut left, mut right, mut top, mut bottom) = (4f64, BARE, 0f64, 6f64);
    let mut below: Vec<u32> = Vec::new();
    for (plot, axes) in chart.plots.iter().zip(&axes) {
        let value = axes[1];
        if !axis_named(chart, value.id) {
            continue;
        }
        let across = plot.kind == ChartKind::Bar;
        match (across, labels_far(chart, value.id, matches!(value.position.as_deref(), Some("r" | "t")))) {
            (false, true) => right = right.max(label_width(value.id, value_scale(value)?)),
            (false, false) => left = left.max(label_width(value.id, value_scale(value)?)),
            (true, true) => top = top.max(16. * axis_room(chart, value.id) + tick_length(chart, value.id)),
            (true, false) => bottom = bottom.max(16. * axis_room(chart, value.id) + tick_length(chart, value.id)),
        }
        if across {
            right = right.max(BARE + last_number_out(chart, value.id, &value_scale(value)?));
        }
        let along = axes[0];
        if is_scatter(plot) && along.kind == "valAx" && axis_named(chart, along.id) {
            let room = 18. * axis_room(chart, along.id) + tick_length(chart, along.id);
            if labels_far(chart, along.id, along.position.as_deref() == Some("t")) {
                top = top.max(room)
            } else if !below.contains(&along.id) {
                // A second one stands under the first.
                bottom = if below.is_empty() { bottom.max(room) } else { bottom + room };
                below.push(along.id);
            }
        }
    }
    for at in names.into_iter().flatten() {
        let (plot, axis) = (&chart.plots[at], axes[at][0].id);
        let (inside, far) = (labels_inside(chart, axis, &value_scale(axes[at][1])?), labels_far(chart, axis, false));
        if inside {
            continue;
        }
        if plot.kind == ChartKind::Bar {
            let room = bar_names(chart, &Categories::of(chart, plot, axis, count), axis, &area).0 + tick_length(chart, axis);
            if far { right = right.max(room) } else { left = left.max(room) }
        } else {
            let labels = category_labels(chart, axis, &Categories::of(chart, plot, axis, count), &area, (area.left + left, area.right - right));
            left = left.max(labels.left - area.left);
            let room = labels.height + tick_length(chart, axis);
            if far { top = top.max(room) } else { bottom = bottom.max(room) }
        }
    }
    let (x0, y0) = (area.left + left.max(area.names), area.top + top);
    let (x1, y1) = ((area.right - right).max(x0 + 1.), (area.bottom - bottom).max(y0 + 1.));
    let edges = count > 1 && categories.is_some_and(|(_, axes)| axes[1].cross_between.as_deref() == Some("midCat"));
    let mut seen = std::collections::BTreeSet::new();
    let mut offset = 0;
    let mut layouts = Vec::new();
    for (index, (plot, axes)) in chart.plots.iter().zip(&axes).enumerate() {
        let secondary = matches!(axes[1].position.as_deref(), Some("r" | "t"));
        let ticks = seen.insert(axes[1].id);
        layouts.push(if is_scatter(plot) {
            let x = x_scale(axes[0])?;
            let under = below.iter().position(|id| *id == axes[0].id).map_or(0., |level| {
                below[..level].iter().map(|id| 18. * axis_room(chart, *id) + tick_length(chart, *id)).sum()
            });
            PlotLayout::Scatter(ScatterLayout {
                x0,
                x1,
                y0,
                y1,
                x,
                under,
                y: value_scale(axes[1])?,
                count,
                edges,
                offset,
                secondary,
                ticks: [x.is_some() && !axes[0].deleted && seen.insert(axes[0].id), ticks],
            })
        } else {
            {
            let count = if plot.kind == ChartKind::Bar { count_of(true) } else { count };
            PlotLayout::Category(CategoryLayout { x0, x1, y0, y1, count, offset, secondary, ticks, names: names.contains(&Some(index)) })
        }
        });
        offset += plot.series.len();
    }
    Ok(layouts)
}
/// Between the numbers beside an axis and the chart's edge and the axis (Excel 16.0.20729, 25 charts, dc-zjsg.6).
const BESIDE_NUMBERS: f64 = 9.7;
/// Between a plot and the chart's edge where no axis has its labels (the same charts).
const BARE: f64 = 4.67;
/// How wide the widest number of an axis is.
fn numbers_wide(chart: &ChartView, axis: u32, scale: &calc_host::chart::ChartScale) -> f64 {
    let target = format!("axis:{axis}");
    let size = set_pixels(chart, &target, element_pixels(chart, &target));
    scale.ticks().into_iter().map(|value| set_width(&axis_label(chart, axis, value, scale.step), size)).fold(0., f64::max)
}
/// How far the last number under a bar plot reaches past the end of the plot.
fn last_number_out(chart: &ChartView, axis: u32, scale: &calc_host::chart::ChartScale) -> f64 {
    let target = format!("axis:{axis}");
    let size = set_pixels(chart, &target, element_pixels(chart, &target));
    if axis_named(chart, axis) { set_width(&axis_label(chart, axis, scale.maximum, scale.step), size) / 2. } else { 0. }
}
/// The room left of a bar plot for the names of its categories, the longest a line of them may be, and how many lines a
/// name may have. They get at most half of the chart's width (Excel 16.0.20729, 11 charts of 180 to 400 points, dc-zjsg.6).
fn bar_names(chart: &ChartView, categories: &Categories, axis: u32, area: &Area) -> (f64, f64, usize) {
    const BESIDE: f64 = 8.;
    if !axis_named(chart, axis) {
        return (6., f64::INFINITY, 1);
    }
    let target = format!("axis:{axis}");
    let pixels = element_pixels(chart, &target);
    let size = set_pixels(chart, &target, pixels);
    let most = ((area.right - area.left) / 2. - BESIDE).max(pixels);
    let rows = (((area.bottom - area.top - 20.) / categories.bands as f64 / (pixels * LINE)).floor() as usize).max(1);
    let widest = categories.names.iter().flatten().map(|name| lines(&short_name(name, size, most, rows), size).0).fold(pixels * 0.5, f64::max);
    (widest + BESIDE, most, rows)
}
/// A name in at most `rows` lines of the length `room`.
fn short_name(name: &str, size: f64, room: f64, rows: usize) -> String {
    let name = wrapped(name, size, room);
    let mut result: Vec<String> = name.split('\n').map(str::to_owned).collect();
    if result.len() > rows {
        let rest = result.split_off(rows - 1).join(" ");
        result.push(rest);
    }
    result.iter().map(|line| cut_to(line, size, room * 1.03)).collect::<Vec<_>>().join("\n")
}
/// The plot area's own fill and outline, behind its gridlines.
fn plot_background(svg: &mut String, chart: &ChartView, (x0, y0): (f64, f64), (x1, y1): (f64, f64)) {
    note("plot-inside", [x0, y0, x1 - x0, y1 - y0]);
    plot_look(svg, chart, [x0, x1, y0, y1]);
}

/// The same, for a plot whose place does not follow from the room of its axes' labels.
fn plot_look(svg: &mut String, chart: &ChartView, [x0, x1, y0, y1]: [f64; 4]) {
    let paint = &chart.plot_paint;
    let fill = paint.fill.as_ref().filter(|_| !paint.no_fill);
    let line = paint.line.as_ref().filter(|_| !paint.no_line);
    box_shadow(svg, paint.shadow.as_ref(), (x0, y0), (x1 - x0, y1 - y0), "");
    if fill.is_none() && line.is_none() {
        return;
    }
    let color = |color: Option<&String>| color.map_or_else(|| "none".to_owned(), |color| format!("#{color}"));
    let _ = write!(
        svg,
        "<rect data-dnacalc=\"chart-plot-area\" x=\"{x0:.1}\" y=\"{y0:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.2}\"{}/>",
        x1 - x0,
        y1 - y0,
        fill.and(paint.gradient.as_ref()).map_or_else(|| color(fill), gradient_fill),
        color(line),
        paint.width.unwrap_or(1.),
        dashes(paint.dash.as_deref(), paint.width.unwrap_or(1.))
    );
}

/// The place and view box of a plot's marks. Markers and lines at its edge are drawn whole.
fn window((x0, y0): (f64, f64), (x1, y1): (f64, f64), plot: &PlotView) -> String {
    let marker = |series: &calc_host::chart::SeriesView| {
        let marker = series.marker.as_ref().map_or(0., |marker| marker.size + marker.paint.width.unwrap_or(1.));
        marker.max(series.paint.width.unwrap_or(3.)) / 2.
    };
    let edge = if matches!(plot.kind, ChartKind::Line | ChartKind::Scatter) {
        plot.series.iter().map(marker).fold(0., f64::max).ceil()
    } else {
        0.
    };
    let (x, y, width, height) = (x0 - edge, y0 - edge, x1 - x0 + 2. * edge, y1 - y0 + 2. * edge);
    format!("x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" viewBox=\"{x} {y} {width} {height}\"")
}

/// Columns, bars, lines and areas over categories.
fn category_marks(
    svg: &mut String,
    chart: &ChartView,
    plot: &PlotView,
    area: Area,
    layout: Option<CategoryLayout>,
    baseline: Option<usize>,
    frame: &mut Option<[f64; 3]>,
) {
    let horizontal = plot.kind == ChartKind::Bar;
    let count = layout.map_or_else(
        || {
            plot.series
                .iter()
                .map(|s| s.values.len())
                .max()
                .unwrap_or(0)
                .max(1)
        },
        |l| l.count,
    );
    let offset = layout.map_or(0, |l| l.offset);
    let active_series = &plot.series[..baseline.unwrap_or(plot.series.len())];
    let scale = match calc_host::chart::category_scale(chart, plot) {
        Ok(scale) => scale,
        Err(message) => {
            axis_notice(svg, &area, &message);
            return;
        }
    };
    let (min, max, step) = (scale.minimum, scale.maximum, scale.step);
    let Ok(axes) = calc_host::chart::value_axes(&chart.axes, &plot.axis_ids, false) else {
        return;
    };
    let value_axis = axes[0].id;
    let (grid, minor_grid) = (gridline_stroke(chart, value_axis, false), gridline_stroke(chart, value_axis, true));
    let Some(category_axis) = chart
        .axes
        .iter()
        .find(|a| plot.axis_ids.contains(&a.id) && a.id != value_axis)
        .map(|a| a.id)
    else {
        return;
    };

    let categories = Categories::of(chart, plot, category_axis, count);
    let bands = categories.bands;
    let (value_room, category_room) = (axis_room(chart, value_axis), axis_room(chart, category_axis));
    // Room for the value labels and the category labels.
    let widest = [min, max]
        .iter()
        .map(|v| axis_label(chart, value_axis, *v, step).len())
        .max()
        .unwrap_or(1) as f64;
    // The value axis crosses at the first category, which a reversed axis has at the far end.
    let at_far_end = chart.axes.iter().any(|axis| axis.id == value_axis && stands_at_maximum(axis));
    let second = layout.map_or(categories.reversed != at_far_end, |l| l.secondary);
    let (value_far, names_far) = (labels_far(chart, value_axis, second), labels_far(chart, category_axis, false));
    // Labels beside their axis leave room for its tick marks.
    let value_out = if value_far == second { tick_length(chart, value_axis) } else { 0. };
    let names_out = if names_far { 0. } else { tick_length(chart, category_axis) };
    let ((_, name_room, name_rows), name_size) =
        (bar_names(chart, &categories, category_axis, &area), set_pixels(chart, &format!("axis:{category_axis}"), element_pixels(chart, &format!("axis:{category_axis}"))));
    let (x0, x1, y0, y1) = layout.map_or_else(|| {
        let mut first = f64::NEG_INFINITY;
        let names_inside = labels_inside(chart, category_axis, &scale);
        let (values, names) = if horizontal {
            (
                if axis_named(chart, value_axis) { 16.0 * value_room + value_out } else { 4. },
                if names_inside { widest * 3.3 * value_room } else { bar_names(chart, &categories, category_axis, &area).0 + names_out },
            )
        } else {
            let values = if axis_named(chart, value_axis) { numbers_wide(chart, value_axis, &scale) + BESIDE_NUMBERS + value_out } else { 4. };
            let sides = if value_far { (area.left, area.right - values) } else { (area.left + values, area.right) };
            (values, if names_inside { 6. } else {
                let labels = category_labels(chart, category_axis, &categories, &area, sides);
                first = labels.left;
                labels.height + names_out
            })
        };
        // Half a number stands past the end of the axis.
        let edge = |far: bool| if far { widest * 3.3 * value_room } else { 0. };
        let (mut left, mut right, mut top, mut bottom) = if horizontal { (edge(names_far), BARE + last_number_out(chart, value_axis, &scale), 0., 0.) } else { (0., BARE, 0., 0.) };
        *(match (horizontal, value_far) { (true, true) => &mut top, (true, false) => &mut bottom, (false, true) => &mut right, (false, false) => &mut left }) = values;
        *(match (horizontal, names_far) { (true, true) => &mut right, (true, false) => &mut left, (false, true) => &mut top, (false, false) => &mut bottom }) = names;
        ((area.left + left.max(area.names)).max(first), area.right - right, area.top + top, area.bottom - bottom)
    }, |l| {
        (l.x0, l.x1, l.y0, l.y1)
    });
    *frame = Some([x0, x1, y1]);
    // Where a value is along the value axis, and where a category's band starts.
    let value_at = |v: f64| {
        let t = scale.position(v).unwrap_or(0.);
        if horizontal {
            x0 + t * (x1 - x0)
        } else {
            y1 - t * (y1 - y0)
        }
    };
    let band = if horizontal {
        (y1 - y0) / bands as f64
    } else {
        (x1 - x0) / bands as f64
    };
    // A bar chart's first category is at the bottom, as Excel draws it.
    let band_start = |j: usize| {
        if horizontal {
            y1 - (categories.band(j) + 1) as f64 * band
        } else {
            x0 + categories.band(j) as f64 * band
        }
    };
    if layout.is_none() {
        plot_background(svg, chart, (x0, y0), (x1, y1));
    }
    // Gridlines and value labels.
    let ticks = layout.is_none_or(|l| l.ticks);
    let grid_line = |svg: &mut String, v: f64, stroke: &str, minor: bool| {
        let p = value_at(v);
        let (from, to) = if horizontal { ((p, y0), (p, y1)) } else { ((x0, p), (x1, p)) };
        let _ = write!(
            svg,
            "<line data-dnacalc=\"chart-gridline\" data-axis=\"{value_axis}\" data-minor=\"{minor}\" x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" {stroke}/>",
            from.0, from.1, to.0, to.1
        );
    };
    if let Some(stroke) = minor_grid.filter(|_| ticks) {
        for v in minor_ticks(chart, value_axis, &scale) {
            grid_line(svg, v, &stroke, true);
        }
    }
    for v in scale.ticks() {
        if !ticks {
            break;
        }
        let p = value_at(v);
        if let Some(stroke) = &grid {
            grid_line(svg, v, stroke, false);
        }
        let (x, y, anchor) = match (horizontal, value_far) {
            (true, true) => (p, y0 - 4. - value_out, "middle"),
            // Over a data table they stand in the middle of their room.
            (true, false) => (p, y1 + if area.names > 0. { 17. } else { 13. } * value_room + value_out, "middle"),
            (false, true) => (x1 + 4. + value_out, p + 4. * value_room, "start"),
            (false, false) => (x0 - 4.0 - value_out, p + 4.0 * value_room, "end"),
        };
        let _ = write!(
            svg,
            "<text data-dnacalc=\"chart-axis-tick\" data-chart-text=\"axis:{value_axis}\" x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"{anchor}\" fill=\"{TEXT}\">{}</text>",
            escape(&axis_label(chart, value_axis, v, step))
        );
    }
    // Where a category's point or label is: the middle of its band, or for an area the band's
    // edge, from the first category's to the last's (Excel's `crossBetween` of each).
    let between = calc_host::chart::value_axes(&chart.axes, &plot.axis_ids, false)
        .ok()
        .and_then(|a| a.first().and_then(|a| a.cross_between.as_deref()));
    if between.is_some_and(|v| !matches!(v, "between" | "midCat")) {
        axis_notice(
            svg,
            &area,
            "The stored category crossing is preserved but not drawn here (dc-zjsg)",
        );
        return;
    }
    if between == Some("midCat") && matches!(plot.kind, ChartKind::Column | ChartKind::Bar) {
        axis_notice(
            svg,
            &area,
            "Midpoint category crossing for columns and bars is preserved but not drawn here (dc-zjsg)",
        );
        return;
    }
    let at_edges = bands > 1
        && between.map_or(
            plot.kind == ChartKind::Area && chart.plots.len() == 1,
            |v| v == "midCat",
        );
    // The middle of a band counted from the near end, or a place between two of them.
    let middle_at = |at: f64| {
        if horizontal {
            y1 - (at + 0.5) * band
        } else if at_edges {
            x0 + at * (x1 - x0) / (bands - 1) as f64
        } else {
            x0 + (at + 0.5) * band
        }
    };
    let middle_of = |j: usize| middle_at(categories.band(j) as f64);
    let labels = category_labels(chart, category_axis, &categories, &area, (x0, x1));
    // Between the bands that are named.
    let edges_of_bands = || -> Vec<f64> {
        let skip = chart.axes.iter().find(|axis| axis.id == category_axis).and_then(|axis| axis.mark_skip).map_or(1, |skip| skip.max(1) as usize);
        (0..bands + usize::from(!at_edges))
            .step_by(if categories.dates { labels.every } else { skip })
            .map(|k| {
                let k = if categories.reversed { bands - usize::from(at_edges) - k } else { k } as f64;
                if at_edges { middle_at(k) } else if horizontal { y1 - k * band } else { x0 + k * band }
            })
            .collect()
    };
    // The minor marks of the category axis stand at the categories themselves, and halfway between them where the value
    // axis crosses at a category (Excel 16.0.20729).
    let at_categories = || -> Vec<f64> {
        if at_edges { (1..bands).map(|k| middle_at(k as f64 - 0.5)).collect() } else { (0..count).map(middle_of).collect() }
    };
    // Its own gridlines stand between the categories, and the minor ones where its minor marks do.
    for minor in [true, false] {
        let Some(stroke) = gridline_stroke(chart, category_axis, minor).filter(|_| layout.is_none_or(|l| l.names)) else { continue };
        for p in if minor { at_categories() } else { edges_of_bands() } {
            let (from, to) = if horizontal { ((x0, p), (x1, p)) } else { ((p, y0), (p, y1)) };
            let _ = write!(
                svg,
                "<line data-dnacalc=\"chart-gridline\" data-axis=\"{category_axis}\" data-minor=\"{minor}\" x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" {stroke}/>",
                from.0, from.1, to.0, to.1
            );
        }
    }
    let zero = value_at(crossing(chart, category_axis, &scale));
    // The axis the names stand beside: at zero, or at the plot's edge.
    let (inside, out) = (labels_inside(chart, category_axis, &scale), names_out);
    let (names_left, names_top) = if inside { (zero - out, zero + out) } else { (x0 - out, y1 + out) };
    let own = plot.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let mut names = String::new();
    for j in 0..bands {
        if layout.is_some_and(|l| !l.names) {
            break;
        }
        if !horizontal && j % labels.every != 0 {
            continue;
        }
        let text = categories
            .names
            .get(j)
            .cloned()
            .flatten()
            // Categories that only a scatter beside this plot reaches have no name.
            .unwrap_or_else(|| if j < own { (j + 1).to_string() } else { String::new() });
        let middle = middle_at(categories.slot(j) as f64);
        if horizontal {
            let text = short_name(&text, name_size, name_room, name_rows);
            let x = if names_far { x1 + 4. } else { names_left - 4.0 };
            // The lines of a longer one stand in the middle of its own width.
            let several = text.contains('\n');
            let x = if several { x + lines(&text, name_size).0 / 2. * if names_far { 1. } else { -1. } } else { x };
            let _ = write!(
                names,
                "<text data-chart-text=\"axis:{category_axis}\" x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"{}\" fill=\"{TEXT}\">{}</text>",
                middle + 4.0 * category_room - lines(&text, 11. * category_room).1 / 2.,
                if several { "middle" } else if names_far { "start" } else { "end" },
                line_spans(&text, x)
            );
        } else if let Some(turn) = labels.turned {
            let y = if names_far { y0 - 4. } else { names_top + 9.0 * category_room };
            // Names that stand upright have their middle under the category.
            let middle = middle - if turn.abs() > 80. { 4. * category_room * turn.signum() } else { 0. };
            // Left of a plot that someone placed a name has no more room than the chart.
            let along = turn.to_radians().cos();
            let room = if turn < 0. && along > 0.2 && !names_far { labels.room.min((middle - 11. * category_room * 0.5) / along) } else { labels.room };
            let _ = write!(
                names,
                "<text data-chart-text=\"axis:{category_axis}\" x=\"{middle:.1}\" y=\"{y:.1}\" text-anchor=\"{}\" transform=\"rotate({turn} {middle:.1} {y:.1})\" fill=\"{TEXT}\">{}</text>",
                if names_far == (turn < 0.) { "start" } else { "end" },
                escape(&cut_to(&text, labels.size, room))
            );
        } else {
            let text = if labels.room.is_finite() { short_name(&text, labels.size, labels.room, labels.rows) } else { text };
            let _ = write!(
                names,
                "<text data-chart-text=\"axis:{category_axis}\" x=\"{middle:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{TEXT}\">{}</text>",
                if names_far { y0 - 4. - lines(&text, 11. * category_room).1 } else { names_top + 13.0 * category_room },
                line_spans(&text, middle)
            );
        }
    }
    // The levels above the names, each name in the middle of the categories it stands for.
    if layout.is_none_or(|l| l.names) && !horizontal && axis_named(chart, category_axis) {
        let first = labels.height - labels.tier * categories.outer.len() as f64;
        for (level, groups) in categories.outer.iter().enumerate() {
            let down = first + level as f64 * labels.tier;
            for (name, from, to) in groups {
                let ends = [*from as f64 - 0.5, *to as f64 - 0.5]
                    .map(|at| middle_at(if categories.reversed { (bands - 1) as f64 - at } else { at }).clamp(x0, x1));
                let (y, foot) = if names_far { (y0 - 4. - down, y0 - down - labels.tier) } else { (names_top + down + 13. * category_room, names_top + down + labels.tier) };
                let _ = write!(
                    names,
                    "<text data-chart-text=\"axis:{category_axis}\" data-level=\"{}\" x=\"{:.1}\" y=\"{y:.1}\" text-anchor=\"middle\" fill=\"{TEXT}\">{}</text>",
                    level + 1,
                    (ends[0] + ends[1]) / 2.,
                    escape(name)
                );
                for x in ends {
                    let _ = write!(names, "<line data-dnacalc=\"chart-level\" x1=\"{x:.1}\" y1=\"{:.1}\" x2=\"{x:.1}\" y2=\"{foot:.1}\" stroke=\"{AXIS}\" stroke-width=\"0.75\"/>", if names_far { y0 } else { y1 });
                }
            }
        }
    }
    // Inside the plot the names lie over its marks.
    if !inside {
        svg.push_str(&std::mem::take(&mut names));
    }
    let mut axes_svg = String::new();
    // The value axis at the plot's edge, and the category axis at zero with its tick marks between the categories.
    if ticks {
        let places: Vec<f64> = scale.ticks().into_iter().map(value_at).collect();
        let minor: Vec<f64> = minor_ticks(chart, value_axis, &scale).into_iter().map(value_at).collect();
        let (from, to, outward) = match (horizontal, second) {
            (true, false) => ((x0, y1), (x1, y1), 1.),
            (true, true) => ((x0, y0), (x1, y0), -1.),
            (false, false) => ((x0, y0), (x0, y1), -1.),
            (false, true) => ((x1, y0), (x1, y1), 1.),
        };
        // It may stand before the category with a number of its own.
        let stated = chart.axes.iter().find(|axis| axis.id == value_axis).and_then(|axis| axis.crosses_at.as_deref()?.trim().parse::<f64>().ok());
        let (from, to) = match stated.filter(|at| layout.is_none() && *at > 1. && *at <= bands as f64) {
            Some(at) => {
                let at = at.round() - 1.;
                let k = if categories.reversed { (bands - usize::from(at_edges)) as f64 - at } else { at };
                let p = if at_edges { middle_at(k) } else if horizontal { y1 - k * band } else { x0 + k * band };
                if horizontal { ((from.0, p), (to.0, p)) } else { ((p, from.1), (p, to.1)) }
            }
            None => (from, to),
        };
        axis_svg(&mut axes_svg, chart, value_axis, from, to, [&places, &minor], outward);
    }
    if layout.is_none_or(|l| l.names) {
        let between = edges_of_bands();
        let (from, to, outward) = if horizontal { ((zero, y0), (zero, y1), -1.) } else { ((x0, zero), (x1, zero), 1.) };
        axis_svg(&mut axes_svg, chart, category_axis, from, to, [&between, &at_categories()], outward);
    }
    // Lines and their markers lie over the axes; columns, bars and areas stand on them.
    if matches!(plot.kind, ChartKind::Line) {
        svg.push_str(&std::mem::take(&mut axes_svg));
    }
    let _ = write!(
        svg,
        "<svg data-dnacalc=\"chart-plot\" data-axis-min=\"{min}\" data-axis-max=\"{max}\" data-axis-unit=\"{step}\" data-axis-reversed=\"{}\" {} overflow=\"hidden\">",
        scale.reversed,
        window((x0, y0), (x1, y1), plot)
    );
    svg.push_str(SHADOWS);
    let varies = varied(chart, plot, baseline);
    let totals = calc_host::chart::stack_totals(plot);
    // A bar chart runs upwards: its first series is the lowest of a category, as its first category is. A reversed axis
    // turns both.
    let place_of = |i: usize, count: usize| if horizontal != categories.reversed { count - 1 - i } else { i };
    let mut data_labels = String::new();
    match plot.kind {
        ChartKind::Column | ChartKind::Bar => {
            let (width, next) = bar_widths(plot, band, plot.series.len());
            let group = width + plot.series.len().saturating_sub(1) as f64 * next;
            let mut up = vec![0.0f64; count];
            let mut down = vec![0.0f64; count];
            for (i, series) in plot.series.iter().enumerate() {
                for (j, value) in series.values.iter().enumerate() {
                    let Some(v) = *value else { continue };
                    if scale.position(v).is_none() {
                        continue;
                    }
                    let (from, to) = if plot.stacked {
                        let base = if v >= 0.0 { &mut up[j] } else { &mut down[j] };
                        let from = *base;
                        *base += v / totals[j];
                        (value_at(from), value_at(*base))
                    } else {
                        (zero, value_at(v))
                    };
                    let bar_offset = band_start(j)
                        + (band - group) / 2.0
                        + place_of(i, plot.series.len()) as f64 * next;
                    let (x, y, w, h) = if horizontal {
                        (from.min(to), bar_offset, (to - from).abs(), width)
                    } else {
                        (bar_offset, from.min(to), width, (to - from).abs())
                    };
                    let color = point_color(chart, series, j, varies);
                    let below = negative_paint(series, j).map(|paint| calc_host::chart::PaintView {
                        no_fill: series.paint.no_fill,
                        // An outline of its own stays.
                        ..if series.paint.line.is_some() || series.paint.no_line {
                            calc_host::chart::PaintView { fill: paint.fill.clone(), gradient: None, ..series.paint.clone() }
                        } else {
                            paint.clone()
                        }
                    });
                    let _ = write!(
                        svg,
                        "<rect data-dnacalc=\"chart-mark\" x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" {}",
                        filled(below.as_ref().unwrap_or(&series.paint), point_paint(series, j).or(below.as_ref()), &color)
                    );
                    mark(svg, i + offset, j, v);
                    svg.push_str("/>");
                    let composed = own_label(series, j, v);
                    if let Some(label) = composed.as_ref().or(series.value_labels.get(j).and_then(Option::as_ref)) {
                        if horizontal {
                            let x0 = x;
                            let (x, anchor) = if v >= 0. { (to - 4., "end") } else { (to + 4., "start") };
                            let _ = write!(data_labels, "<text data-dnacalc=\"chart-value-label\" data-series=\"{}\" data-point=\"{j}\" x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"{anchor}\"{}{}>{}</text>", i + offset, y + h / 2. + 4., label_look(series, j), leader_of(series, j, (to, y + h / 2.), &[x0, y, x0 + w, y + h]), escape(label));
                        } else {
                            let top = y;
                            // A column's label sits past its end (outEnd) unless the file puts it inside (Excel's default,
                            // dw2 Windows item 8), at the middle or at the base.
                            let y = match label_position(series, j).or(if plot.stacked { Some("ctr") } else { None }) {
                                Some("inEnd") => if v >= 0. { to + 12. } else { to - 4. },
                                Some("ctr") => (to + from) / 2. + 4.,
                                Some("inBase") => if v >= 0. { from - 4. } else { from + 12. },
                                _ => if v >= 0. { to - 4. } else { to + 12. },
                            };
                            let _ = write!(data_labels, "<text data-dnacalc=\"chart-value-label\" data-series=\"{}\" data-point=\"{j}\" x=\"{:.1}\" y=\"{y:.1}\" text-anchor=\"middle\"{}{}>{}</text>", i + offset, x + w / 2., label_look(series, j), leader_of(series, j, (x + w / 2., to), &[x, top, x + w, top + h]), escape(label));
                        }
                    }
                }
            }
        }
        ChartKind::Line | ChartKind::Area => {
            let mut base = vec![0.0f64; count];
            let x_at = middle_of;
            let mut shapes = String::new();
            for (i, series) in plot.series.iter().enumerate() {
                let i = i + offset;
                let points: Vec<(usize, f64)> = series
                    .values
                    .iter()
                    .enumerate()
                    .filter_map(|(j, v)| v.filter(|v| scale.position(*v).is_some()).map(|v| (j, v)))
                    .collect();
                let tops: Vec<(f64, f64)> = points
                    .iter()
                    .map(|&(j, v)| {
                        let total = if plot.stacked { base[j] + v / totals[j] } else { v };
                        (x_at(j), value_at(total))
                    })
                    .collect();
                if plot.kind == ChartKind::Area && !tops.is_empty() {
                    let mut d = String::new();
                    for (k, (x, y)) in tops.iter().enumerate() {
                        let _ = write!(d, "{}{x:.1} {y:.1} ", if k == 0 { "M" } else { "L" });
                    }
                    for &(j, _) in points.iter().rev() {
                        let below = if plot.stacked {
                            value_at(base[j])
                        } else {
                            zero
                        };
                        let _ = write!(d, "L{:.1} {below:.1} ", x_at(j));
                    }
                    let _ = write!(
                        shapes,
                        "<path d=\"{}Z\" {} data-series=\"{i}\"/>",
                        d,
                        filled(&series.paint, None, &series.color)
                    );
                } else if plot.kind == ChartKind::Line {
                    // A gap breaks the line, as Excel's default for empty cells does.
                    let mut places = vec![None; count];
                    for (&(j, _), place) in points.iter().zip(&tops) {
                        places[j] = Some(*place);
                    }
                    if baseline.is_some_and(|start| i >= start) {
                        let d = series_line(&places, series.smooth);
                        let _ = write!(shapes, "<path d=\"{d}\" fill=\"none\" stroke=\"#{}\" stroke-width=\"3\" data-dnacalc=\"chart-baseline\" stroke-dasharray=\"1 5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" data-series=\"{i}\"/>", series.color);
                    } else {
                        shapes.push_str(&line_svg(chart, series, &places, varies, &format!(" data-series=\"{i}\"")));
                    }
                }
                if baseline.is_some_and(|start| i >= start) {
                    continue;
                }
                for (&(j, v), (x, y)) in points.iter().zip(&tops) {
                    shapes.push_str(&marker_svg(chart, series, varies, j, *x, *y));
                    mark(&mut shapes, i, j, v);
                    shapes.push_str("/>");
                    // Right of the marker unless the file says otherwise (Excel 16.0.20729's pictures of 27 December).
                    if plot.kind == ChartKind::Line {
                        point_label(&mut data_labels, series, (i, j), v, (*x, *y), marker_reach(series));
                    }
                    if plot.stacked {
                        base[j] += v / totals[j];
                    }
                }
            }
            svg.push_str(&shapes);
        }
        ChartKind::Stock => {
            // Each category's high-low line from its lowest to its highest value; the open (with four series, the
            // first) as a tick to the left, the close (the last) as a tick to the right; with up/down bars, a box
            // from open to close, white when the close is higher, grey (89, 89, 89: Excel's) when lower.
            let n = plot.series.len();
            let tick = (band / 6.0).clamp(2.0, 8.0);
            for j in 0..count {
                let values: Vec<f64> = plot.series.iter().filter_map(|s| s.values.get(j).copied().flatten()).filter(|v| scale.position(*v).is_some()).collect();
                let x = middle_of(j);
                for (i, series) in plot.series.iter().enumerate() {
                    if let Some(v) = series.values.get(j).copied().flatten().filter(|v| scale.position(*v).is_some()) {
                        point_label(&mut data_labels, series, (i + offset, j), v, (x, value_at(v)), marker_reach(series));
                    }
                }
                if values.len() >= 2 && (plot.high_low_lines || !plot.up_down_bars) {
                    let (low, high) = values.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
                    let _ = write!(
                        svg,
                        "<line data-dnacalc=\"chart-high-low\" data-point=\"{j}\" x1=\"{x:.1}\" y1=\"{:.1}\" x2=\"{x:.1}\" y2=\"{:.1}\" {}/>",
                        value_at(low),
                        value_at(high),
                        plot_line(&plot.high_low_paint)
                    );
                }
                let at = |i: usize| plot.series.get(i).and_then(|s| s.values.get(j).copied().flatten()).filter(|v| scale.position(*v).is_some());
                let open = if n >= 4 { at(0) } else { None };
                let close = if n >= 3 { at(n - 1) } else { None };
                match (open, close) {
                    (Some(o), Some(c)) if plot.up_down_bars => {
                        let (top, bottom) = (value_at(o).min(value_at(c)), value_at(o).max(value_at(c)));
                        let (paint, fill) = if c >= o { (&plot.up_paint, "FFFFFF") } else { (&plot.down_paint, "595959") };
                        let edge = up_down_edge(paint);
                        let _ = write!(
                            svg,
                            "<rect data-dnacalc=\"chart-mark\" x=\"{:.1}\" y=\"{top:.1}\" width=\"{:.1}\" height=\"{:.1}\" {}",
                            x - tick,
                            2.0 * tick,
                            (bottom - top).max(0.75),
                            filled(&edge, Some(&edge), fill)
                        );
                        mark(svg, n - 1 + offset, j, c);
                        svg.push_str("/>");
                    }
                    _ => {
                        for (value, left, series) in [(open, true, 0), (close, false, n.saturating_sub(1))] {
                            let Some(v) = value else { continue };
                            let y = value_at(v);
                            if plot.series[series].marker.is_some() {
                                svg.push_str(&marker_svg(chart, &plot.series[series], false, j, x, y));
                                mark(svg, series + offset, j, v);
                                svg.push_str("/>");
                                continue;
                            }
                            // Excel's close mark of a high-low-close is a tiny tick, 3 px (dw2 Windows item 5); an open tick
                            // to the left keeps the band's share.
                            let (from, to) = if left { (x - tick, x) } else { (x, x + 3.0) };
                            let _ = write!(
                                svg,
                                "<line data-dnacalc=\"chart-mark\" x1=\"{from:.1}\" y1=\"{y:.1}\" x2=\"{to:.1}\" y2=\"{y:.1}\" stroke=\"#{}\" stroke-width=\"1.5\"",
                                plot.series[series].color
                            );
                            mark(svg, series + offset, j, v);
                            svg.push_str("/>");
                        }
                    }
                }
            }
        }
        _ => {}
    }
    // A line plot's high-low lines from each category's lowest to its highest point, a line or area plot's drop
    // line from the highest point of each category to the axis, and error bars (dc-zjsg.6). Error bars on columns stand at
    // each column's middle. Those of a plot of shares are not drawn.
    if matches!(plot.kind, ChartKind::Line | ChartKind::Area) && !horizontal {
        // Where the points stand: stacked ones on those below them.
        let totals = calc_host::chart::stack_totals(plot);
        let mut base = vec![0.; count];
        let points: Vec<Vec<Option<f64>>> = active_series.iter().map(|series| (0..count).map(|j| {
            let value = series.values.get(j).copied().flatten().filter(|v| scale.position(*v).is_some())?;
            if plot.stacked {
                base[j] += value / totals[j];
            }
            Some(if plot.stacked { base[j] } else { value })
        }).collect()).collect();
        for j in 0..count {
            let values: Vec<f64> = points.iter().filter_map(|series| series[j]).collect();
            let x = middle_of(j);
            if plot.high_low_lines && plot.kind == ChartKind::Line && values.len() >= 2 {
                let (low, high) = values.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
                let _ = write!(svg, "<line data-dnacalc=\"chart-high-low\" data-point=\"{j}\" x1=\"{x:.1}\" y1=\"{:.1}\" x2=\"{x:.1}\" y2=\"{:.1}\" {}/>", value_at(low), value_at(high), plot_line(&plot.high_low_paint));
            }
            // Up/down bars stand between the first series and the last, filled white where the values go up.
            let end = |series: Option<&Vec<Option<f64>>>| series.and_then(|series| series[j]);
            if plot.up_down_bars && plot.kind == ChartKind::Line && points.len() > 1
                && let (Some(open), Some(close)) = (end(points.first()), end(points.last()))
            {
                let (top, foot, wide) = (value_at(open).min(value_at(close)), value_at(open).max(value_at(close)), band / 2.5);
                let (paint, fill) = if close >= open { (&plot.up_paint, "FFFFFF") } else { (&plot.down_paint, "595959") };
                let edge = up_down_edge(paint);
                let _ = write!(svg, "<rect data-dnacalc=\"chart-up-down-bar\" data-point=\"{j}\" x=\"{:.1}\" y=\"{top:.1}\" width=\"{wide:.1}\" height=\"{:.1}\" {}/>", x - wide / 2., (foot - top).max(0.75), filled(&edge, Some(&edge), fill));
            }
            if plot.drop_lines {
                // One line for all the points on a side of the axis. Its dashes begin at the axis (Excel 16.0.20729).
                let ends = values.iter().map(|value| value_at(*value)).fold((zero, zero), |(top, foot), y| (top.min(y), foot.max(y)));
                for end in [ends.0, ends.1].into_iter().filter(|end| *end != zero) {
                    let _ = write!(svg, "<line data-dnacalc=\"chart-drop-line\" data-point=\"{j}\" x1=\"{x:.1}\" y1=\"{zero:.1}\" x2=\"{x:.1}\" y2=\"{end:.1}\" {}/>", plot_line(&plot.drop_paint));
                }
            }
        }
    }
    if !plot.percent && matches!(plot.kind, ChartKind::Column | ChartKind::Bar | ChartKind::Line | ChartKind::Area) {
        let (width, next) = bar_widths(plot, band, active_series.len());
        let group = width + active_series.len().saturating_sub(1) as f64 * next;
        for (i, series) in active_series.iter().enumerate() {
            for bars in series.error_bars.iter().filter(|bars| bars.direction.as_deref() != Some("x")) {
                for (j, extent) in calc_host::chart::stacked_error_extents(plot, i, bars).into_iter().enumerate() {
                    let Some((low, high)) = extent else { continue };
                    let along = if matches!(plot.kind, ChartKind::Column | ChartKind::Bar) {
                        band_start(j) + (band - group) / 2.0 + place_of(i, active_series.len()) as f64 * next + width / 2.0
                    } else {
                        middle_of(j)
                    };
                    let cap = bars.end_cap.then_some(4.0);
                    if horizontal {
                        error_bar_svg(svg, i + offset, j, (value_at(low), along), (value_at(high), along), cap, bars);
                    } else {
                        error_bar_svg(svg, i + offset, j, (along, value_at(low)), (along, value_at(high)), cap, bars);
                    }
                }
            }
        }
    }
    // Trendlines over the categories, numbered from 1 as Excel fits them (dc-zjsg.6).
    let mut trend_labels = String::new();
    if matches!(plot.kind, ChartKind::Column | ChartKind::Bar | ChartKind::Line | ChartKind::Area) && count > 0 {
        let at_x = |x: f64| middle_at(if categories.reversed { bands as f64 - x } else { x - 1.0 });
        let place = |j: usize| categories.places.get(j).copied().unwrap_or(j) as f64 + 1.0;
        for (i, series) in active_series.iter().enumerate() {
            let xy: Vec<(f64, f64)> = series.values.iter().enumerate().filter_map(|(j, v)| v.map(|v| (place(j), v))).collect();
            for (place, (t, colour)) in series.trendlines.iter().enumerate() {
                let Some(points) = trendline_points(t, &xy, 1.0, bands as f64) else { continue };
                let drawn: Vec<(f64, f64)> = points
                    .into_iter()
                    .map(|(x, y)| if horizontal { (value_at(y), at_x(x)) } else { (at_x(x), value_at(y)) })
                    .collect();
                trendline_svg(svg, (i + offset, place), t, colour, &drawn);
                trendline_label(&mut trend_labels, chart, t, &xy, &drawn, x1);
            }
        }
    }
    svg.push_str("</svg>");
    svg.push_str(&trend_labels);
    svg.push_str(&axes_svg);
    svg.push_str(&names);
    svg.push_str(&data_labels);
}

/// An Excel 2016 histogram (dc-zjsg.6): the first series' values counted into bins ([`calc_host::chart::histogram_bins`])
/// and drawn as columns with a small gap, each labelled with its interval; a Pareto sorts its columns from the
/// highest and adds the cumulative share as a line over a 0 to 100 % axis on the right. With categories and no
/// binning the values are added up by category. Gap, colours and the label layout ASSUMED until a side-by-side.
fn histogram_marks(svg: &mut String, chart: &ChartView, plot: &PlotView, area: Area) {
    let Some(series) = plot.series.first() else { return };
    let categories: Vec<String> = series.categories.iter().map(|c| c.clone().map(|v| text_of(&v)).unwrap_or_default()).collect();
    let mut bars: Vec<(String, f64)> = if !categories.is_empty() && plot.binning.is_none() {
        // By category: the values of each name are added up (Microsoft's help on histograms); without values, the names
        // are counted.
        let mut groups: Vec<(String, f64)> = Vec::new();
        for (j, c) in categories.iter().enumerate() {
            let amount = if series.values.is_empty() { 1. } else { series.values.get(j).copied().flatten().filter(|v| v.is_finite()).unwrap_or(0.) };
            match groups.iter_mut().find(|g| &g.0 == c) {
                Some(g) => g.1 += amount,
                None => groups.push((c.clone(), amount)),
            }
        }
        groups
    } else {
        let values: Vec<f64> = series.values.iter().flatten().copied().collect();
        let bins = calc_host::chart::histogram_bins(&values, plot.binning.as_ref());
        // A width from a number of bins may have many digits: two of them are shown.
        let automatic = plot.binning.as_ref().is_none_or(|b| b.size.is_none());
        let width = bins.iter().find(|b| !b.underflow && !b.overflow).map_or(0.0, |b| b.high - b.low);
        let places = if automatic && width > 0.0 { (1.0 - width.log10().floor()).clamp(0.0, 12.0) } else { 12.0 };
        let interval = |b: &calc_host::chart::Bin, first: bool| {
            let left = plot.binning.as_ref().is_some_and(|b| b.closed_left);
            let num = |v: f64| {
                let unit = 10f64.powf(places);
                label(if (v * unit).abs() < 9e15 { (v * unit).round() / unit } else { v }, 0.0)
            };
            if b.underflow {
                format!("{}{}", if left { "<" } else { "≤" }, num(b.high))
            } else if b.overflow {
                format!("{}{}", if left { "≥" } else { ">" }, num(b.low))
            } else if left {
                format!("[{}, {})", num(b.low), num(b.high))
            } else {
                format!("{}{}, {}]", if first { "[" } else { "(" }, num(b.low), num(b.high))
            }
        };
        let first_regular = bins.iter().position(|b| !b.underflow).unwrap_or(0);
        bins.iter().enumerate().map(|(i, b)| (interval(b, i == first_regular), b.count as f64)).collect()
    };
    if bars.is_empty() {
        return;
    }
    if plot.pareto {
        bars.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
    let total: f64 = bars.iter().map(|b| b.1).sum();
    let (low, high) = bars.iter().fold((0.0f64, 0.0f64), |(low, high), b| (low.min(b.1), high.max(b.1)));
    let Some(frame) = modern_frame(svg, chart, area, [low, high], bars.len()) else { return };
    let Frame { x0, x1, y0, y1, room, names, .. } = frame;
    let y_of = |v: f64| frame.y(v);
    let band = (x1 - x0) / bars.len() as f64;
    // Excel's own histograms/Pareto write gapWidth="0" (touching bars with a 1 px white border, dw3 Windows item 6);
    // otherwise bar width is band / (1 + gapWidth).
    let gap = plot.gap_width.unwrap_or(0.0).max(0.0);
    let bar = band / (1.0 + gap);
    let border = if gap <= 1e-6 { " stroke=\"#FFFFFF\" stroke-width=\"1\"" } else { "" };
    let mut running = 0.0;
    let mut line = String::new();
    let mut data_labels = String::new();
    for (j, (text, count)) in bars.iter().enumerate() {
        let x = x0 + j as f64 * band;
        let (top, bottom) = (y_of(count.max(0.0)), y_of(count.min(0.0)));
        let _ = write!(
            svg,
            "<rect data-dnacalc=\"chart-mark\" x=\"{:.1}\" y=\"{top:.1}\" width=\"{bar:.1}\" height=\"{:.1}\" fill=\"#{}\"{border}",
            x + (band - bar) / 2.0,
            (bottom - top).max(0.0),
            series.color
        );
        mark(svg, 0, j, *count);
        svg.push_str("/>");
        if series.labels.as_ref().is_some_and(|labels| labels.value && !labels.deleted) {
            let y = if *count < 0. { bottom + 11. * room } else { top - 4. * room };
            let _ = write!(data_labels, "<text data-dnacalc=\"chart-value-label\" data-point=\"{j}\" x=\"{:.1}\" y=\"{y:.1}\" text-anchor=\"middle\" fill=\"{TEXT}\">{}</text>", x + band / 2., escape(&label(*count, 0.)));
        }
        axis_name(svg, chart, names, (x + band / 2.0, y1 + 13.0 * room), "middle", text);
        running += count;
        if plot.pareto && total > 0.0 {
            let share = running / total;
            let _ = write!(line, "{}{:.1} {:.1} ", if j == 0 { "M" } else { "L" }, x + band / 2.0, y1 - share * (y1 - y0));
        }
    }
    if plot.pareto && total > 0.0 {
        let _ = write!(svg, "<path data-dnacalc=\"chart-pareto\" d=\"{}\" fill=\"none\" stroke=\"#{}\" stroke-width=\"3\"/>", line.trim_end(), chart.palette[1 % chart.palette.len()]);
        let shares = modern_axis(chart, "valAx", "r");
        for pct in (0..=100).step_by(10) {
            axis_name(svg, chart, shares, (x1 + 4.0, y1 - pct as f64 / 100.0 * (y1 - y0) + 4.0 * room), "start", &format!("{pct}%"));
        }
    }
    if names.is_some_and(|id| axis_drawn(chart, id)) {
        modern_axis_line(svg, [x0, x1, y1, y1]);
    }
    svg.push_str(&data_labels);
}

/// A surface (dc-zjsg.6): the series as rows of a grid and the categories its columns, drawn in an oblique projection
/// (a series further back up and to the right), each cell a quadrilateral over the four heights in the colour of
/// the value band (the value axis's ticks) its mean falls in; a wireframe leaves the cells unfilled. The projection
/// and the band colours are ASSUMED until an Excel side-by-side.
fn surface_marks(svg: &mut String, chart: &ChartView, plot: &PlotView, area: Area) {
    let rows = plot.series.len();
    let columns = plot.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    if rows < 2 || columns < 2 {
        axis_notice(svg, &area, "A surface needs at least two series of two points");
        return;
    }
    let z = |r: usize, c: usize| plot.series[r].values.get(c).copied().flatten().filter(|v| v.is_finite());
    let (low, high) = plot.series.iter().flat_map(|s| s.values.iter().flatten().copied()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let Ok(scale) = calc_host::chart::chart_scale(low.min(0.0), high, None) else { return };
    let (width, height) = (area.right - area.left - 50.0, area.bottom - area.top - 30.0);
    let (depth_x, depth_y) = (width * 0.25, height * 0.25);
    let (plot_w, plot_h) = (width - depth_x, height - depth_y);
    let at = |r: usize, c: usize, v: f64| {
        if plot.style.as_deref() == Some("above") {
            return (
                area.left + 40.0 + c as f64 / (columns - 1) as f64 * width,
                area.bottom - 20.0 - r as f64 / (rows - 1) as f64 * height,
            );
        }
        let share = scale.position(v).unwrap_or(0.0);
        let back = r as f64 / (rows - 1) as f64;
        (
            area.left + 40.0 + c as f64 / (columns - 1) as f64 * plot_w + back * depth_x,
            area.bottom - 20.0 - share * plot_h - back * depth_y,
        )
    };
    let ticks = scale.ticks();
    let band = |v: f64| ticks.iter().rposition(|t| *t <= v).unwrap_or(0);
    for r in (0..rows - 1).rev() {
        for c in 0..columns - 1 {
            let corners = [(r, c), (r, c + 1), (r + 1, c + 1), (r + 1, c)];
            let heights: Vec<Option<f64>> = corners.iter().map(|(rr, cc)| z(*rr, *cc)).collect();
            if heights.iter().any(Option::is_none) {
                continue;
            }
            let heights: Vec<f64> = heights.into_iter().flatten().collect();
            let mean = heights.iter().sum::<f64>() / 4.0;
            let d: String = corners
                .iter()
                .zip(&heights)
                .enumerate()
                .map(|(k, ((rr, cc), v))| {
                    let (x, y) = at(*rr, *cc, *v);
                    format!("{}{x:.1} {y:.1}", if k == 0 { "M" } else { "L" })
                })
                .collect::<Vec<_>>()
                .join(" ");
            let fill = if plot.wireframe { "none".to_owned() } else { format!("#{}", chart.palette[band(mean) % chart.palette.len()]) };
            let _ = write!(svg, "<path data-dnacalc=\"chart-mark\" d=\"{d}Z\" fill=\"{fill}\" stroke=\"{AXIS}\" stroke-width=\"0.5\"");
            mark(svg, r, c, mean);
            svg.push_str("/>");
        }
    }
    for v in if plot.style.as_deref() == Some("above") { Vec::new() } else { ticks } {
        let (x, y) = at(0, 0, v);
        let _ = write!(svg, "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"{TEXT}\">{}</text>", x - 4.0, y + 4.0, escape(&label(v, scale.step)));
    }
}

/// What the label of a tile says, as the series' labels compose it: its name, its value. `None` without labels.
fn tile_label(series: &calc_host::chart::SeriesView, tile: &crate::hierarchy::Tile, value: f64) -> Option<String> {
    let labels = series.labels.as_ref().filter(|labels| !labels.deleted)?;
    let mut parts = Vec::new();
    if labels.series {
        parts.push(series.name.clone());
    }
    if labels.category {
        parts.push(tile.name.clone());
    }
    if labels.value {
        parts.push(tile.point.and_then(|j| shown_value(series, j)).unwrap_or_else(|| label(value, 0.)));
    }
    (!parts.is_empty()).then(|| parts.join(labels.between()))
}

/// An Excel 2016 treemap (dc-zjsg.6): the series' hierarchy as squarified rectangles, all tiles of a top-level branch in
/// its palette colour with white lines between them, a tile's name at its foot and a branch's at the head of its first
/// tile (Excel 16.0.20625).
fn treemap_marks(svg: &mut String, chart: &ChartView, plot: &PlotView, area: Area) {
    use crate::hierarchy::{Rect, Tile, hierarchy, squarify};
    let Some(series) = plot.series.first() else { return };
    let roots = hierarchy(series);
    let room = font_pixels(chart) / 11.;
    plot_look(svg, chart, [area.left, area.right, area.top, area.bottom]);
    /// Draws `tiles` in `rect` under the `above` names that already stand at the head of its first tile.
    #[allow(clippy::too_many_arguments)]
    fn place(svg: &mut String, chart: &ChartView, series: &calc_host::chart::SeriesView, tiles: &[Tile], rect: Rect, root: Option<usize>, above: usize, room: f64) {
        let mut order: Vec<(usize, &Tile)> = tiles.iter().enumerate().collect();
        order.sort_by(|a, b| tile_total(b.1).total_cmp(&tile_total(a.1)));
        let refs: Vec<&Tile> = order.iter().map(|(_, t)| *t).collect();
        for (at, ((i, tile), r)) in order.iter().zip(squarify(&refs, rect)).enumerate() {
            let top = root.unwrap_or(*i);
            let colour = &chart.palette[top % chart.palette.len()];
            let (x, y, w, h) = r;
            let above = if at == 0 { above } else { 0 };
            let name = |svg: &mut String, y: f64| {
                if let Some(text) = tile_label(series, tile, tile_total(tile)) {
                    let _ = write!(svg, "<text x=\"{:.1}\" y=\"{y:.1}\" fill=\"#FFFFFF\">{}</text>", x + 5.0 * room, escape(&text));
                }
            };
            match tile.point {
                Some(j) => {
                    let _ = write!(svg, "<rect data-dnacalc=\"chart-mark\" x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"#{colour}\" stroke=\"#FFFFFF\" stroke-width=\"2\"");
                    mark(svg, 0, j, tile.value);
                    svg.push_str("/>");
                    if w > 28.0 * room && h > (above as f64 + 1.0) * 14.0 * room {
                        name(svg, y + h - 6.0 * room);
                    }
                }
                None => {
                    place(svg, chart, series, &tile.children, r, Some(top), above + 1, room);
                    if w > 28.0 * room && h > (above as f64 + 1.0) * 14.0 * room {
                        name(svg, y + (above as f64 + 1.0) * 14.0 * room);
                    }
                }
            }
        }
    }
    fn tile_total(t: &Tile) -> f64 {
        if t.children.is_empty() { t.value } else { t.children.iter().map(tile_total).sum() }
    }
    place(svg, chart, series, &roots, (area.left, area.top, area.right - area.left, area.bottom - area.top), None, 0, room);
}

/// An Excel 2016 sunburst (dc-zjsg.6): the series' hierarchy as rings of arcs from twelve o'clock clockwise, the
/// innermost ring the top level, each arc in its top-level branch's palette colour. Equal ring bands with the centre
/// hole counting as one band and 2 px white outlines (Excel-measured: dw3 Windows item 7).
fn sunburst_marks(svg: &mut String, chart: &ChartView, plot: &PlotView, area: Area) {
    use crate::hierarchy::{arcs, hierarchy};
    let Some(series) = plot.series.first() else { return };
    let roots = hierarchy(series);
    let all = arcs(&roots);
    let rings = all.iter().map(|a| a.ring + 1).max().unwrap_or(0);
    if rings == 0 {
        return;
    }
    let (cx, cy) = ((area.left + area.right) / 2.0, (area.top + area.bottom) / 2.0);
    let radius = ((area.right - area.left).min(area.bottom - area.top) / 2.0 - 4.0).max(10.0);
    plot_look(svg, chart, [area.left, area.right, area.top, area.bottom]);
    // Excel (dw3 Windows item 7): centre hole counts as one equal band beside the hierarchy rings.
    let step = radius / (rings + 1) as f64;
    let point = |r: f64, turn: f64| {
        let angle = turn * std::f64::consts::TAU;
        (cx + r * angle.sin(), cy - r * angle.cos())
    };
    for arc in &all {
        let (inner, outer) = ((arc.ring + 1) as f64 * step, (arc.ring + 2) as f64 * step);
        let colour = &chart.palette[arc.root % chart.palette.len()];
        let large = i32::from(arc.to - arc.from > 0.5);
        let full = arc.to - arc.from >= 0.9999;
        let to = if full { arc.from + 0.9999 } else { arc.to };
        let ((x0, y0), (x1, y1), (x2, y2), (x3, y3)) = (point(outer, arc.from), point(outer, to), point(inner, to), point(inner, arc.from));
        let _ = write!(
            svg,
            "<path data-dnacalc=\"chart-mark\" d=\"M{x0:.1} {y0:.1}A{outer:.1} {outer:.1} 0 {large} 1 {x1:.1} {y1:.1}L{x2:.1} {y2:.1}A{inner:.1} {inner:.1} 0 {large} 0 {x3:.1} {y3:.1}Z\" fill=\"#{colour}\" stroke=\"#FFFFFF\" stroke-width=\"2\""
        );
        match arc.tile.point {
            Some(j) => mark(svg, 0, j, arc.tile.value),
            None => svg.push_str(" data-group=\"1\""),
        }
        svg.push_str("/>");
        if (arc.to - arc.from) * std::f64::consts::TAU * (inner + outer) / 2.0 > 14.0
            && let Some(text) = tile_label(series, arc.tile, arc.tile.total())
        {
            let (lx, ly) = point((inner + outer) / 2.0, (arc.from + arc.to) / 2.0);
            // The name runs outward from the middle, and never upside down (Excel 16.0.20625).
            let middle = (arc.from + arc.to) / 2.0;
            let turn = middle * 360.0 - if middle > 0.5 { 270.0 } else { 90.0 };
            let _ = write!(svg, "<text x=\"{lx:.1}\" y=\"{ly:.1}\" dy=\"0.35em\" text-anchor=\"middle\" fill=\"#FFFFFF\" transform=\"rotate({turn:.1} {lx:.1} {ly:.1})\">{}</text>", escape(&text));
        }
    }
}

/// An Excel 2016 waterfall (dc-zjsg.6): over its categories each point a column from the running total to the total
/// after it (up in accent 1, down in accent 2), a subtotal point a column from zero to its value in accent 3 that
/// sets the running total; the value axis spans zero and every total. Gap and colours as Excel's defaults (ASSUMED
/// until a side-by-side); no connector lines.
fn waterfall_marks(svg: &mut String, chart: &ChartView, plot: &PlotView, area: Area) {
    let Some(series) = plot.series.first() else { return };
    let count = series.values.len();
    if count == 0 {
        return;
    }
    let mut spans = Vec::with_capacity(count);
    let mut total = 0.0f64;
    for (j, v) in series.values.iter().enumerate() {
        let Some(v) = v.filter(|v| v.is_finite()) else {
            spans.push(None);
            continue;
        };
        if plot.subtotals.contains(&(j as u32)) {
            spans.push(Some((0.0, v, 2usize)));
            total = v;
        } else {
            spans.push(Some((total, total + v, usize::from(v < 0.0))));
            total += v;
        }
    }
    let (low, high) = spans.iter().flatten().fold((0.0f64, 0.0f64), |(a, b), (f, t, _)| (a.min(f.min(*t)), b.max(f.max(*t))));
    let Some(frame) = modern_frame(svg, chart, area, [low, high], count) else { return };
    let Frame { x0, x1, y1, room, names, .. } = frame;
    let y_of = |v: f64| frame.y(v);
    let band = (x1 - x0) / count as f64;
    // Excel (dw2 Windows item 8): a bar is the band over one plus the gap width (the file's, 0.5 without), and thin light-grey
    // connector lines run from each bar's end to the next bar.
    let bar = band / (1.0 + plot.gap_width.unwrap_or(0.5));
    let colours = [&chart.palette[0], &chart.palette[1 % chart.palette.len()], &chart.palette[2 % chart.palette.len()]];
    for (j, span) in spans.iter().enumerate() {
        let x = x0 + j as f64 * band;
        if let Some((from, to, kind)) = span {
            let (top, bottom) = (y_of(from.max(*to)), y_of(from.min(*to)));
            let _ = write!(
                svg,
                "<rect data-dnacalc=\"chart-mark\" data-kind=\"{}\" x=\"{:.1}\" y=\"{top:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#{}\"",
                ["increase", "decrease", "total"][*kind],
                x + (band - bar) / 2.0,
                bar,
                (bottom - top).max(0.5),
                colours[*kind]
            );
            let step = to - if *kind == 2 { 0.0 } else { *from };
            mark(svg, 0, j, step);
            svg.push_str("/>");
            if let Some(text) = label_text(series, j, step, None, &series.name) {
                // Beyond the end that the step reaches.
                let y = if step < 0.0 { bottom + 11.0 * room } else { top - 4.0 * room };
                let _ = write!(svg, "<text data-dnacalc=\"chart-value-label\" data-point=\"{j}\" x=\"{:.1}\" y=\"{y:.1}\" text-anchor=\"middle\" fill=\"{TEXT}\">{}</text>", x + band / 2.0, escape(&text));
            }
            if let Some(Some(_)) = spans.get(j + 1) {
                let y = y_of(*to);
                let _ = write!(svg, "<line data-dnacalc=\"chart-connector\" x1=\"{:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"#A6A6A6\" stroke-width=\"0.75\"/>", x + (band + bar) / 2.0, x + band + (band - bar) / 2.0);
            }
        }
        let text = series.categories.get(j).cloned().flatten().map(|v| text_of(&v)).unwrap_or_else(|| (j + 1).to_string());
        axis_name(svg, chart, names, (x + band / 2.0, y1 + 13.0 * room), "middle", &text);
    }
    if names.is_some_and(|id| axis_drawn(chart, id)) {
        let zero = y_of(0.0);
        modern_axis_line(svg, [x0, x1, zero, zero]);
    }
}

/// The `p`th quantile (0 to 1) of sorted `values` as Excel's box and whisker takes its quartiles: exclusive of the
/// median (QUARTILE.EXC's rank (n + 1) p) or inclusive (QUARTILE.INC's rank (n - 1) p + 1), interpolated between
/// neighbours and held to the ends.
fn quantile(values: &[f64], p: f64, inclusive: bool) -> f64 {
    let n = values.len();
    if n == 1 {
        return values[0];
    }
    let rank = if inclusive { (n as f64 - 1.0) * p + 1.0 } else { (n as f64 + 1.0) * p };
    let rank = rank.clamp(1.0, n as f64);
    let (low, frac) = (rank.floor() as usize, rank.fract());
    let a = values[low - 1];
    let b = values[low.min(n - 1)];
    a + (b - a) * frac
}

/// One box of a box and whisker: its quartiles, its whiskers' ends (the last values within 1.5 times the
/// interquartile range of the box), its mean and the values beyond the whiskers.
#[derive(Debug, PartialEq)]
struct BoxStats {
    q1: f64,
    median: f64,
    q3: f64,
    low: f64,
    high: f64,
    mean: f64,
    outliers: Vec<f64>,
}

fn box_stats(values: &[f64], inclusive: bool) -> Option<BoxStats> {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let (q1, median, q3) = (quantile(&v, 0.25, inclusive), quantile(&v, 0.5, true), quantile(&v, 0.75, inclusive));
    let reach = 1.5 * (q3 - q1);
    let inside: Vec<f64> = v.iter().copied().filter(|x| *x >= q1 - reach && *x <= q3 + reach).collect();
    Some(BoxStats {
        q1,
        median,
        q3,
        low: inside.first().copied().unwrap_or(q1).min(q1),
        high: inside.last().copied().unwrap_or(q3).max(q3),
        mean: v.iter().sum::<f64>() / v.len() as f64,
        outliers: v.iter().copied().filter(|x| *x < q1 - reach || *x > q3 + reach).collect(),
    })
}

/// An Excel 2016 box and whisker (dc-zjsg.6): the values grouped by their category (in the order categories first
/// appear; one group when there are none), a box a group and series from the first to the third quartile with the
/// median across it, whiskers to the last values within 1.5 interquartile ranges, outliers as circles and the mean
/// as an x. Box width and the marks' sizes ASSUMED until a side-by-side.
fn box_marks(svg: &mut String, chart: &ChartView, plot: &PlotView, area: Area) {
    let Some(first) = plot.series.first() else { return };
    let mut groups: Vec<String> = Vec::new();
    for c in first.categories.iter() {
        let name = c.clone().map(|v| text_of(&v)).unwrap_or_default();
        if !groups.contains(&name) {
            groups.push(name);
        }
    }
    if groups.is_empty() {
        groups.push(String::new());
    }
    let stats: Vec<Vec<Option<BoxStats>>> = plot
        .series
        .iter()
        .map(|s| {
            groups
                .iter()
                .map(|g| {
                    let values: Vec<f64> = s
                        .values
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| first.categories.is_empty() || first.categories.get(*j).cloned().flatten().map(|v| text_of(&v)).unwrap_or_default() == *g)
                        .filter_map(|(_, v)| *v)
                        .collect();
                    box_stats(&values, plot.box_inclusive)
                })
                .collect()
        })
        .collect();
    let all = stats.iter().flatten().flatten().flat_map(|b| [b.low, b.high].into_iter().chain(b.outliers.iter().copied()));
    let (low, high) = all.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    if low > high {
        return;
    }
    let Some(frame) = modern_frame(svg, chart, area, [low, high], groups.len()) else { return };
    let Frame { x0, x1, y1, room, names, .. } = frame;
    let y_of = |v: f64| frame.y(v);
    let band = (x1 - x0) / groups.len() as f64;
    // The boxes of a group take the band over one plus the gap width, with a tenth of a box between two (Excel
    // 16.0.20625, new-charts-2-in-excel.png of dc-zjsg.6).
    let count = plot.series.len().max(1) as f64;
    let group = plot.gap_width.map_or(band * 0.6, |gap| band / (1.0 + gap));
    let width = group / (count + 0.1 * (count - 1.0));
    let [mean_marker, _, outliers, _] = plot.box_visibility;
    if names.is_some_and(|id| axis_drawn(chart, id)) {
        modern_axis_line(svg, [x0, x1, y1, y1]);
    }
    for (g, name) in groups.iter().enumerate() {
        axis_name(svg, chart, names, (x0 + band * (g as f64 + 0.5), y1 + 13.0 * room), "middle", name);
        for (i, series) in plot.series.iter().enumerate() {
            let Some(b) = &stats[i][g] else { continue };
            let left = x0 + band * g as f64 + (band - group) / 2.0 + i as f64 * width * 1.1;
            let middle = left + width / 2.0;
            let colour = &series.color;
            let _ = write!(
                svg,
                "<path data-dnacalc=\"chart-whisker\" d=\"M{middle:.1} {:.1}V{:.1}M{middle:.1} {:.1}V{:.1}M{:.1} {:.1}H{:.1}M{:.1} {:.1}H{:.1}\" stroke=\"{AXIS}\" fill=\"none\"/>",
                y_of(b.q3), y_of(b.high), y_of(b.q1), y_of(b.low),
                middle - width / 4.0, y_of(b.high), middle + width / 4.0,
                middle - width / 4.0, y_of(b.low), middle + width / 4.0
            );
            let _ = write!(
                svg,
                "<rect data-dnacalc=\"chart-mark\" data-series=\"{i}\" data-point=\"{g}\" data-q1=\"{}\" data-median=\"{}\" data-q3=\"{}\" x=\"{left:.1}\" y=\"{:.1}\" width=\"{width:.1}\" height=\"{:.1}\" fill=\"#{colour}\" stroke=\"{AXIS}\"/>",
                b.q1, b.median, b.q3,
                y_of(b.q3),
                (y_of(b.q1) - y_of(b.q3)).max(0.5)
            );
            let _ = write!(svg, "<line x1=\"{left:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{AXIS}\" stroke-width=\"1.5\"/>", y_of(b.median), left + width, y_of(b.median));
            if mean_marker {
                let (x, y) = (middle, y_of(b.mean));
                let _ = write!(svg, "<path data-dnacalc=\"chart-mean\" d=\"M{:.1} {:.1}L{:.1} {:.1}M{:.1} {:.1}L{:.1} {:.1}\" stroke=\"{AXIS}\"/>", x - 3.0, y - 3.0, x + 3.0, y + 3.0, x - 3.0, y + 3.0, x + 3.0, y - 3.0);
            }
            if series.labels.as_ref().is_some_and(|labels| labels.value && !labels.deleted) {
                // The numbers of the box beside it. Their exact places are ASSUMED until an Excel side-by-side.
                let mean = mean_marker.then_some(b.mean);
                for v in [Some(b.low), Some(b.q1), Some(b.median), Some(b.q3), Some(b.high), mean].into_iter().flatten() {
                    let _ = write!(svg, "<text data-dnacalc=\"chart-value-label\" data-series=\"{i}\" data-point=\"{g}\" x=\"{:.1}\" y=\"{:.1}\" fill=\"{TEXT}\">{}</text>", left + width + 3., y_of(v) + 4., escape(&label(v, 0.)));
                }
            }
            if outliers {
                for v in &b.outliers {
                    let _ = write!(svg, "<circle data-dnacalc=\"chart-outlier\" cx=\"{middle:.1}\" cy=\"{:.1}\" r=\"2.5\" fill=\"none\" stroke=\"#{colour}\"/>", y_of(*v));
                }
            }
        }
    }
    let _ = chart;
}

/// An Excel 2016 funnel (dc-zjsg.6, dc-zjsg.15): a bar a category, top to bottom, centred, as wide against the widest
/// as its value, the category at its left, and data labels drawn only when `<cx:dataLabels>` enables them (Excel draws
/// none on an unstyled funnel, dw3-page2, and centred white values when `<cx:visibility value="1"/>` is set, dw2
/// `chartex-excel.xlsx` / `Funnel.png`).
fn funnel_marks(svg: &mut String, chart: &ChartView, plot: &PlotView, area: Area) {
    let Some(series) = plot.series.first() else { return };
    let count = series.values.len();
    let widest = series.values.iter().flatten().copied().filter(|v| v.is_finite()).fold(0.0f64, f64::max);
    if count == 0 || widest <= 0.0 {
        return;
    }
    let names = modern_axis(chart, "catAx", "l");
    let room = if names.is_some_and(|id| axis_named(chart, id)) { 60.0 } else { 0.0 };
    let (x0, x1, y0, y1) = (area.left + room, area.right, area.top, area.bottom);
    plot_look(svg, chart, [x0, x1, y0, y1]);
    // Excel draws no gridlines on a funnel, although its file and its object model can have them.
    if names.is_some_and(|id| axis_drawn(chart, id)) {
        modern_axis_line(svg, [x0, x0, y0, y1]);
    }
    let (middle, band) = ((x0 + x1) / 2.0, (y1 - y0) / count as f64);
    // A bar is the band over one plus the gap width (the file's; Excel's own funnel writes 0.06).
    let bar = band / (1.0 + plot.gap_width.unwrap_or(0.06));
    for (j, v) in series.values.iter().enumerate() {
        let y = y0 + j as f64 * band;
        let text = series.categories.get(j).cloned().flatten().map(|v| text_of(&v)).unwrap_or_else(|| (j + 1).to_string());
        axis_name(svg, chart, names, (x0 - 4.0, y + band / 2.0 + 4.0), "end", &text);
        // Excel draws no bar for a negative value (dw2 Windows item 8).
        let Some(v) = v.filter(|v| v.is_finite() && *v >= 0.0) else { continue };
        let w = (x1 - x0) * v / widest;
        let _ = write!(
            svg,
            "<rect data-dnacalc=\"chart-mark\" x=\"{:.1}\" y=\"{:.1}\" width=\"{w:.1}\" height=\"{:.1}\" fill=\"#{}\"",
            middle - w / 2.0,
            y + (band - bar) / 2.0,
            bar,
            series.color
        );
        mark(svg, 0, j, v);
        svg.push_str("/>");
        if let Some(text) = label_text(series, j, v, None, &series.name) {
            let _ = write!(
                svg,
                "<text data-dnacalc=\"chart-data-label\" data-series=\"0\" data-point=\"{j}\" x=\"{middle:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"#FFFFFF\">{}</text>",
                y + band / 2.0 + 4.0,
                escape(&text)
            );
        }
    }
}

/// A radar's series over spokes, one spoke a category clockwise from twelve o'clock: its value axis as rings
/// (polygons) at the scale's ticks, labelled up the first spoke; each series a closed line (`standard`), with markers
/// (`marker`), or filled (`filled`). A gap breaks the line. Marker size and label offsets are ASSUMED until an Excel
/// side-by-side.
fn radar_marks(svg: &mut String, chart: &ChartView, plot: &PlotView, area: Area) {
    let scale = match calc_host::chart::category_scale(chart, plot) {
        Ok(scale) => scale,
        Err(message) => {
            axis_notice(svg, &area, &message);
            return;
        }
    };
    let Ok(axes) = calc_host::chart::value_axes(&chart.axes, &plot.axis_ids, false) else {
        return;
    };
    let value_axis = axes[0].id;
    let grid = gridline_color(chart, value_axis);
    let category_axis = chart.axes.iter().find(|a| plot.axis_ids.contains(&a.id) && a.id != value_axis).map_or(0, |a| a.id);
    let (rings, spokes) = (gridline_stroke(chart, value_axis, false), gridline_stroke(chart, category_axis, false).is_some());
    let count = plot.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    if count == 0 {
        return;
    }
    let (cx, cy) = ((area.left + area.right) / 2.0, (area.top + area.bottom) / 2.0);
    let (value_room, category_room) = (axis_room(chart, value_axis), axis_room(chart, category_axis));
    let radius = ((area.right - area.left).min(area.bottom - area.top) / 2.0 - 18.0 * category_room).max(4.0);
    let angle = |j: usize| (-90.0 + 360.0 * j as f64 / count as f64).to_radians();
    let at = |t: f64, j: usize| (cx + radius * t * angle(j).cos(), cy + radius * t * angle(j).sin());
    let fraction = |v: f64| scale.position(v);
    plot_look(svg, chart, [area.left, area.right, area.top, area.bottom]);
    // Rings and spokes.
    if let Some(stroke) = gridline_stroke(chart, value_axis, true) {
        for t in minor_ticks(chart, value_axis, &scale).into_iter().filter_map(fraction) {
            let ring: Vec<String> = (0..count).map(|j| at(t, j)).map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
            let _ = write!(svg, "<polygon data-dnacalc=\"chart-gridline\" data-axis=\"{value_axis}\" data-minor=\"true\" points=\"{}\" fill=\"none\" {stroke}/>", ring.join(" "));
        }
    }
    for v in scale.ticks() {
        let Some(t) = fraction(v) else { continue };
        let mut d = String::new();
        for j in 0..count {
            let (x, y) = at(t, j);
            let _ = write!(d, "{}{x:.1} {y:.1} ", if j == 0 { "M" } else { "L" });
        }
        if let Some(stroke) = &rings {
            let _ = write!(svg, "<path data-dnacalc=\"chart-radar-ring\" data-axis=\"{value_axis}\" d=\"{d}Z\" fill=\"none\" {stroke}/>");
        }
        let (x, y) = at(t, 0);
        let _ = write!(
            svg,
            "<text data-chart-text=\"axis:{value_axis}\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"{TEXT}\">{}</text>",
            x - 3.0,
            y + 4.0 * value_room,
            escape(&axis_label(chart, value_axis, v, scale.step))
        );
    }
    let categories = plot.series.iter().find(|s| !s.categories.is_empty()).map(|s| s.categories.clone()).unwrap_or_default();
    for j in 0..count {
        let (x, y) = at(1.0, j);
        if spokes {
            let _ = write!(svg, "<line data-dnacalc=\"chart-radar-spoke\" data-axis=\"{category_axis}\" x1=\"{cx:.1}\" y1=\"{cy:.1}\" x2=\"{x:.1}\" y2=\"{y:.1}\" stroke=\"{grid}\"/>");
        }
        let (lx, ly) = (cx + (radius + 10.0) * angle(j).cos(), cy + (radius + 10.0) * angle(j).sin());
        let anchor = if (lx - cx).abs() < 1.0 { "middle" } else if lx > cx { "start" } else { "end" };
        let text = categories.get(j).cloned().flatten().map(|v| text_of(&v)).unwrap_or_else(|| (j + 1).to_string());
        let _ = write!(
            svg,
            "<text data-chart-text=\"axis:{category_axis}\" x=\"{lx:.1}\" y=\"{:.1}\" text-anchor=\"{anchor}\" fill=\"{TEXT}\">{}</text>",
            ly + 4.0 * category_room,
            escape(&text)
        );
    }
    svg.push_str(SHADOWS);
    let filled = plot.style.as_deref() == Some("filled");
    let mut data_labels = String::new();
    for (i, series) in plot.series.iter().enumerate() {
        let points: Vec<Option<(f64, f64, f64)>> = (0..count)
            .map(|j| series.values.get(j).copied().flatten().and_then(|v| fraction(v).map(|t| (at(t, j), v))).map(|((x, y), v)| (x, y, v)))
            .collect();
        let whole = points.iter().all(Option::is_some);
        let mut d = String::new();
        let mut joined = false;
        for p in &points {
            match p {
                Some((x, y, _)) => {
                    let _ = write!(d, "{}{x:.1} {y:.1} ", if joined { "L" } else { "M" });
                    joined = true;
                }
                None => joined = false,
            }
        }
        if whole {
            d.push('Z');
        }
        if filled {
            let _ = write!(svg, "<path d=\"{d}\" {} data-series=\"{i}\"/>", self::filled(&series.paint, None, &series.color));
        } else if let Some(stroke) = line_stroke(chart, series, &series.color) {
            let _ = write!(svg, "<path d=\"{d}\" fill=\"none\" {stroke} stroke-linejoin=\"round\" data-series=\"{i}\"/>");
        }
        for (j, p) in points.iter().enumerate() {
            let Some((x, y, v)) = p else { continue };
            svg.push_str(&marker_svg(chart, series, false, j, *x, *y));
            mark(svg, i, j, *v);
            svg.push_str("/>");
            // Outside the web, away from its middle, the one place Excel has for them.
            let composed = own_label(series, j, *v);
            if let Some(text) = composed.as_ref().or(series.value_labels.get(j).and_then(Option::as_ref)) {
                let away = marker_reach(series) + 8.;
                let (lx, ly) = (x + away * angle(j).cos(), y + away * angle(j).sin() + 4.);
                let anchor = if angle(j).cos().abs() < 0.1 { "middle" } else if angle(j).cos() > 0. { "start" } else { "end" };
                let _ = write!(
                    data_labels,
                    "<text data-dnacalc=\"chart-value-label\" data-series=\"{i}\" data-point=\"{j}\" x=\"{lx:.1}\" y=\"{ly:.1}\" text-anchor=\"{anchor}\"{}>{}</text>",
                    label_look(series, j),
                    escape(text)
                );
            }
        }
    }
    svg.push_str(&data_labels);
}

/// A pie's or doughnut's slices: the first series' positive values, clockwise from twelve.
/// A pie, or the rings of a doughnut: its first series is the inner ring. A pie shows its first series alone.
fn pie_marks(svg: &mut String, chart: &ChartView, plot: &PlotView, area: &Area, offset: usize) {
    let area = &pie_room(chart, area);
    note("pie", [area.left, area.top, area.right - area.left, area.bottom - area.top]);
    if let (Some(second), Some(series)) = (&plot.second, plot.series.first()) {
        plot_look(svg, chart, [area.left, area.right, area.top, area.bottom]);
        return pie_and_second(svg, chart, plot, (series, second), area, offset);
    }
    let doughnut = plot.kind == ChartKind::Doughnut;
    let rings = &plot.series[..if doughnut { plot.series.len() } else { plot.series.len().min(1) }];
    let (cx, cy) = (
        (area.left + area.right) / 2.0,
        (area.top + area.bottom) / 2.0,
    );
    // How far a slice is moved out, as a share of the radius.
    let moved = |series: &calc_host::chart::SeriesView, j: usize| {
        let own = series.exploded.iter().find(|(at, _)| *at == Some(j)).or_else(|| series.exploded.iter().find(|(at, _)| at.is_none()));
        own.map_or(0., |(_, share)| *share)
    };
    // A slice that is moved out alone passes the plot's edge (docs/research/charts-2026-12-23, second set, 1). Where all
    // of them are, the pie is ASSUMED to be smaller by what they have in common.
    let common = rings.iter().flat_map(|series| (0..series.values.len()).map(|j| moved(series, j))).fold(f64::INFINITY, f64::min);
    let common = if common.is_finite() { common } else { 0. };
    let outer = ((area.right - area.left).min(area.bottom - area.top) / 2.0 / (1. + common)).max(1.0);
    let whole = outer * (1. + common);
    note("pie", [cx - whole, cy - whole, 2. * whole, 2. * whole]);
    // Of several rings in one chart, the first one brings it.
    if offset == 0 {
        plot_look(svg, chart, [cx - whole, cx + whole, cy - whole, cy + whole]);
    }
    let inner = if doughnut { outer * plot.hole } else { 0.0 };
    let ring = (outer - inner) / rings.len().max(1) as f64;
    let mut labels = String::new();
    svg.push_str(SHADOWS);
    for (k, series) in rings.iter().enumerate() {
        let hole = inner + ring * k as f64;
        pie_ring(svg, &mut labels, chart, plot, (k, offset), ((cx, cy), hole, hole + ring), None, |j| moved(series, j) * outer);
    }
    svg.push_str(&labels);
}

/// The room that a pie or doughnut fills: one that someone placed entirely, otherwise 11 points from the chart's edge, the
/// title and the legend. Labels that may stand outside, and all those of a doughnut, take an eighth of each side and 2.75
/// points more, whatever they say and however large they are (Excel 16.0.20729, 24 charts to a hundredth of a point,
/// dc-zjsg.6).
fn pie_room(chart: &ChartView, area: &Area) -> Area {
    if chart.element_place.contains_key("plot") {
        return *area;
    }
    let labelled = chart.plots.iter().any(|plot| {
        let ring = plot.kind == ChartKind::Doughnut;
        plot.series[..if ring { plot.series.len() } else { plot.series.len().min(1) }].iter().any(|series| {
            (0..series.values.len()).any(|j| {
                (ring || !matches!(label_position(series, j), Some("ctr" | "inEnd")))
                    && label_text(series, j, 1., Some(String::new()), &series.name).is_some()
            })
        })
    });
    let edge = |titled: bool| if titled { 0. } else { 4.67 };
    let titled = chart.title.is_some() && !chart.title_over && (chart.legend.as_deref() != Some("t") || chart.legend_over);
    // Under a pie Excel's legend has a little more room than ours.
    let under = if chart.legend.as_deref() == Some("b") && !chart.legend_over { 4.5 } else { 0. };
    let (left, top, right, bottom) = (area.left + edge(false), area.top + edge(titled), area.right - edge(false), area.bottom - edge(false) - under);
    let less = |side: f64| if labelled { side / 16. + 2.75 * 2. / 3. } else { 0. };
    let (across, down) = (less(right - left), less(bottom - top));
    Area { left: left + across, right: (right - across).max(left + across + 2.), top: top + down, bottom: (bottom - down).max(top + down + 2.), ..*area }
}

/// A pie whose slice at the right, "Other", is told apart in a second pie or in a column. Where the two stand
/// follows from what Excel 16.0.20729 answers for `PieSliceLocation` with 24 sizes and gaps.
fn pie_and_second(
    svg: &mut String, chart: &ChartView, plot: &PlotView, (series, second): (&calc_host::chart::SeriesView, &calc_host::chart::SecondPlot), area: &Area, offset: usize,
) {
    let positive = |value: &Option<f64>| value.filter(|value| *value > 0.);
    let whole: f64 = series.values.iter().filter_map(positive).sum();
    if whole <= 0. {
        return;
    }
    let count = series.values.len();
    let shown = |at: &usize| series.values.get(*at).and_then(positive);
    let other: f64 = second.points.iter().filter_map(shown).sum();
    // In radii of the pie: the pie, the gap and the second pie. A column is half as wide as it is high, with half the
    // gap, and one that would be higher than the pie takes the height of the area instead, with the pie smaller by as
    // much (measured for 150% only; that it goes on so for other sizes is ASSUMED).
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let main = if second.bar { (2. - second.size.max(1.)).max(0.05) } else { 1. };
    let ratio = if second.bar { second.size.min(1.) / main } else { second.size };
    let breadth = if second.bar { 2. + second.gap / 2. + ratio } else { 2. + second.gap + 2. * ratio };
    let r = (width / breadth).min(height / 2. * main).max(1.);
    let small = r * ratio;
    let left = (area.left + area.right - breadth * r) / 2.;
    let middle = (area.top + area.bottom) / 2.;
    let (cx, sx) = (left + r, left + breadth * r - if second.bar { small / 2. } else { small });
    let mut labels = String::new();
    svg.push_str(SHADOWS);
    // The pie, with one slice for all that is told apart, in the middle of its right side.
    let mut first = plot.clone();
    let slices = &mut first.series[0];
    second.points.iter().filter(|at| **at < count).for_each(|at| slices.values[*at] = None);
    slices.values.push(Some(other));
    slices.categories.resize(count, None);
    slices.categories.push(Some(calc_value::CalcValue::text(calc_value::ExcelText::from_interop_assignment("Other"))));
    let half = other / whole * 180.;
    first.first_slice = 90. + half;
    pie_ring(svg, &mut labels, chart, &first, (0, offset), ((cx, middle), 0., r), None, |_| 0.);
    if other > 0. {
        if second.bar {
            // A column as high as the second pie would be, its first part on top.
            let width = small;
            let mut y = middle - small;
            for at in &second.points {
                let Some(value) = shown(at) else { continue };
                let height = value / other * 2. * small;
                let color = slice_color(chart, plot, series, *at, count + 1);
                let look = filled(&series.paint, point_paint(series, *at), &color);
                let _ = write!(svg, "<rect data-dnacalc=\"chart-mark\" x=\"{:.1}\" y=\"{y:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" {look}", sx - width / 2.);
                mark(svg, offset, *at, value);
                svg.push_str("/>");
                if let Some(text) = label_text(series, *at, value, Some(shown_share(chart, series, *at, value / whole)), &series.name) {
                    let _ = write!(
                        labels, "<text data-dnacalc=\"chart-data-label\" data-series=\"{offset}\" data-point=\"{at}\" x=\"{sx:.1}\" y=\"{:.1}\" text-anchor=\"middle\"{}>{}</text>",
                        y + height / 2. + 4., label_look(series, *at), escape(&text)
                    );
                }
                y += height;
            }
        } else {
            let mut told = plot.clone();
            let slices = &mut told.series[0];
            (0..count).filter(|at| !second.points.contains(at)).for_each(|at| slices.values[at] = None);
            slices.values.push(None);
            // Its first slice begins where the slice for it ends.
            told.first_slice = 90. + half;
            pie_ring(svg, &mut labels, chart, &told, (0, offset), ((sx, middle), 0., small), Some(whole), |_| 0.);
        }
        if second.lines && !second.line.no_line {
            // From the corners of the slice to the top and the bottom of what stands beside it.
            let turn = half.to_radians();
            let end = if second.bar { sx - small / 2. } else { sx };
            let color = second.line.line.as_deref().unwrap_or(&chart.defaults.axis);
            let width = second.line.width.unwrap_or(chart.defaults.grid_width);
            for side in [-1., 1.] {
                let (x, y) = (cx + r * turn.cos(), middle + side * r * turn.sin());
                let _ = write!(
                    svg, "<path data-dnacalc=\"chart-series-line\" d=\"M{x:.1} {y:.1}L{end:.1} {:.1}\" fill=\"none\" stroke=\"#{}\"{}{}/>",
                    middle + side * small, escape(color), thickness(width), dashes(second.line.dash.as_deref(), width)
                );
            }
        }
    }
    svg.push_str(&labels);
}

/// The color of a slice that states none, among `count` slices.
fn slice_color(chart: &ChartView, plot: &PlotView, series: &calc_host::chart::SeriesView, at: usize, count: usize) -> String {
    if plot.vary_colors && !series.explicit_color { calc_host::chart::automatic_colour(&chart.palette, at, count) } else { series.color.clone() }
}
/// The slices of series `k` between the radii `hole` and `r`, each moved out by `moved` pixels. `whole` is what the shares
/// that labels show are of, where that is more than the slices of the ring.
#[allow(clippy::too_many_arguments)]
fn pie_ring(
    svg: &mut String,
    labels: &mut String,
    chart: &ChartView,
    plot: &PlotView,
    (k, offset): (usize, usize),
    ((cx, cy), hole, r): ((f64, f64), f64, f64),
    whole: Option<f64>,
    moved: impl Fn(usize) -> f64,
) {
    let series = &plot.series[k];
    let total: f64 = series.values.iter().flatten().filter(|v| **v > 0.0).sum();
    if total <= 0.0 {
        return;
    }
    let mut angle = plot.first_slice.to_radians();
    /// The chart area begins four points from the chart's edge.
    const EDGE: f64 = 4. * 4. / 3.;
    // The labels that find no place inside.
    let mut outer: Vec<(f64, String, (f64, f64), usize, f64)> = Vec::new();
    let slice_label = |labels: &mut String, text: &str, letters: (f64, f64), (x, y): (f64, f64), j: usize, (angle, sweep): (f64, f64)| {
        let (middle, reach) = (angle + sweep / 2. - std::f64::consts::FRAC_PI_2, if hole > 0. { (hole + r) / 2. } else { r });
        let (cx, cy) = (cx + moved(j) * middle.cos(), cy + moved(j) * middle.sin());
        // A label stays within the chart area. (That Excel moves one that would not is ASSUMED.)
        let (half_width, half_height) = half_box(text, letters);
        let within = |at: f64, half: f64, room: f64| if room > 2. * (half + EDGE) { at.clamp(half + EDGE, room - half - EDGE) } else { at };
        let (x, y) = PLACES.with_borrow(|places| places.get("chart").copied())
            .map_or((x, y), |[_, _, width, height]| (within(x, half_width, width), within(y, half_height, height)));
        let _ = write!(
            labels,
            "<text data-dnacalc=\"chart-data-label\" data-series=\"{}\" data-point=\"{j}\" x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\"{}{}>{}</text>",
            k + offset,
            y + letters.0 * 0.34,
            label_look(series, j),
            leader_of(series, j, (cx + reach * middle.cos(), cy + reach * middle.sin()), &[cx, cy, hole, r, angle, sweep]),
            escape(text)
        );
    };
    for (j, value) in series.values.iter().enumerate() {
        let Some(v) = value.filter(|v| *v > 0.0) else {
            continue;
        };
        let sweep = v / total * std::f64::consts::TAU;
        let away = moved(j);
        let middle = angle + sweep / 2. - std::f64::consts::FRAC_PI_2;
        let (cx, cy) = (cx + away * middle.cos(), cy + away * middle.sin());
        let point = |angle: f64, radius: f64| {
            let a = angle - std::f64::consts::FRAC_PI_2;
            (cx + radius * a.cos(), cy + radius * a.sin())
        };
        let color = slice_color(chart, plot, series, j, series.values.len());
        let look = filled(&series.paint, point_paint(series, j), &color);
        let large = i32::from(sweep > std::f64::consts::PI);
        let d = if sweep >= std::f64::consts::TAU - 1e-9 {
            // One slice is the whole circle.
            let circle = |r: f64, turn: u8| {
                format!("M{cx:.1} {:.1}a{r:.1} {r:.1} 0 1 {turn} 0 {:.1}a{r:.1} {r:.1} 0 1 {turn} 0 {:.1}Z", cy - r, 2.0 * r, -2.0 * r)
            };
            // The hole runs the other way round, so that it stays empty.
            if hole > 0.0 { circle(r, 1) + &circle(hole, 0) } else { circle(r, 1) }
        } else {
            let (ax, ay) = point(angle, r);
            let (bx, by) = point(angle + sweep, r);
            let (hx, hy) = point(angle + sweep, hole);
            let (gx, gy) = point(angle, hole);
            if hole > 0.0 {
                format!(
                    "M{ax:.1} {ay:.1}A{r:.1} {r:.1} 0 {large} 1 {bx:.1} {by:.1}L{hx:.1} {hy:.1}A{hole:.1} {hole:.1} 0 {large} 0 {gx:.1} {gy:.1}Z"
                )
            } else {
                format!(
                    "M{cx:.1} {cy:.1}L{ax:.1} {ay:.1}A{r:.1} {r:.1} 0 {large} 1 {bx:.1} {by:.1}Z"
                )
            }
        };
        let _ = write!(
            svg,
            "<path data-dnacalc=\"chart-mark\" d=\"{d}\" {look}"
        );
        mark(svg, k + offset, j, v);
        svg.push_str("/>");
        note(&format!("slice:{}:{j}", k + offset), [cx, cy, hole, r]);
        note(&format!("slice-turn:{}:{j}", k + offset), [angle, sweep, 0., 0.]);
        // The slice's label (dc-zjsg.6): inside, or past its edge for `outEnd`. Where Excel moves the label of a narrow
        // slice outside is not known, so it stays inside here.
        if let Some(text) = label_text(series, j, v, Some(shown_share(chart, series, j, v / whole.unwrap_or(total))), &series.name) {
            // Excel writes `bestFit` for a label that was moved, and measures the way from where its series puts it.
            let place = label_position(series, j).filter(|place| *place != "bestFit")
                .or_else(|| series.labels.as_ref().and_then(|labels| labels.position.as_deref()));
            let pixels = label_pixels(chart, series);
            let letters = (pixels, wide_pixels(chart, series.labels.as_ref().map(|labels| &labels.text), chart.text_style.bold == Some(true), pixels));
            let turn = angle + sweep / 2.;
            // A label is at most a fifth of the chart wide.
            let widest = PLACES.with_borrow(|places| places.get("chart").map_or(f64::INFINITY, |chart| chart[2])) / 5. * 1.03 - 8.;
            let whole = wrapped(&text, letters.1, widest);
            let (text, (x, y)) = match place {
                Some("outEnd") => { let at = outside(&whole, letters, r, middle); (whole, (cx + at.0, cy + at.1)) }
                Some("ctr") => (whole, point(turn, (r + hole) / 2.)),
                _ if hole > 0. => (whole, point(turn, (r + hole) / 2.)),
                // The inside end: the box ends 2.5 points before the circle, measured from the pie's middle.
                Some("inEnd") => {
                    let (half_width, half_height) = half_box(&whole, letters);
                    let half = (half_width / middle.cos().abs().max(1e-9)).min(half_height / middle.sin().abs().max(1e-9));
                    (whole, point(turn, (r - 3.3 - half).max(0.)))
                }
                // The best place is inside of the slice, in more lines where that helps, else outside of the pie: as near
                // as at the outside end, and farther out where another such label is in the way.
                _ => {
                    let fitting = (2..=8).rev().map(|eighths| wrapped(&text, letters.1, widest.min(2. * r) * f64::from(eighths) / 8.))
                        .find(|text| fits_slice(text, letters, r, (angle, sweep)));
                    if let Some(text) = fitting {
                        let reach = inside_reach(&text, letters, r, middle);
                        (text, point(turn, reach))
                    } else {
                        outer.push((sweep, whole, letters, j, angle));
                        angle += sweep;
                        continue;
                    }
                }
            };
            slice_label(labels, &text, letters, (x, y), j, (angle, sweep));
        }
        angle += sweep;
    }
    // Those that found no room inside touch the circle from outside, the last slice first. Where another one is in the
    // way a label moves by its own height at most towards the pie's side, or farther out (Excel 16.0.20729 does both,
    // dc-zjsg.6). That the shorter way is taken is ASSUMED.
    let mut beside: Vec<[f64; 4]> = Vec::new();
    for (sweep, text, letters, j, angle) in outer.into_iter().rev() {
        let middle = angle + sweep / 2. - std::f64::consts::FRAC_PI_2;
        let (cx, cy) = (cx + moved(j) * middle.cos(), cy + moved(j) * middle.sin());
        let ((half_width, half_height), at) = (half_box(&text, letters), outside(&text, letters, r - 4., middle));
        let place = |away: f64, along: f64| {
            let (x, y) = (cx + at.0 + away * middle.cos(), cy + at.1 + away * middle.sin() - along * middle.sin().signum());
            ([x - half_width, y - half_height, x + half_width, y + half_height], (x, y))
        };
        let free = |[left, top, right, bottom]: [f64; 4]| {
            beside.iter().all(|other| right <= other[0] + 2. || left >= other[2] - 2. || bottom <= other[1] || top >= other[3])
        };
        let (own, at) = (0..80).map(|step| f64::from(step) * 2.).flat_map(|step| [place(0., step.min(half_height * 2.)), place(step, 0.)])
            .find(|(own, _)| free(*own)).unwrap_or_else(|| place(0., 0.));
        beside.push(own);
        slice_label(labels, &text, letters, at, j, (angle, sweep));
    }
}

/// Half of the box of a label: its text with 3 points at the sides and 1.5 above and below. Its letters have a size and,
/// for how wide they are, that of [`wide_pixels`].
fn half_box(text: &str, (pixels, wide_pixels): (f64, f64)) -> (f64, f64) {
    let (wide, rows) = (lines(text, wide_pixels).0, text.matches('\n').count() as f64);
    let more = rows * LINE * pixels;
    (wide / 2. + 4., (pixels * LINE + more) / 2. + 2.)
}

/// Where the middle of a label's box is that stands outside of a pie of radius `r` in the direction `angle`, counted from
/// the pie's middle. Its side is 3.4 points past the circle. It is beside its point where that is at the pie's left or
/// right, and moves up or down with it until, 55 degrees above or below, its corner is there. Over the last 19 degrees it
/// moves to the middle above or below the pie (Excel 16.0.20729, 40 labels within half a point, dc-zjsg.6).
fn outside(text: &str, letters: (f64, f64), r: f64, angle: f64) -> (f64, f64) {
    let (half_width, half_height) = half_box(text, letters);
    let (right, down) = (angle.cos(), angle.sin());
    let steep = down.abs().asin().to_degrees();
    let x = (r + 4.5) * right + half_width * right.signum() * (1. - ((steep - 71.) / 19.).clamp(0., 1.));
    let y = (r + if steep < 55. { 4.5 } else { 3.4 }) * down + half_height * down.signum() * (steep / 55.).min(1.);
    (x, y)
}

/// Whether a label's text at its best place lies within its slice.
fn fits_slice(text: &str, letters: (f64, f64), r: f64, (start, sweep): (f64, f64)) -> bool {
    // Excel moves a label a little to the side instead, but never out of a narrow slice.
    let close = (sweep / 4.).min(0.1);
    let angle = start + sweep / 2. - std::f64::consts::FRAC_PI_2;
    let reach = inside_reach(text, letters, r, angle);
    let (half_width, half_height) = half_box(text, letters);
    let (half_width, half_height) = (half_width - 4., half_height - 2.);
    let (x, y) = (reach * angle.cos(), reach * angle.sin());
    reach > 0. && [(-1., -1.), (-1., 1.), (1., -1.), (1., 1.)].iter().all(|(right, down)| {
        let (x, y) = (x + right * half_width, y + down * half_height);
        let turn = (y.atan2(x) + std::f64::consts::FRAC_PI_2 - start + close).rem_euclid(std::f64::consts::TAU);
        x.hypot(y) <= r && turn <= sweep + 2. * close
    })
}

/// How far from the middle of a pie of radius `r` a label stands in the direction `angle`, so that the outermost corner of
/// its box is on the circle. The box has Excel's margins of 3 points at the sides and 1.5 above and below (measured in
/// Excel 16.0.20625's pictures of two pies with six labels each, dc-zjsg.6).
fn inside_reach(text: &str, letters: (f64, f64), r: f64, angle: f64) -> f64 {
    let (half_width, half_height) = half_box(text, letters);
    let along = angle.cos().abs() * half_width + angle.sin().abs() * half_height;
    let room = along * along + r * r - half_width * half_width - half_height * half_height;
    if room > 0. { (room.sqrt() - along).max(0.) } else { 0. }
}

/// The pixels of a series' data labels: their own size, or the chart's.
fn label_pixels(chart: &ChartView, series: &calc_host::chart::SeriesView) -> f64 {
    series.labels.as_ref().and_then(|labels| labels.text.size).filter(|n| (100..=40900).contains(n))
        .map_or_else(|| font_pixels(chart), |n| f64::from(n) / 100. * 96. / 72.)
}

/// The attributes that write a series' data labels as the file says. The chart's own look fills in what it leaves out.
fn label_look(series: &calc_host::chart::SeriesView, j: usize) -> String {
    let own = |labels: &calc_host::ChartLabels| labels.points.iter().find(|(at, _)| *at as usize == j).map(|(_, own)| text_look(&own.text));
    series.labels.as_ref().map_or_else(|| format!(" fill=\"{TEXT}\""), |labels| own(labels).unwrap_or_else(|| text_look(&labels.text)))
}
/// The color, size, weight, slant and font of a text.
fn text_look(text: &calc_host::chart::ChartTextStyle) -> String {
    let color = text.color.as_ref().map_or_else(|| TEXT.to_owned(), |color| format!("#{}", escape(color)));
    let mut look = format!(" fill=\"{color}\"");
    if let Some(size) = text.size.filter(|n| (100..=40900).contains(n)) {
        let _ = write!(look, " font-size=\"{:.2}\"", f64::from(size) / 100. * 96. / 72.);
    }
    if let Some(bold) = text.bold {
        let _ = write!(look, " font-weight=\"{}\"", if bold { "700" } else { "400" });
    }
    if let Some(italic) = text.italic {
        let _ = write!(look, " font-style=\"{}\"", if italic { "italic" } else { "normal" });
    }
    if let Some(family) = &text.family {
        let _ = write!(look, " font-family=\"{}\"", escape(&format!("\"{}\",Calibri,'Segoe UI',system-ui,sans-serif", family.replace(['\\', '"'], ""))));
    }
    look
}

/// The `dLblPos` for point `j` of `series`: the point's own `<c:dLbl><c:dLblPos>` when present, else the series'
/// `<c:dLbls><c:dLblPos>` (dc-zjsg.6).
fn label_position<'a>(series: &'a calc_host::chart::SeriesView, j: usize) -> Option<&'a str> {
    let all = series.labels.as_ref()?;
    all.points
        .iter()
        .find(|(idx, _)| *idx as usize == j)
        .and_then(|(_, own)| own.position.as_deref())
        .or(all.position.as_deref())
}

/// A point's data label as the series' `dLbls` composes it (dc-zjsg.6): its series name, category, value and (in a
/// pie) percentage in Excel's order, joined by the separator (see `ChartLabels::between`); the value as
/// its cell shows it, else in General; the percentage rounded to a whole percent. `None` without labels.
fn label_text(series: &calc_host::chart::SeriesView, j: usize, value: f64, share: Option<String>, name: &str) -> Option<String> {
    let all = series.labels.as_ref()?;
    // A point's own `dLbl` replaces the series' setting for it.
    let labels = all.points.iter().find(|(idx, _)| *idx as usize == j).map_or(all, |(_, own)| own);
    if labels.deleted {
        return None;
    }
    let category = || series.categories.get(j).cloned().flatten().map(|v| text_of(&v)).unwrap_or_else(|| (j + 1).to_string());
    let value = || shown_value(series, j).unwrap_or_else(|| label(value, 0.0));
    // An empty cell of the range leaves its place empty, and one beyond the range has none.
    let cell = || series.label_cells.get(j).map(|cell| cell.clone().unwrap_or_default());
    let size = || series.sizes.get(j).copied().flatten().map(|size| label(size, 0.0));
    if let Some(shown) = shown_cell(series, j) {
        let field = |kind: &str| match kind {
            "CELLRANGE" => cell(),
            "SERIESNAME" => Some(name.to_owned()),
            "CATEGORYNAME" | "XVALUE" => Some(category()),
            "VALUE" | "YVALUE" => Some(value()),
            "BUBBLESIZE" => size(),
            _ => share.clone(),
        };
        return Some(if labels.fields { calc_host::label_with_fields(&shown, field) } else { shown });
    }
    let mut parts = Vec::new();
    if labels.cells && let Some(cell) = cell() {
        parts.push(cell);
    }
    if labels.series {
        parts.push(name.to_owned());
    }
    if labels.category {
        parts.push(category());
    }
    if labels.value {
        parts.push(value());
    }
    if labels.bubble_size && let Some(size) = size() {
        parts.push(size);
    }
    if labels.percent && let Some(share) = share {
        parts.push(share);
    }
    (!parts.is_empty() || labels.legend_key).then(|| parts.join(labels.between()))
}

/// The value of the point `j` in the number format of its label, else as its cell shows it.
fn shown_value(series: &calc_host::chart::SeriesView, j: usize) -> Option<String> {
    [&series.formatted_values, &series.label_values].into_iter().find_map(|texts| texts.get(j)?.clone())
}

/// The share of the point `j` of the whole: rounded to a percent, or in the number format of labels that say nothing of
/// the value, which would have that format.
fn shown_share(chart: &ChartView, series: &calc_host::chart::SeriesView, j: usize, share: f64) -> String {
    let own = series.labels.as_ref().map(|all| (all, all.points.iter().find(|(at, _)| *at as usize == j).map_or(all, |(_, own)| own)));
    own.filter(|(_, own)| !own.value).and_then(|(all, own)| own.number_format.as_ref().or(all.number_format.as_ref())).filter(|(_, linked)| !linked)
        .and_then(|(code, _)| calc_func::cell_text(&chart.format_profile, chart.date_system, &calc_value::CalcValue::number(share), code).ok())
        .unwrap_or_else(|| format!("{}%", (share * 100.0).round()))
}

/// What the label of the point `j` shows, where that is the text of a cell.
fn shown_cell(series: &calc_host::chart::SeriesView, j: usize) -> Option<String> {
    let (_, own) = series.labels.as_ref()?.points.iter().find(|(idx, _)| *idx as usize == j)?;
    own.source.as_ref().filter(|_| !own.deleted)?.cache.first()?.clone()
}

/// The label of the point `j` that `value_labels` doesn't give.
fn own_label(series: &calc_host::chart::SeriesView, j: usize, value: f64) -> Option<String> {
    if series.value_labels.is_empty() { label_text(series, j, value, None, &series.name) } else { shown_cell(series, j) }
}

/// The label of point `j` beside its mark, which reaches `reach` from its middle `(x, y)`: where the file says, else at
/// the right.
fn point_label(out: &mut String, series: &calc_host::chart::SeriesView, (i, j): (usize, usize), value: f64, (x, y): (f64, f64), reach: f64) {
    let composed = own_label(series, j, value);
    let Some(text) = composed.as_ref().or(series.value_labels.get(j).and_then(Option::as_ref)) else { return };
    let leader = leader_of(series, j, (x, y), &[]);
    let (x, y, anchor) = match label_position(series, j) {
        Some("ctr") => (x, y + 4., "middle"),
        Some("t") => (x, y - reach - 4., "middle"),
        Some("b") => (x, y + reach + 12., "middle"),
        Some("l") => (x - reach - 4., y + 4., "end"),
        _ => (x + reach + 4., y + 4., "start"),
    };
    let _ = write!(
        out,
        "<text data-dnacalc=\"chart-value-label\" data-series=\"{i}\" data-point=\"{j}\" x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"{anchor}\"{}{leader}>{}</text>",
        label_look(series, j),
        escape(text)
    );
}

/// How far a point's marker reaches from its middle.
fn marker_reach(series: &calc_host::chart::SeriesView) -> f64 {
    series.marker.as_ref().map_or(0., |marker| marker.size / 2.)
}

/// A scatter plot's markers, on value axes for X and Y.
fn scatter_marks(svg: &mut String, chart: &ChartView, plot: &PlotView, area: Area, layout: Option<ScatterLayout>) {
    let axes = match plot_axes(chart, plot) {
        Ok(axes) => axes,
        Err(message) => {
            axis_notice(svg, &area, &message);
            return;
        }
    };
    let (x_axis, y_axis) = (axes[0].id, axes[1].id);
    let series = plot
        .series
        .iter()
        .map(|s| (calc_host::chart::scatter_x_values(s), s))
        .collect::<Vec<_>>();
    if !series.iter().any(|(xs, s)| {
        xs.iter()
            .zip(&s.values)
            .any(|(x, y)| x.is_some() && y.is_some())
    }) {
        return;
    }
    let offset = layout.map_or(0, |l| l.offset);
    let xscale = if plot.kind == ChartKind::Bubble && axes[0].log_base.is_none() {
        calc_host::chart::bubble_scale(chart, plot, axes[0], true)
    } else {
        let (low, high) =
            calc_host::chart::scatter_scale_ranges(plot, axes[0].log_base.is_some(), axes[1].log_base.is_some()).0;
        calc_host::chart::chart_scale(low, high, Some(axes[0]))
    };
    let yscale = layout.map_or_else(|| calc_host::chart::scatter_scale(chart, &[plot], axes[1]), |l| Ok(l.y));
    let xscale = layout.and_then(|l| l.x).map_or(xscale, Ok);
    let (xscale, yscale) = match (xscale, yscale) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(message), _) | (_, Err(message)) => {
            axis_notice(svg, &area, &message);
            return;
        }
    };
    let (xmin, xmax, xstep) = (xscale.minimum, xscale.maximum, xscale.step);
    let (ymin, ymax, ystep) = (yscale.minimum, yscale.maximum, yscale.step);
    let widest = axis_label(chart, y_axis, ymax, ystep).len().max(axis_label(chart, y_axis, ymin, ystep).len()) as f64;
    // Each axis crosses the other at zero, and its numbers stand beside it.
    let numbers_inside = layout.is_none() && labels_inside(chart, x_axis, &yscale);
    let heights_inside = layout.is_none() && labels_inside(chart, y_axis, &xscale);
    let right = layout.is_some_and(|l| l.secondary);
    let above = layout.is_some() && axes[0].position.as_deref() == Some("t");
    let (x_far, y_far) = (labels_far(chart, x_axis, above), labels_far(chart, y_axis, right));
    let x_out = if x_far == above { tick_length(chart, x_axis) } else { 0. };
    let y_out = if y_far == right { tick_length(chart, y_axis) } else { 0. };
    let (x0, x1, y0, y1) = layout.map_or_else(
        || {
            let beside = if axis_named(chart, y_axis) && !heights_inside { numbers_wide(chart, y_axis, &yscale) + BESIDE_NUMBERS + y_out } else { 8. };
            let under = if axis_named(chart, x_axis) && !numbers_inside { 18.0 * axis_room(chart, x_axis) + x_out } else { 6. };
            let (left, right) = if y_far { (8., beside) } else { (beside, BARE) };
            let (top, bottom) = if x_far { (under, 6.) } else { (0., under) };
            (area.left + left, area.right - right, area.top + top, area.bottom - bottom)
        },
        |l| (l.x0, l.x1, l.y0, l.y1),
    );
    // Beside columns or lines X counts their categories.
    let counted = layout.filter(|l| l.x.is_none());
    let px = |x: f64| {
        let t = match counted {
            Some(l) if l.edges => (x - 1.) / (l.count - 1) as f64,
            Some(l) => (x - 0.5) / l.count as f64,
            None => xscale.position(x).unwrap_or(0.),
        };
        x0 + t * (x1 - x0)
    };
    let within = |x: f64| if counted.is_some() { (x0..=x1).contains(&px(x)) } else { xscale.position(x).is_some() };
    let py = |y: f64| {
        let t = yscale.position(y).unwrap_or(0.);
        y1 - t * (y1 - y0)
    };
    if layout.is_none() {
        plot_background(svg, chart, (x0, y0), (x1, y1));
    }
    let [x_ticks, y_ticks] = layout.map_or([true; 2], |l| l.ticks);
    let grid_line = |svg: &mut String, across: bool, v: f64, stroke: &str, (axis, minor): (u32, bool)| {
        let (from, to) = if across { ((x0, py(v)), (x1, py(v))) } else { ((px(v), y0), (px(v), y1)) };
        let _ = write!(
            svg,
            "<line data-dnacalc=\"chart-gridline\" data-axis=\"{axis}\" data-minor=\"{minor}\" x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" {stroke}/>",
            from.0, from.1, to.0, to.1
        );
    };
    for (axis, scale, across, ticks) in [(x_axis, &xscale, false, x_ticks), (y_axis, &yscale, true, y_ticks)] {
        for (minor, values) in [(true, minor_ticks(chart, axis, scale)), (false, scale.ticks())] {
            if let Some(stroke) = gridline_stroke(chart, axis, minor).filter(|_| ticks) {
                for v in values {
                    grid_line(svg, across, v, &stroke, (axis, minor));
                }
            }
        }
    }
    // Where the two axes stand.
    let upright = if right { x1 } else if layout.is_some() || xscale.reversed { x0 } else { px(crossing(chart, y_axis, &xscale)) };
    let level = if above {
        y0
    } else if layout.is_some() || yscale.reversed {
        y1 + layout.map_or(0., |l| l.under)
    } else {
        py(crossing(chart, x_axis, &yscale))
    };
    let numbers = if x_far { y0 } else if numbers_inside || layout.is_some() { level } else { y1 };
    let heights = if y_far { x1 } else if heights_inside { upright } else { x0 };
    for v in if y_ticks { yscale.ticks() } else { Vec::new() } {
        let _ = write!(
            svg,
            "<text data-chart-text=\"axis:{y_axis}\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"{}\" fill=\"{TEXT}\">{}</text>",
            if y_far { heights + 4. + y_out } else { heights - 4.0 - y_out },
            py(v) + 4.0 * axis_room(chart, y_axis),
            if y_far { "start" } else { "end" },
            escape(&axis_label(chart, y_axis, v, ystep))
        );
    }
    for v in if x_ticks { xscale.ticks() } else { Vec::new() } {
        let _ = write!(
            svg,
            "<text data-chart-text=\"axis:{x_axis}\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{TEXT}\">{}</text>",
            px(v),
            if x_far { numbers - 4. - x_out } else { numbers + 13.0 * axis_room(chart, x_axis) + x_out },
            escape(&axis_label(chart, x_axis, v, xstep))
        );
    }
    if x_ticks {
        let places: Vec<f64> = xscale.ticks().into_iter().map(px).collect();
        let minor: Vec<f64> = minor_ticks(chart, x_axis, &xscale).into_iter().map(px).collect();
        axis_svg(svg, chart, x_axis, (x0, level), (x1, level), [&places, &minor], if above { -1. } else { 1. });
    }
    if y_ticks {
        let places: Vec<f64> = yscale.ticks().into_iter().map(py).collect();
        let minor: Vec<f64> = minor_ticks(chart, y_axis, &yscale).into_iter().map(py).collect();
        axis_svg(svg, chart, y_axis, (upright, y0), (upright, y1), [&places, &minor], if right { 1. } else { -1. });
    }
    let _ = write!(
        svg,
        "<svg data-dnacalc=\"chart-plot\" data-x-min=\"{xmin}\" data-x-max=\"{xmax}\" data-y-min=\"{ymin}\" data-y-max=\"{ymax}\" {} overflow=\"hidden\">",
        window((x0, y0), (x1, y1), plot)
    );
    svg.push_str(SHADOWS);
    // A bubble plot's largest bubble is 29.5 % of the plot's smaller side across at a scale of 100% (Excel-measured), its others by area (or by width), negative and zero sizes not shown.
    let bubble = plot.kind == ChartKind::Bubble;
    let varies = varied(chart, plot, None);
    let largest = series.iter().flat_map(|(_, s)| s.sizes.iter().flatten().copied()).filter(|v| v.is_finite() && *v > 0.).fold(0.0f64, f64::max);
    // Excel (dw2 Windows item 5): the largest bubble is 29.5 % of the plot's smaller side across at 100 %.
    let biggest_radius = (x1 - x0).min(y1 - y0) * 0.1475 * plot.bubble_scale / 100.0;
    let mut data_labels = String::new();
    for (i, (xs, s)) in series.iter().enumerate() {
        if !bubble {
            let places = xs.iter().zip(&s.values).map(|(x, y)| Some((px((*x)?), py((*y)?)))).collect::<Vec<_>>();
            svg.push_str(&line_svg(chart, s, &places, varies, &format!(" data-dnacalc=\"chart-line\" data-series=\"{}\"", i + offset)));
        }
        for (j, (x, y)) in xs.iter().zip(&s.values).enumerate() {
            if let (Some(x), Some(y)) = (x, y) {
                if !within(*x) || yscale.position(*y).is_none() {
                    continue;
                }
                let color = point_color(chart, s, j, varies);
                if bubble {
                    let Some(size) = s.sizes.get(j).copied().flatten().filter(|v| v.is_finite() && *v > 0. && largest > 0.) else { continue };
                    let share = size / largest;
                    let r = biggest_radius * if plot.bubble_width { share } else { share.sqrt() };
                    let _ = write!(
                        svg,
                        "<circle data-dnacalc=\"chart-mark\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"{r:.1}\" {}",
                        px(*x),
                        py(*y),
                        filled(&s.paint, point_paint(s, j), &color)
                    );
                    mark(svg, i + offset, j, *y);
                    let _ = write!(svg, " data-x=\"{x}\" data-size=\"{size}\"");
                    svg.push_str("/>");
                    point_label(&mut data_labels, s, (i + offset, j), *y, (px(*x), py(*y)), r);
                    continue;
                }
                svg.push_str(&marker_svg(chart, s, varies, j, px(*x), py(*y)));
                mark(svg, i + offset, j, *y);
                let _ = write!(svg, " data-x=\"{x}\"");
                svg.push_str("/>");
                point_label(&mut data_labels, s, (i + offset, j), *y, (px(*x), py(*y)), marker_reach(s));
            }
        }
    }
    // Error bars along y (about the value) and along x (about the x value) (dc-zjsg.6).
    for (i, (xs, s)) in series.iter().enumerate() {
        for bars in &s.error_bars {
            let across = bars.direction.as_deref() == Some("x");
            let along: Vec<Option<f64>> = if across { xs.clone() } else { s.values.clone() };
            for (j, extent) in calc_host::chart::error_extents(bars, &along).into_iter().enumerate() {
                let (Some((low, high, _)), Some(Some(x)), Some(Some(y))) = (extent, xs.get(j), s.values.get(j)) else { continue };
                let cap = bars.end_cap.then_some(4.0);
                if across {
                    error_bar_svg(svg, i, j, (px(low), py(*y)), (px(high), py(*y)), cap, bars);
                } else {
                    error_bar_svg(svg, i, j, (px(*x), py(low)), (px(*x), py(high)), cap, bars);
                }
            }
        }
    }
    // Trendlines over the x values (dc-zjsg.6).
    for (i, (xs, s)) in series.iter().enumerate() {
        let xy: Vec<(f64, f64)> = xs.iter().zip(&s.values).filter_map(|(x, y)| Some(((*x)?, (*y)?))).collect();
        let (low, high) = xy.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
        for (place, (t, colour)) in s.trendlines.iter().enumerate() {
            let mut xy = xy.clone();
            xy.sort_by(|a, b| a.0.total_cmp(&b.0));
            let Some(points) = trendline_points(t, &xy, low, high) else { continue };
            let drawn: Vec<(f64, f64)> = points.into_iter().filter(|(x, y)| within(*x) || yscale.position(*y).is_some()).map(|(x, y)| (px(x), py(y))).collect();
            trendline_svg(svg, (i + offset, place), t, colour, &drawn);
            trendline_label(&mut data_labels, chart, t, &xy, &drawn, x1);
        }
    }
    svg.push_str("</svg>");
    svg.push_str(&data_labels);
}

#[cfg(test)]
#[allow(dead_code)]
#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
mod zip_support;

#[cfg(test)]
mod tests {
    use super::*;
    use calc_host::chart::error_extents;

    /// dc-zjsg.6: a box and whisker's statistics as Excel's help defines them: QUARTILE.EXC's or QUARTILE.INC's
    /// quartiles, whiskers to the last values within 1.5 interquartile ranges, the rest outliers.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__box_and_whisker_quartiles_whiskers_and_outliers() {
        let values = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 40.0];
        // QUARTILE.EXC(1..9, 40; 1) = 2.75, (; 3) = 8.25; QUARTILE.INC = 3.25 and 7.75; the median 5.5.
        let exclusive = box_stats(&values, false).unwrap();
        assert_eq!((exclusive.q1, exclusive.median, exclusive.q3), (2.75, 5.5, 8.25));
        // 1.5 x 5.5 = 8.25 past the box: 40 is an outlier, the upper whisker ends at 9.
        assert_eq!((exclusive.low, exclusive.high, exclusive.outliers.clone()), (1.0, 9.0, vec![40.0]));
        let inclusive = box_stats(&values, true).unwrap();
        assert_eq!((inclusive.q1, inclusive.q3), (3.25, 7.75));
        assert!((exclusive.mean - 8.5).abs() < 1e-12);
    }

    /// dc-zjsg.6: a title that is too long for the chart goes on in another line, and the plot makes room for it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_title_that_is_too_long_goes_on_in_another_line() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
        let bytes = include_bytes!("../../calc-host/tests/fixtures/dc_6yw/charts.xlsx").to_vec();
        let book = HostSession::open(std::sync::Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let mut chart = book.host().charts(book.host().sheets()[0].id()).0[0].clone();
        let place = |svg: &str, name: &str| -> Vec<f64> {
            let tag = svg.split(&format!("<rect data-place=\"{name}\"")).nth(1).unwrap().split('>').next().unwrap();
            ["x", "y", "width", "height"].iter().map(|name| number_in(tag, name).unwrap()).collect()
        };
        let shown = |svg: &str| -> Vec<String> {
            let text = svg.split("data-dnacalc=\"chart-title\"").nth(1).unwrap().split("</text>").next().unwrap();
            text.split("em\">").skip(1).map(|line| line.split('<').next().unwrap().to_owned()).collect()
        };
        let short = chart_svg(&chart, 480., 288.);
        assert!(shown(&short).is_empty());
        chart.title = Some("On-site and off-site habitat retention by category\nand biodiversity units".into());
        let wide = chart_svg(&chart, 1200., 288.);
        assert_eq!(shown(&wide), ["On-site and off-site habitat retention by category", "and biodiversity units"]);
        let narrow = chart_svg(&chart, 300., 288.);
        let lines = shown(&narrow);
        assert!(lines.len() > 2 && lines.join(" ") == chart.title.as_deref().unwrap().replace('\n', " "), "{lines:?}");
        let title = place(&narrow, "title");
        assert!(title[0] >= 0. && title[0] + title[2] <= 300., "{title:?}");
        assert!(place(&narrow, "plot-inside")[1] > title[1] + title[3] && place(&short, "plot-inside")[1] < title[1] + title[3]);
        // One word is never cut in two.
        assert_eq!(wrapped("Unbreakablelongname of it", 20., 60.), "Unbreakablelongname\nof it");
    }

    /// dc-3zb90: what lies in a chart is drawn over it, at its share of the chart's size or in its own.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_shapes_in_a_chart_are_drawn_over_it() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-shapes.xlsx").to_vec();
        let book = HostSession::open(std::sync::Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let (charts, _) = book.host().charts(book.host().sheets()[0].id());
        let svg = chart_svg(charts.iter().find(|chart| chart.name == "3-D Column").unwrap(), 400., 200.);
        let (_, shapes) = svg.split_once("data-dnacalc=\"chart-shapes\"").unwrap();
        for part in [
            "translate(40.00 10.00)", ">Target met</tspan>", "#FFF2CC", "translate(200.00 40.00)", "#C00000",
            "translate(300.00 120.00)", "<svg width=\"40.00\" height=\"20.00\"><image", "data:image/png;base64,",
        ] {
            assert!(shapes.contains(part), "no {part}: {shapes}");
        }
        assert!(!chart_svg(charts.iter().find(|chart| chart.name == "Radar marker").unwrap(), 400., 200.).contains("chart-shapes"));
    }

    /// Excel draws nothing but the area of a chart that has no series yet.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_chart_without_series_is_blank() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-shapes.xlsx").to_vec();
        let book = HostSession::open(std::sync::Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let mut chart = book.host().charts(book.host().sheets()[0].id()).0.into_iter().find(|chart| chart.name == "Radar marker").unwrap();
        chart.plots.iter_mut().for_each(|plot| plot.series.clear());
        let svg = chart_svg(&chart, 400., 200.);
        assert!(svg.contains("<rect") && !svg.contains("<text") && !svg.contains("<path") && !svg.contains("<line"), "{svg}");
    }

    /// dc-zjsg.6: charts that leave things out are drawn with Excel's defaults for them. The two workbooks are made by
    /// docs/research/charts-2026-12-23/make-charts.py and make-charts-more.py; that folder holds Excel's readings.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn what_a_file_leaves_out_is_drawn_as_excel_draws_it() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
        use std::sync::Arc;
        let files: [&[u8]; 2] = [
            include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-defaults.xlsx"),
            include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-defaults-more.xlsx"),
        ];
        let mut drawn = std::collections::BTreeMap::new();
        for bytes in files {
            let book = HostSession::open(Arc::new(MemorySource::new(bytes.to_vec())), &OpenPolicy::default(), HostOptions::default()).unwrap();
            for sheet in book.host().sheets() {
                for chart in book.host().charts(sheet.id()).0 {
                    let svg = chart_svg(&chart, 504., 315.);
                    assert!(!svg.contains("chart-notice"), "{}: {svg}", chart.name);
                    drawn.insert(chart.name.clone(), svg);
                }
            }
        }
        let count = |name: &str, text: &str| drawn[name].matches(text).count();
        let has = |name: &str, texts: &[&str]| {
            for text in texts {
                assert!(count(name, text) > 0, "{name} has no {text}: {}", drawn[name]);
            }
        };
        // 1: markers whatever the plot says, sized by the line; the workbook has no theme, so the line is 3 points wide.
        for name in ["1a", "1b", "1d", "1c"] {
            has(name, &["stroke-width=\"4\"", "l6.0 6.0-6.0 6.0-6.0-6.0z"]);
        }
        // Twelve series: the first round of colors is darker, the second is the accents.
        has("1a", &["#0F4E6A", "#156082", "#4EA72E"]);
        // 2: smooth without `c:smooth`, straight with 0.
        for name in ["2a", "2b", "2c"] {
            has(name, &["C"]);
            assert!(drawn[name].contains(" C") && !drawn["1b"].contains(" C"));
        }
        // 3: the scales of axes.tsv, a second X axis under the first, and nine categories for X = 9.
        has("3b", &["data-x-max=\"10\" data-y-min=\"0\" data-y-max=\"25\""]);
        has("3d", &["data-x-max=\"50\" data-y-min=\"0\" data-y-max=\"14\"", "data-x-max=\"50\" data-y-min=\"0\" data-y-max=\"25\""]);
        has("3e", &["data-x-max=\"10\"", "data-x-max=\"50\""]);
        let names = |name: &str| count(name, "data-chart-text=\"axis:1\"");
        assert_eq!(names("3c"), 9);
        // 5 and 6: black gridlines, minor ones too, on a deleted axis; and a color for each point, in the legend too.
        for name in ["5a", "6a", "6b"] {
            has(name, &["stroke=\"#000000\"", "stroke=\"#BCBCBC\"", "#E97132", "#A02B93"]);
            assert_eq!(count(name, "data-dnacalc=\"chart-legend\""), 5);
        }
        assert_eq!(count("5a", "chart-axis-line"), 1);
        assert_eq!(count("9a", "data-dnacalc=\"chart-legend\""), 1);
        assert_eq!(count("9a", "#E97132"), 0);
        // 7: shares with a negative one.
        let axis = |name: &str, low: &str, high: &str, unit: &str| {
            has(name, &[&format!("data-axis-min=\"{low}\" data-axis-max=\"{high}\" data-axis-unit=\"{unit}\"")]);
        };
        axis("7a", "-0.6", "1", "0.2");
        axis("7b", "-0.6", "1", "0.2");
        axis("7c", "0", "1", "0.1");
        axis("7d", "0", "1", "0.1");
        axis("7e", "0", "1", "0.1");
        let first = |name: &str| drawn[name].split("chart-legend\"").nth(1).unwrap().split("aria-label=\"").nth(1).unwrap().chars().next();
        assert_eq!((first("7a"), first("7b"), first("7c")), (Some('M'), Some('P'), Some('M')));
        // A negative column is white with a black edge, unless the file says 0.
        has("9b", &["fill=\"#FFFFFF\" stroke=\"#000000\""]);
        assert_eq!(count("9c", "#FFFFFF"), 0);
        // 4: the plot on the secondary axes lies on top, and stands last in the legend, though the file has it first.
        assert!(drawn["4c"].find("data-plot=\"1\"") < drawn["4c"].find("data-plot=\"0\""));
        assert!(drawn.values().all(|svg| svg.contains(" rx=\"10\"")));
    }

    /// A line goes straight past a point at #N/A, in one color or in many, as where it joins the points beside empty cells.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_line_goes_straight_past_na() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-defaults.xlsx").to_vec();
        let book = HostSession::open(std::sync::Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        for vary in [false, true] {
            let mut chart = book.host().charts(book.host().sheets()[0].id()).0.into_iter().find(|chart| chart.name == "1b").unwrap();
            chart.plots[0].series.truncate(1);
            chart.plots[0].vary_colors = vary;
            chart.blanks_spanned = false;
            chart.plots[0].series[0].values[1] = None;
            let broken = chart_svg(&chart, 504., 315.);
            chart.plots[0].series[0].passed = vec![1];
            let past = chart_svg(&chart, 504., 315.);
            chart.plots[0].series[0].passed.clear();
            chart.blanks_spanned = true;
            assert_ne!(past, broken);
            assert_eq!(past, chart_svg(&chart, 504., 315.));
        }
    }

    /// chart-rings.xlsx (made with XlsxWriter): rings, turned and moved slices, gradients and error bars on a stack.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__rings_gradients_and_stacked_error_bars_draw() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-rings.xlsx");
        let source = std::sync::Arc::new(MemorySource::new(bytes.to_vec()));
        let mut book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let (charts, unread) = book.host().charts(book.host().sheets()[0].id());
        assert_eq!((charts.len(), unread), (5, 0));
        let drawn: Vec<String> = charts.iter().map(|chart| chart_svg(chart, 420., 260.)).collect();
        let marks = |svg: &str| svg.split('<').filter(|tag| tag.contains("chart-mark")).map(str::to_owned).collect::<Vec<_>>();
        let start = |tag: &str| -> (f64, f64) {
            let (x, y) = tag.split(" d=\"M").nth(1).unwrap().split('A').next().unwrap().split_once(' ').unwrap();
            (x.parse().unwrap(), y.split('L').next().unwrap().parse().unwrap())
        };
        // Four slices of the inner ring, three of the outer one, whose last value is 0; the rings are equally wide.
        let rings = marks(&drawn[0]);
        assert_eq!(rings.iter().filter(|tag| tag.contains("data-series=\"0\"")).count(), 4);
        assert_eq!(rings.iter().filter(|tag| tag.contains("data-series=\"1\"")).count(), 3);
        let radii = |tag: &str| -> Vec<f64> { tag.split('A').skip(1).map(|arc| arc.split(' ').next().unwrap().parse().unwrap()).collect() };
        let (inner, outer) = (radii(&rings[0]), radii(&rings[4]));
        assert!((inner[1] / outer[0] - 0.4).abs() < 0.01 && (inner[0] - outer[1]).abs() < 0.01, "{inner:?} {outer:?}");
        assert!((inner[0] - inner[1] - (outer[0] - outer[1])).abs() < 0.2);
        // A quarter turn: the first slice starts at the right, level with the middle.
        let turned = marks(&drawn[1]);
        let hole = radii(&turned[0]);
        assert!((hole[1] / hole[0] - 0.75).abs() < 0.01);
        let (x, y) = start(&turned[0]);
        assert!(turned.iter().all(|tag| start(tag).0 <= x), "{turned:?}");
        let lowest = turned.iter().map(|tag| start(tag).1).fold(0., f64::max);
        assert!(y < lowest && lowest <= y + hole[0] + 0.1, "{y} {lowest}");
        // The second slice of the pie is moved out by a quarter of the radius along its middle, which points right.
        let pie = marks(&drawn[2]);
        let (first, second) = (start(&pie[0]), start(&pie[1]));
        let radius = radii(&pie[0])[0];
        let moved = ((second.0 - first.0).hypot(second.1 - first.1)) / radius;
        assert!((moved - 0.25).abs() < 0.01 && (second.0 - first.0) / radius > 0.24, "{moved}");
        // Gradients: down the columns through three colors, from the middle outward behind the chart, each defined once.
        let svg = &drawn[3];
        assert!(svg.contains("<linearGradient id=\"gradient-1\" x1=\"0.5000\" y1=\"0.0000\" x2=\"0.5000\" y2=\"1.0000\"><stop offset=\"0\" stop-color=\"#FF0000\"/><stop offset=\"0.25\" stop-color=\"#FFFF00\"/>"), "{svg}");
        assert!(svg.contains("<radialGradient id=\"gradient-0\"") && !svg.contains(GRADIENT));
        assert!(marks(svg).iter().all(|tag| tag.contains("fill=\"url(#gradient-1)\"")));
        // The error bars of the upper series stand around its top.
        let tops: Vec<String> = marks(&drawn[4]).into_iter().filter(|tag| tag.contains("data-series=\"1\"")).collect();
        let number = |tag: &str, name: &str| -> f64 {
            tag.split(&format!(" {name}=\"")).nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
        };
        let bar = drawn[4].split('<').find(|tag| tag.contains("chart-error-bar")).unwrap();
        let ends = bar.split(" d=\"M").nth(1).unwrap().split(['M', '"']).next().unwrap();
        let ends: Vec<f64> = ends.split('L').map(|end| end.split(' ').nth(1).unwrap().parse().unwrap()).collect();
        assert!(((ends[0] + ends[1]) / 2. - number(&tops[0], "y")).abs() < 0.2, "{bar} {}", tops[0]);
    }

    /// chart-versions-12.xlsx and chart-versions-none.xlsx (docs/research/charts-2026-12-23/make-charts-versions.py): the
    /// same charts, in a file of Excel 2007 and in one of an unknown program.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__the_program_that_wrote_the_file_decides_what_is_left_out() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
        let drawn = |bytes: &[u8]| -> Vec<String> {
            let source = std::sync::Arc::new(MemorySource::new(bytes.to_vec()));
            let mut book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
            assert!(book.dispatch(SkinIntent::Recalculate).accepted());
            let (charts, unread) = book.host().charts(book.host().sheets()[0].id());
            assert_eq!((charts.len(), unread), (5, 0));
            charts.iter().map(|chart| chart_svg(chart, 504., 315.)).collect()
        };
        let older = drawn(include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-versions-12.xlsx"));
        let other = drawn(include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-versions-none.xlsx"));
        let tags = |svg: &str, what: &str| svg.split('<').filter(|tag| tag.contains(what)).map(str::to_owned).collect::<Vec<_>>();
        let number = |tag: &str, name: &str| -> f64 {
            tag.split(&format!(" {name}=\"")).nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
        };
        let lines = |svg: &str| tags(svg, "stroke-linejoin").into_iter().map(|tag| tag.split(" d=\"").nth(1).unwrap().split('"').next().unwrap().to_owned()).collect::<Vec<_>>();
        // Straight lines, or smooth ones; square corners, or round ones; the plot under the title, or behind it.
        assert!(lines(&older[0]).iter().all(|d| !d.contains('C')) && lines(&other[0]).iter().all(|d| d.contains('C')));
        assert!(!older[0].contains(" rx=\"10\"") && other[0].contains(" rx=\"10\""));
        let top = |svg: &str| number(&tags(svg, "chart-plot\"")[0], "y");
        assert!(top(&older[1]) > 40. && top(&other[1]) < 11.);
        assert!(other[1].rfind("chart-title") > other[1].rfind("chart-mark"));
        // The axes are there, with gray gridlines, or gone, with black ones.
        assert!(tags(&older[1], "chart-axis-line").len() == 2 && tags(&other[1], "chart-axis-line").is_empty());
        assert!(tags(&older[4], "chart-gridline").iter().all(|line| line.contains("#898989")));
        assert!(tags(&other[4], "chart-gridline").iter().all(|line| line.contains("#000000")));
        // One color, or one for each point; the legend lists the series, or the points.
        let legend = |svg: &str| tags(svg, "\"chart-legend\"").len();
        assert_eq!([legend(&older[1]), legend(&other[1]), legend(&older[3]), legend(&other[3])], [1, 5, 2, 5]);
        // At the empty cell the line breaks off, or goes down to zero.
        assert_eq!((lines(&older[4])[0].matches('M').count(), tags(&older[4], "chart-mark").len()), (2, 4));
        assert_eq!(tags(&other[4], "chart-mark").len(), 5);
    }

    /// chart-rings-more.xlsx (docs/research/charts-2026-12-23/make-charts-rings.py) against Excel's pictures r2a to r7c.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__what_a_chart_leaves_out_draws_as_in_excel() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-rings-more.xlsx");
        let source = std::sync::Arc::new(MemorySource::new(bytes.to_vec()));
        let mut book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let (charts, unread) = book.host().charts(book.host().sheets()[0].id());
        assert_eq!((charts.len(), unread), (17, 0));
        let drawn = |name: &str| {
            let chart = charts.iter().find(|chart| chart.name == name).unwrap();
            let svg = chart_svg(chart, 504., 315.);
            assert!(!svg.contains("chart-notice"), "{svg}");
            svg
        };
        let tags = |svg: &str, what: &str| svg.split('<').filter(|tag| tag.contains(what)).map(str::to_owned).collect::<Vec<_>>();
        let number = |tag: &str, name: &str| -> f64 {
            tag.split(&format!(" {name}=\"")).nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
        };
        // A doughnut that states no hole has none.
        let arcs = |slice: &str| slice.split(" d=\"").nth(1).unwrap().split('"').next().unwrap().matches('A').count();
        assert!(tags(&drawn("r2a"), "chart-mark").iter().all(|slice| arcs(slice) == 1));
        // One standard deviation on a stack: the third series' bar runs from 23 to 44.3 in each category, though its axis ends at 50.
        let svg = drawn("r3a");
        let plot = &tags(&svg, "chart-plot\"")[0];
        assert_eq!(number(plot, "data-axis-max"), 50.);
        let zero = tags(&svg, "chart-mark").iter().find(|bar| bar.contains("data-series=\"0\"")).map(|bar| number(bar, "y") + number(bar, "height")).unwrap();
        let unit = tags(&svg, "chart-mark").iter().find(|bar| bar.contains("data-series=\"0\"")).map(|bar| number(bar, "height") / 3.).unwrap();
        let ends = |bar: &str| -> Vec<f64> {
            bar.split(" d=\"M").nth(1).unwrap().split(['M', '"']).next().unwrap().split('L')
                .map(|end| (zero - end.split(' ').nth(1).unwrap().parse::<f64>().unwrap()) / unit).collect()
        };
        let bars: Vec<_> = tags(&svg, "chart-error-bar").into_iter().filter(|bar| bar.contains("data-series=\"2\"")).collect();
        assert_eq!(bars.len(), 5);
        for bar in &bars {
            assert!((ends(bar)[0] - 22.9).abs() < 0.3 && (ends(bar)[1] - 44.3).abs() < 0.3, "{:?}", ends(bar));
        }
        // The axis has room for the error bars.
        assert_eq!(number(&tags(&drawn("r3d"), "chart-plot\"")[0], "data-axis-max"), 60.);
        // Crosses where no tick marks are stated: 8 and 7 * 4 along the values, 6 and 5 along the categories.
        let marks = tags(&drawn("r5b"), "chart-axis-ticks");
        assert_eq!(marks.iter().map(|path| path.matches('M').count()).collect::<Vec<_>>(), [36, 11]);
        // The labels at the far side: numbers right of the plot and names above it, and for bars the other way round.
        let places = |svg: &str, axis: u32| -> Vec<(f64, f64)> {
            tags(svg, &format!("data-chart-text=\"axis:{axis}\"")).iter().map(|tag| (number(tag, "x"), number(tag, "y"))).collect()
        };
        let window = |svg: &str| {
            let plot = tags(svg, "chart-plot\"")[0].clone();
            let (x, y) = (number(&plot, "x"), number(&plot, "y"));
            (x, y, x + number(&plot, "width"), y + number(&plot, "height"))
        };
        for (name, above, right) in [("r6a", 1, 2), ("r6b", 2, 1)] {
            let svg = drawn(name);
            let (_, y0, x1, _) = window(&svg);
            assert!(places(&svg, above).iter().all(|(_, y)| *y < y0), "{name} {:?}", places(&svg, above));
            assert!(places(&svg, right).iter().all(|(x, _)| *x > x1), "{name} {:?}", places(&svg, right));
        }
        // Bars lie, and the line over them runs from left to right.
        let svg = drawn("r7a");
        let (_, _, x1, _) = window(&svg);
        assert!(tags(&svg, "chart-mark").iter().filter(|tag| tag.starts_with("rect ")).all(|bar| number(bar, "width") > number(bar, "height")));
        assert!(svg.contains(">25</text>") && places(&svg, 4).iter().all(|(x, _)| *x > x1));
        // A pie and a doughnut lie on each other in the order of the file, and the legend has the two series.
        for (name, first) in [("r7b", 2), ("r7c", 1)] {
            let svg = drawn(name);
            let slices = tags(&svg, "chart-mark");
            assert_eq!((slices.len(), arcs(&slices[0])), (10, first), "{name}");
            assert_eq!(tags(&svg, "\"chart-legend\"").len(), 2);
        }
    }

    /// chart-looks.xlsx (made with XlsxWriter): combinations over two pairs of axes, and the looks a file gives to
    /// lines, markers, points, gridlines and areas.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__combinations_and_the_files_own_looks_draw() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-looks.xlsx");
        let source = std::sync::Arc::new(MemorySource::new(bytes.to_vec()));
        let mut book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let (charts, unread) = book.host().charts(book.host().sheets()[0].id());
        assert_eq!((charts.len(), unread), (9, 0));
        let drawn: Vec<String> = charts.iter().map(|chart| chart_svg(chart, 420., 260.)).collect();
        let tags = |svg: &str, what: &str| svg.split('<').filter(|tag| tag.contains(what)).map(str::to_owned).collect::<Vec<_>>();
        let number = |tag: &str, name: &str| -> f64 {
            tag.split(&format!(" {name}=\"")).nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
        };
        for svg in &drawn {
            assert!(!svg.contains("chart-notice"), "{svg}");
        }
        // Both value axes of the column and line chart carry numbers: Rate's on the right.
        assert!(drawn[0].contains(">0.35</text>") && drawn[0].contains(">70</text>"));
        // Two lines, the second dashed.
        assert_eq!(tags(&drawn[1], "stroke-linejoin").len(), 2);
        assert!(tags(&drawn[1], "stroke-linejoin")[1].contains("stroke-dasharray"));
        // Beside columns a scatter's X counts categories: 1.5 lies halfway between the first two columns.
        let columns: Vec<_> = tags(&drawn[2], "chart-mark").into_iter().filter(|tag| tag.starts_with("rect ")).collect();
        let middle = |tag: &str| number(tag, "x") + number(tag, "width") / 2.;
        let halfway = (middle(&columns[0]) + middle(&columns[1])) / 2.;
        let line = tags(&drawn[2], "chart-line")[0].clone();
        let start: f64 = line.split(" d=\"M").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        assert!((start - halfway).abs() < 0.2, "{start} {halfway}");
        // A smoothed scatter without markers is one curve; a scatter without a line has markers alone.
        assert!(tags(&drawn[3], "chart-line")[0].contains('C'));
        assert!(tags(&drawn[4], "chart-line").is_empty() && tags(&drawn[4], "chart-mark").len() == 10);
        // The transparent columns are there without a fill, one column is red, and the deleted axis leaves no trace.
        let bars = tags(&drawn[5], "chart-mark");
        assert_eq!(bars.iter().filter(|bar| bar.contains("fill=\"none\"")).count(), 5);
        assert_eq!(bars.iter().filter(|bar| bar.contains("fill=\"#FF0000\"")).count(), 1);
        assert!(!drawn[5].contains("chart-gridline"));
        assert!(tags(&drawn[5], "chart-axis-tick\"").iter().all(|tag| tag.contains("visibility=\"hidden\"")));
        assert!(drawn[6].contains("fill=\"#111111\"") && drawn[6].contains("fill=\"#888888\""));
        // Areas, major gridlines 2 pixels wide in blue, minor ones between them.
        assert!(drawn[7].contains("fill=\"#222244\"") && drawn[7].contains("fill=\"#FFFFCC\""));
        let lines = tags(&drawn[7], "chart-gridline");
        assert_eq!(lines.iter().filter(|line| line.contains("stroke=\"#0000FF\" stroke-width=\"2.00\"")).count(), 9);
        assert_eq!(lines.len(), 9 + 8 * 4);
        // Bars over bars, the second axis' numbers above the plot.
        assert!(drawn[8].contains(">0.4</text>") && tags(&drawn[8], "chart-mark").len() == 10);
    }

    /// dc-zjsg.6: 3-D column and pie charts are drawn flat; radar (marker, filled), bubble and stock (high-low-close,
    /// open-high-low-close with up/down bars) charts are drawn from their own plots.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__three_d_radar_bubble_and_stock_charts_draw() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, SkinIntent};
        use std::sync::Arc;
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-kinds.xlsx");
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
        let mut book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let (charts, unread) = book.host().charts(book.host().sheets()[0].id());
        assert_eq!((charts.len(), unread), (22, 0));
        let svg = |name: &str| chart_svg(charts.iter().find(|c| c.name == name).unwrap(), 600., 350.);
        let count = |svg: &str, needle: &str| svg.matches(needle).count();
        for name in ["3-D Column", "3-D Pie", "Radar marker", "Radar filled", "Bubble", "Stock HLC", "Stock OHLC", "3-D Line", "Line trends", "Scatter exp", "Line drops", "Column sd", "Pie labels", "Column labels", "Waterfall", "Funnel", "Box", "Histogram", "Pareto", "Treemap", "Sunburst", "Surface"] {
            let drawn = svg(name);
            assert!(!drawn.contains("is not drawn here") && !drawn.contains("chart-notice"), "{name}: {drawn}");
        }
        // Trendlines (dc-zjsg.6): B's linear fit over Mon..Fri (10, 12, 9, 11, 14: y = 9.1 + 0.7x) drawn from category 1
        // to 6 (forward 1); C's polynomial and moving average; the scatter's exponential in red.
        let line = charts.iter().find(|c| c.name == "Line trends").unwrap();
        let (t, _) = &line.plots[0].series[0].trendlines[0];
        assert_eq!((t.kind.as_str(), t.forward.as_deref()), ("linear", Some("1")));
        let points = trendline_points(t, &[(1., 10.), (2., 12.), (3., 9.), (4., 11.), (5., 14.)], 1.0, 5.0).unwrap();
        assert_eq!(points.len(), 2);
        assert!((points[0].1 - 9.8).abs() < 1e-9 && (points[1].0 - 6.0).abs() < 1e-12 && (points[1].1 - 13.3).abs() < 1e-9, "{points:?}");
        let moving = &line.plots[0].series[1].trendlines[1].0;
        assert_eq!(trendline_points(moving, &[(1., 18.), (2., 20.), (3., 15.)], 1.0, 3.0).unwrap(), vec![(2.0, 19.0), (3.0, 17.5)]);
        let quad = &line.plots[0].series[1].trendlines[0].0;
        let fitted = trendline_points(quad, &[(1., 1.), (2., 4.), (3., 9.), (4., 16.)], 1.0, 4.0).unwrap();
        assert!(fitted.iter().all(|(x, y)| (y - x * x).abs() < 1e-9), "{fitted:?}");
        assert_eq!(count(&svg("Line trends"), "data-dnacalc=\"chart-trendline\""), 3);
        let scatter = svg("Scatter exp");
        assert_eq!(count(&scatter, "data-dnacalc=\"chart-trendline\""), 1);
        assert!(scatter.contains("stroke=\"#FF0000\" stroke-width=\"2\" stroke-dasharray"), "{scatter}");
        // Drop lines (one for each day), high-low lines (five days) and error bars (dc-zjsg.6).
        let drops = svg("Line drops");
        assert_eq!((count(&drops, "chart-drop-line"), count(&drops, "chart-high-low"), count(&drops, "chart-error-bar")), (5, 5, 10));
        let line = charts.iter().find(|c| c.name == "Line drops").unwrap();
        let fixed = error_extents(&line.plots[0].series[0].error_bars[0], &[Some(10.0), None]);
        assert_eq!(fixed, vec![Some((9.0, 11.0, 10.0)), None]);
        let percent = &line.plots[0].series[1].error_bars[0];
        assert!(!percent.end_cap);
        assert_eq!(error_extents(percent, &[Some(20.0)]), vec![Some((20.0, 22.0, 20.0))]);
        // One standard deviation (n - 1) about the mean of 10, 12, 9, 11, 14: 11.2 +- 1.9235...
        let column = charts.iter().find(|c| c.name == "Column sd").unwrap();
        let sd = error_extents(&column.plots[0].series[0].error_bars[0], &column.plots[0].series[0].values);
        let (low, high, centre) = sd[0].unwrap();
        assert!((centre - 11.2).abs() < 1e-9 && (high - low - 2.0 * 3.7f64.sqrt()).abs() < 1e-9, "{sd:?}");
        assert_eq!(count(&svg("Column sd"), "chart-error-bar"), 5);
        assert_eq!(count(&svg("Scatter exp"), "chart-error-bar"), 5);
        // Labels composed from the dLbls (dc-zjsg.6): category and whole percent on the pie (Mon is 10 of 56: 18%),
        // series name and value with the stated separator on the columns.
        let pie = svg("Pie labels");
        assert_eq!(count(&pie, "chart-data-label"), 5);
        assert!(pie.contains(">Mon</tspan>") && pie.contains(">18%</tspan>"), "{pie}");
        let columns = svg("Column labels");
        assert!(columns.contains(">Low; 10</text>"), "{columns}");
        // Per-point labels: point 1 its own parts (category and value, ": "), point 2 none.
        assert!(columns.contains(">Tue: 12</text>") && columns.contains(">Low; 11</text>") && !columns.contains(">Low; 9</text>"), "{columns}");
        // Excel 2016 charts (dc-zjsg.6): a waterfall of 10, -3, 4, -2 and the subtotal 9 steps 0-10, 10-7, 7-11, 11-9,
        // then stands 0-9; a funnel of five centred bars; a treemap kept, said not drawn.
        // Excel's connector lines between waterfall bars (dw2 Windows item 8): four between five bars.
        assert_eq!(count(&svg("Waterfall"), "chart-connector"), 4);
        // Standard error from the deviations about the mean (Excel-measured: 0.86 for 10, 12, 9, 11, 14), standard
        // deviation one bar about the mean.
        let bars = |kind: &str| calc_host::ChartErrorBars {
            direction: None,
            kind: Some("both".into()),
            value_type: Some(kind.into()),
            value: None,
            end_cap: true,
            plus: None,
            minus: None,
            paint: Default::default(),
        };
        let values = [Some(10.0), Some(12.0), Some(9.0), Some(11.0), Some(14.0)];
        let (low, high, _) = error_extents(&bars("stdErr"), &values)[0].unwrap();
        assert!(((high - low) / 2.0 - 0.8602).abs() < 0.001, "{low} {high}");
        let (low, high, centre) = error_extents(&bars("stdDev"), &values)[3].unwrap();
        assert!((centre - 11.2).abs() < 1e-9 && (low - 9.28).abs() < 0.01 && (high - 13.12).abs() < 0.01, "{low} {high}");
        let waterfall = charts.iter().find(|c| c.name == "Waterfall").unwrap();
        assert_eq!((waterfall.plots[0].kind.clone(), waterfall.plots[0].subtotals.clone()), (ChartKind::Waterfall, vec![4]));
        assert_eq!(waterfall.plots[0].series[0].values, vec![Some(10.0), Some(-3.0), Some(4.0), Some(-2.0), Some(9.0)]);
        let drawn = svg("Waterfall");
        assert_eq!((count(&drawn, "data-kind=\"increase\""), count(&drawn, "data-kind=\"decrease\""), count(&drawn, "data-kind=\"total\"")), (2, 2, 1));
        assert_eq!(count(&svg("Funnel"), "<rect data-dnacalc=\"chart-mark\""), 5);
        // A surface over three series of five points: 4 x 2 cells, filled unless the file says wireframe.
        let surface = svg("Surface");
        assert_eq!(count(&surface, "<path data-dnacalc=\"chart-mark\""), 8, "{surface}");
        // A treemap over B2:B6 in two levels: five leaves in two parents; a sunburst of C: seven arcs, two of them parents.
        let tree = svg("Treemap");
        assert_eq!(count(&tree, "<rect data-dnacalc=\"chart-mark\""), 5, "{tree}");
        assert!(["Early", "Late"].iter().all(|branch| tree.contains(&format!(">{branch}</text>"))), "{tree}");
        let burst = svg("Sunburst");
        assert_eq!((count(&burst, "<path data-dnacalc=\"chart-mark\""), count(&burst, "data-group")), (7, 2), "{burst}");
        // A box over B2:C6 (10, 12, 9, 11, 14, 18, 20, 15, 22, 19): QUARTILE.EXC 10.75 and 19.25, median 14.5.
        let boxed = svg("Box");
        assert!(boxed.contains("data-q1=\"10.75\" data-median=\"14.5\" data-q3=\"19.25\""), "{boxed}");
        assert_eq!((count(&boxed, "chart-mean"), count(&boxed, "chart-outlier")), (1, 0));
        // A histogram over C2:C6 (18, 20, 15, 22, 19) by 3 from 15: [15, 18], (18, 21], (21, 24] hold 2, 2 and 1; the
        // Pareto sorts them and adds the cumulative line.
        let histogram = svg("Histogram");
        assert_eq!(count(&histogram, "<rect data-dnacalc=\"chart-mark\""), 3, "{histogram}");
        assert!(histogram.contains(">[15, 18]</text>") && histogram.contains(">(18, 21]</text>") && !histogram.contains("chart-pareto"), "{histogram}");
        let pareto = svg("Pareto");
        assert!(count(&pareto, "chart-pareto") == 1 && pareto.contains(">100%</text>"), "{pareto}");
        assert_eq!(charts.iter().find(|c| c.name == "Pareto").unwrap().plots[0].series.len(), 1);
        // The drawing reader takes those frames for charts, not unread objects (their text-box fallbacks unread too).
        let sheet = book.host().sheets()[0].id();
        assert_eq!(book.host().loaded().sheet(sheet).unwrap().shapes().unread, 0);
        assert!(book.host().shapes(sheet).is_empty());
        // Two series of five columns; five slices.
        assert_eq!(count(&svg("3-D Column"), "<rect data-dnacalc=\"chart-mark\""), 10);
        assert!(charts.iter().find(|c| c.name == "3-D Column").unwrap().plots[0].three_d);
        assert_eq!(count(&svg("3-D Pie"), "data-dnacalc=\"chart-mark\""), 5);
        // A 3-D line with its depth axis: two lines of five points, the depth axis left out.
        assert_eq!(count(&svg("3-D Line"), "<circle data-dnacalc=\"chart-mark\""), 10);
        // A radar: a ring per tick, two series with visible markers; the filled one a filled path.
        let radar = svg("Radar marker");
        assert!(count(&radar, "chart-radar-ring") >= 3, "{radar}");
        // The first series has diamonds and the second squares, in the plot and in the legend.
        assert_eq!(count(&radar, "<path data-dnacalc=\"chart-mark\" d=\"M"), 10, "{radar}");
        assert_eq!((count(&radar, "l4.0 4.0-4.0 4.0"), count(&radar, "h8.0v8.0")), (6, 6), "{radar}");
        assert!(svg("Radar filled").contains("Z\" fill=\"#"));
        // Bubbles sized by area: the largest (21 at Thu) has twice the radius of a size a quarter of it would.
        let bubble = svg("Bubble");
        assert_eq!(count(&bubble, "<circle data-dnacalc=\"chart-mark\""), 5);
        let radius = |size: &str| {
            let at = bubble.find(&format!("data-size=\"{size}\"")).unwrap();
            let tag = &bubble[bubble[..at].rfind("<circle").unwrap()..at];
            let r = tag.split(" r=\"").nth(1).unwrap().split('"').next().unwrap();
            r.parse::<f64>().unwrap()
        };
        let (big, small) = (radius("21"), radius("11"));
        assert!((small / big - (11.0f64 / 21.0).sqrt()).abs() < 0.02, "{big} {small}");
        // Stock: a high-low line per day; HLC closes as ticks, OHLC as up/down boxes.
        let hlc = svg("Stock HLC");
        assert_eq!(count(&hlc, "chart-high-low"), 5);
        assert_eq!(count(&hlc, "<line data-dnacalc=\"chart-mark\""), 5);
        let ohlc = svg("Stock OHLC");
        assert_eq!(count(&ohlc, "chart-high-low"), 5);
        assert_eq!(count(&ohlc, "<rect data-dnacalc=\"chart-mark\""), 5);
        // Mon opens 10, closes 16: an up (white) box; Tue opens 12, closes 12 (equal: up).
        assert!(ohlc.contains("fill=\"#FFFFFF\""));
    }

    /// dc-zjsg.6 (dw4): a per-point `<c:dLbl>` uses its own `dLblPos` when present on both column and pie charts,
    /// leaving other points on the series position.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dw4_dc_zjsg_6__per_point_dlbl_uses_own_dlbl_pos() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, SkinIntent};
        use std::sync::Arc;
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-kinds.xlsx");
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
        let mut book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let (charts, _) = book.host().charts(book.host().sheets()[0].id());
        let attr = |tag: &str, name: &str| -> f64 {
            let needle = format!("{name}=\"");
            tag.split(&needle).nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
        };
        let label_tag = |svg: &str, kind: &str, point: usize| -> String {
            let needle = format!("data-dnacalc=\"{kind}\"");
            let pt = format!("data-point=\"{point}\"");
            svg.split('<')
                .find(|t| t.starts_with("text ") && t.contains(&needle) && t.contains(&pt))
                .unwrap_or_else(|| panic!("missing {kind} point {point} in {svg}"))
                .to_owned()
        };

        // Column: equal values, point 0 has its own dLblPos="inBase" while point 1 uses the series default outEnd.
        let mut col = charts.iter().find(|c| c.name == "Column labels").unwrap().clone();
        col.plots[0].series[0].values = vec![Some(10.0), Some(10.0)];
        let mut series_labels = col.plots[0].series[0].labels.clone().unwrap();
        series_labels.value = true;
        series_labels.series = false;
        series_labels.category = false;
        series_labels.percent = false;
        series_labels.position = None;
        series_labels.points.clear();
        let mut own = series_labels.clone();
        own.position = Some("inBase".into());
        series_labels.points.push((0, own));
        col.plots[0].series[0].labels = Some(series_labels);
        let col_svg = chart_svg(&col, 600., 350.);
        let y0 = attr(&label_tag(&col_svg, "chart-value-label", 0), "y");
        let y1 = attr(&label_tag(&col_svg, "chart-value-label", 1), "y");
        assert!(y0 > y1 + 40.0, "expected point 0 (inBase) well below point 1 (outEnd): y0={y0}, y1={y1}");

        // Pie: equal slices, point 0 has its own dLblPos="outEnd" while point 1 stays on series bestFit.
        let mut pie = charts.iter().find(|c| c.name == "Pie labels").unwrap().clone();
        pie.plots[0].series[0].values = vec![Some(10.0), Some(10.0)];
        let mut pie_labels = pie.plots[0].series[0].labels.clone().unwrap();
        pie_labels.value = true;
        pie_labels.category = false;
        pie_labels.percent = false;
        pie_labels.position = Some("bestFit".into());
        pie_labels.points.clear();
        let mut pie_own = pie_labels.clone();
        pie_own.position = Some("outEnd".into());
        pie_labels.points.push((0, pie_own));
        pie.plots[0].series[0].labels = Some(pie_labels);
        let pie_svg = chart_svg(&pie, 600., 350.);
        let t0 = label_tag(&pie_svg, "chart-data-label", 0);
        let t1 = label_tag(&pie_svg, "chart-data-label", 1);
        let [left, _, wide, _] = places(&pie, 600., 350., false)["plot"];
        assert!(attr(&t0, "x") > left + wide + 5., "expected point 0 (outEnd) outside: {t0}");
        assert!(attr(&t1, "x") > left + 5. && attr(&t1, "x") < left + wide / 2., "expected point 1 inside: {t1}");

        // The labels' own look comes before the chart's.
        assert!(t1.contains("fill=\"#000000\"") && !t1.contains("font-size"), "{t1}");
        let text = &mut pie.plots[0].series[0].labels.as_mut().unwrap().text;
        (text.color, text.size) = (Some("404040".into()), Some(900));
        pie.text_style.color = Some("595959".into());
        let tag = label_tag(&chart_svg(&pie, 600., 350.), "chart-data-label", 1);
        assert!(tag.contains("fill=\"#404040\" font-size=\"12.00\""), "{tag}");
    }

    /// The labels of a pie that Excel 16.0.20625 made on 23 December 2026 (dc-zjsg.6), measured in its picture from the
    /// middle of a circle of 82 pixels.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__a_pie_label_stands_with_a_corner_against_the_circle() {
        for (text, x, y) in [("3", 21., -66.), ("5", 68., -20.), ("4", 49., 49.), ("2", 7., 71.), ("6", -50., 50.), ("7", -49., -48.)] {
            let (x, y): (f64, f64) = (x, y);
            let reach = inside_reach(text, (12., 12.), 82., y.atan2(x));
            assert!((reach - x.hypot(y)).abs() < 2.5, "{text}: {reach} for {}", x.hypot(y));
        }
        assert_eq!(inside_reach("a label wider than its pie", (12., 12.), 40., 0.), 0.);
    }

    /// dc-zjsg.6 (dw4): assertions for the Excel-measured chart details landed in acbfa9d4 (dw2 Windows results):
    /// funnel omits negative values, stock close tick is 3 px, down bars are #595959, largest bubble is 29.5% of
    /// plot height, sysDot trendline dash is `0 4`, and column data labels default to `outEnd`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dw4_dc_zjsg_6__excel_measured_chart_details_from_acbfa9d4() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, SkinIntent};
        use std::sync::Arc;
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-kinds.xlsx");
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
        let mut book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let (charts, _) = book.host().charts(book.host().sheets()[0].id());
        let chart = |name: &str| charts.iter().find(|c| c.name == name).unwrap();
        let attr = |tag: &str, name: &str| -> f64 {
            let needle = format!("{name}=\"");
            tag.split(&needle).nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
        };

        // 1. Funnel omits negative values (only the 3 non-negative values produce bars).
        let mut funnel_neg = chart("Funnel").clone();
        funnel_neg.plots[0].series[0].values = vec![Some(10.0), Some(-3.0), Some(4.0), Some(-2.0), Some(9.0)];
        let funnel_svg = chart_svg(&funnel_neg, 600., 350.);
        assert_eq!(funnel_svg.matches("<rect data-dnacalc=\"chart-mark\"").count(), 3, "{funnel_svg}");

        // 2. Stock HLC close tick is 3 px wide.
        let hlc_svg = chart_svg(chart("Stock HLC"), 600., 350.);
        let close_ticks: Vec<_> = hlc_svg.split('<').filter(|t| t.starts_with("line data-dnacalc=\"chart-mark\"")).collect();
        assert_eq!(close_ticks.len(), 5, "{hlc_svg}");
        for tick in close_ticks {
            let width = attr(tick, "x2") - attr(tick, "x1");
            assert!((width - 3.0).abs() < 0.05, "expected 3 px stock close tick, got {width}: {tick}");
        }

        // 3. Stock OHLC down bars use #595959 fill (close < open on Mon: 8 < 10).
        let mut ohlc_down = chart("Stock OHLC").clone();
        ohlc_down.plots[0].series[3].values[0] = Some(8.0);
        let ohlc_svg = chart_svg(&ohlc_down, 600., 350.);
        assert!(ohlc_svg.contains("fill=\"#595959\""), "{ohlc_svg}");
        assert!(ohlc_svg.contains("fill=\"#FFFFFF\""), "{ohlc_svg}");

        // 4. Bubble largest diameter is 29.5% of the plot's smaller side (height at 600x350).
        let bubble_svg = chart_svg(chart("Bubble"), 600., 350.);
        let plot_tag = bubble_svg.split('<').find(|t| t.starts_with("svg data-dnacalc=\"chart-plot\"")).unwrap();
        let plot_height = attr(plot_tag, "height");
        let big_tag = bubble_svg.split('<').find(|t| t.starts_with("circle data-dnacalc=\"chart-mark\"") && t.contains("data-size=\"21\"")).unwrap();
        let diameter = 2.0 * attr(big_tag, "r");
        assert!((diameter / plot_height - 0.295).abs() < 0.005, "diameter={diameter} plot_height={plot_height}");

        // 5. sysDot trendline dash is `0 4` with round caps.
        let scatter_svg = chart_svg(chart("Scatter exp"), 600., 350.);
        assert!(scatter_svg.contains("stroke-dasharray=\"0 4\" stroke-linecap=\"round\""), "{scatter_svg}");

        // 6. Column data labels default to outEnd (sits 4 px above the positive column top).
        let col_svg = chart_svg(chart("Column labels"), 600., 350.);
        let bar0 = col_svg.split('<').find(|t| t.starts_with("rect data-dnacalc=\"chart-mark\"") && t.contains("data-point=\"0\"")).unwrap();
        let lbl0 = col_svg.split('<').find(|t| t.starts_with("text data-dnacalc=\"chart-value-label\"") && t.contains("data-point=\"0\"")).unwrap();
        let (bar_y, lbl_y) = (attr(bar0, "y"), attr(lbl0, "y"));
        assert!(lbl_y < bar_y && (bar_y - lbl_y - 4.0).abs() < 0.2, "expected outEnd above bar top: bar_y={bar_y}, lbl_y={lbl_y}");
    }

    /// dc-zjsg.6 (dw4): Excel-measured sunburst and histogram layout from dw3 Windows items 6 & 7:
    /// sunburst orders parents/children descending while keeping data-order parent colours, leaves a
    /// one-band hole (`radius / (rings + 1)`), and uses 2 px white strokes; histogram honours `gapWidth="0"`
    /// with touching bars and 1 px white borders.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dw4_dc_zjsg_6__sunburst_and_histogram_match_excel_dw3_measurements() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, SkinIntent};
        use std::sync::Arc;
        let bytes = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-kinds.xlsx");
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
        let mut book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let (charts, _) = book.host().charts(book.host().sheets()[0].id());
        let chart = |name: &str| charts.iter().find(|c| c.name == name).unwrap();

        // Sunburst: Late (56) precedes Early (38) clockwise from 12 o'clock, keeping accent2 for Late and accent1
        // for Early; inner ring has a non-zero hole radius equal to one band and 2 px white stroke.
        let sb_chart = chart("Sunburst");
        let roots = crate::hierarchy::hierarchy(&sb_chart.plots[0].series[0]);
        let arcs = crate::hierarchy::arcs(&roots);
        assert_eq!((arcs[0].tile.name.as_str(), arcs[0].root), ("Late", 1));
        assert_eq!(arcs[1].tile.name.as_str(), "Thu"); // largest leaf in Late (22 > 19 > 15)
        let sb_svg = chart_svg(sb_chart, 600., 350.);
        assert!(sb_svg.contains("stroke=\"#FFFFFF\" stroke-width=\"2\""), "{sb_svg}");
        assert!(!sb_svg.contains("A0.0 0.0 "), "sunburst inner ring must leave a centre hole: {sb_svg}");

        // Histogram with gapWidth="0": adjacent bars touch (next x == prev x + width) with 1 px white stroke.
        let hist_svg = chart_svg(chart("Histogram"), 600., 350.);
        let attr = |tag: &str, name: &str| -> f64 {
            let needle = format!("{name}=\"");
            tag.split(&needle).nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
        };
        let bars: Vec<_> = hist_svg.split('<').filter(|t| t.starts_with("rect data-dnacalc=\"chart-mark\"")).collect();
        assert_eq!(bars.len(), 3, "{hist_svg}");
        let (x0, w0, x1) = (attr(bars[0], "x"), attr(bars[0], "width"), attr(bars[1], "x"));
        assert!((x0 + w0 - x1).abs() < 0.2, "expected touching bars with gapWidth=0: x0={x0}, w0={w0}, x1={x1}");
        assert!(bars[0].contains("stroke=\"#FFFFFF\" stroke-width=\"1\""), "{}", bars[0]);
    }

    /// dc-zjsg.15 (dw3-page2-Kinds-excel-100.png & dw2 `chartex-excel.xlsx` / `Funnel.png`): an unstyled
    /// funnel draws no data labels; one with `<cx:dataLabels><cx:visibility value="1"/></cx:dataLabels>`
    /// draws centred white values on non-negative bars and obeys category/series/separator/hidden overrides.
    /// dz1, dc-zjsg.6: a custom error amount (`errValType` `cust`) per point: `c:plus` a reference the host evaluates
    /// from the cells now, `c:minus` a literal; drawn about each value. A list of another length than the series
    /// (one value) is not drawn, since what Excel draws for it is not measured.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dz1_dc_zjsg_6__custom_error_amounts_follow_their_cells() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, SkinIntent};
        use std::sync::Arc;

        let base = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-kinds.xlsx");
        // "Line drops" (chart10.xml): its first series (Kinds!$B$2:$B$6, 10 12 9 11 14) has fixed error bars of 1.
        let with_custom = |amounts: &str| -> Vec<u8> {
            let archive = zip_support::parse_zip(base);
            let entries: Vec<_> = archive
                .entries
                .iter()
                .map(|entry| {
                    let payload = entry.payload(base);
                    if entry.name == "xl/charts/chart10.xml" {
                        let raw = if entry.method == 0 {
                            payload.to_vec()
                        } else {
                            miniz_oxide::inflate::decompress_to_vec(payload).unwrap()
                        };
                        let fixed = "<c:errValType val=\"fixedVal\"/><c:noEndCap val=\"0\"/><c:val val=\"1\"/>";
                        let xml = String::from_utf8(raw).unwrap();
                        assert!(xml.contains(fixed));
                        let xml = xml.replace(fixed, &format!("<c:errValType val=\"cust\"/><c:noEndCap val=\"0\"/>{amounts}"));
                        zip_support::RawEntry::stored(&entry.name, xml.as_bytes())
                    } else if entry.method == 0 {
                        zip_support::RawEntry::stored(&entry.name, payload)
                    } else {
                        zip_support::RawEntry::deflated(&entry.name, payload, entry.size, entry.crc32)
                    }
                })
                .collect();
            zip_support::build_zip(&entries)
        };
        let line_drops = |bytes: Vec<u8>| {
            let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
            let mut book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
            assert!(book.dispatch(SkinIntent::Recalculate).accepted());
            let (charts, _) = book.host().charts(book.host().sheets()[0].id());
            charts.into_iter().find(|c| c.name == "Line drops").unwrap()
        };
        let literal = |values: &[f64]| {
            let points: String = values.iter().enumerate().map(|(i, v)| format!("<c:pt idx=\"{i}\"><c:v>{v}</c:v></c:pt>")).collect();
            format!("<c:numLit><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>{points}</c:numLit>", values.len())
        };
        // Plus from Kinds!$C$2:$C$6 (18 20 15 22 19; the cache written here is stale on purpose), minus 1 to 5.
        let plus = "<c:plus><c:numRef><c:f>Kinds!$C$2:$C$6</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"5\"/><c:pt idx=\"0\"><c:v>99</c:v></c:pt></c:numCache></c:numRef></c:plus>";
        let chart = line_drops(with_custom(&format!("{plus}<c:minus>{}</c:minus>", literal(&[1.0, 2.0, 3.0, 4.0, 5.0]))));
        let series = &chart.plots[0].series[0];
        let bars = &series.error_bars[0];
        assert_eq!(bars.value_type.as_deref(), Some("cust"));
        assert_eq!(
            error_extents(bars, &series.values),
            vec![
                Some((9.0, 28.0, 10.0)),
                Some((10.0, 32.0, 12.0)),
                Some((6.0, 24.0, 9.0)),
                Some((7.0, 33.0, 11.0)),
                Some((9.0, 33.0, 14.0))
            ]
        );
        assert_eq!(chart_svg(&chart, 600., 350.).matches("data-dnacalc=\"chart-error-bar\" data-series=\"0\"").count(), 5);
        // Plus alone: the minus side reaches no further than the value.
        let chart = line_drops(with_custom(plus));
        let series = &chart.plots[0].series[0];
        assert_eq!(error_extents(&series.error_bars[0], &series.values)[0], Some((10.0, 28.0, 10.0)));
        // One value for five points: not drawn.
        let chart = line_drops(with_custom(&format!("<c:plus>{}</c:plus>", literal(&[2.0]))));
        let series = &chart.plots[0].series[0];
        assert!(error_extents(&series.error_bars[0], &series.values).iter().all(Option::is_none));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dw5_dc_zjsg_15__funnel_labels_follow_cx_data_labels() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, SkinIntent};
        use std::sync::Arc;

        let base = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-kinds.xlsx");
        let open_funnel = |bytes: Vec<u8>| {
            let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes));
            let mut book = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
            assert!(book.dispatch(SkinIntent::Recalculate).accepted());
            let (charts, _) = book.host().charts(book.host().sheets()[0].id());
            charts.into_iter().find(|c| c.name == "Funnel").unwrap()
        };
        let with_funnel_labels = |labels_xml: &str| -> Vec<u8> {
            let archive = zip_support::parse_zip(base);
            let entries: Vec<_> = archive
                .entries
                .iter()
                .map(|entry| {
                    let payload = entry.payload(base);
                    if entry.name == "xl/charts/chartEx2.xml" {
                        let raw = if entry.method == 0 {
                            payload.to_vec()
                        } else {
                            miniz_oxide::inflate::decompress_to_vec(payload).unwrap()
                        };
                        let xml = String::from_utf8(raw)
                            .unwrap()
                            .replace("<cx:dataId val=\"0\"/>", &format!("{labels_xml}<cx:dataId val=\"0\"/>"));
                        zip_support::RawEntry::stored(&entry.name, xml.as_bytes())
                    } else if entry.method == 0 {
                        zip_support::RawEntry::stored(&entry.name, payload)
                    } else {
                        zip_support::RawEntry::deflated(&entry.name, payload, entry.size, entry.crc32)
                    }
                })
                .collect();
            zip_support::build_zip(&entries)
        };

        // 1. Unstyled `chart-kinds.xlsx` Funnel (no `<cx:dataLabels>`): 5 bars, 0 data labels.
        let plain = open_funnel(base.to_vec());
        assert_eq!(plain.plots[0].series[0].labels, None);
        let plain_svg = chart_svg(&plain, 600., 350.);
        assert_eq!(plain_svg.matches("<rect data-dnacalc=\"chart-mark\"").count(), 5, "{plain_svg}");
        assert_eq!(plain_svg.matches("data-dnacalc=\"chart-data-label\"").count(), 0, "{plain_svg}");

        // 2. Explicit `<cx:dataLabels>` with all visibility flags 0: still 0 data labels.
        let off = open_funnel(with_funnel_labels(r#"<cx:dataLabels><cx:visibility seriesName="0" categoryName="0" value="0"/></cx:dataLabels>"#));
        let off_svg = chart_svg(&off, 600., 350.);
        assert_eq!(off_svg.matches("data-dnacalc=\"chart-data-label\"").count(), 0, "{off_svg}");

        // 3. Excel's `<cx:dataLabels><cx:visibility seriesName="0" categoryName="0" value="1"/></cx:dataLabels>`:
        //    5 centred white value labels (10, 12, 9, 11, 14), and negative values omit both bar and label.
        let mut valued = open_funnel(with_funnel_labels(r#"<cx:dataLabels><cx:visibility seriesName="0" categoryName="0" value="1"/></cx:dataLabels>"#));
        let valued_svg = chart_svg(&valued, 600., 350.);
        assert_eq!(valued_svg.matches("data-dnacalc=\"chart-data-label\"").count(), 5, "{valued_svg}");
        for expected in ["10", "12", "9", "11", "14"] {
            assert!(valued_svg.contains(&format!("fill=\"#FFFFFF\">{expected}</text>")), "missing {expected}: {valued_svg}");
        }
        valued.plots[0].series[0].values = vec![Some(10.0), Some(-3.0), Some(4.0), Some(-2.0), Some(9.0)];
        valued.plots[0].series[0].label_values = vec![Some("10".into()), Some("-3".into()), Some("4".into()), Some("-2".into()), Some("9".into())];
        let neg_svg = chart_svg(&valued, 600., 350.);
        assert_eq!(neg_svg.matches("<rect data-dnacalc=\"chart-mark\"").count(), 3, "{neg_svg}");
        assert_eq!(neg_svg.matches("data-dnacalc=\"chart-data-label\"").count(), 3, "{neg_svg}");
        assert!(!neg_svg.contains(">-3</text>") && !neg_svg.contains(">-2</text>"), "{neg_svg}");

        // 4. Category + value + custom separator + `<cx:dataLabelHidden idx="2"/>` + per-point override.
        let custom = open_funnel(with_funnel_labels(concat!(
            r#"<cx:dataLabels><cx:visibility seriesName="0" categoryName="1" value="1"/><cx:separator>: </cx:separator>"#,
            r#"<cx:dataLabelHidden idx="2"/>"#,
            r#"<cx:dataLabel idx="1"><cx:visibility seriesName="1" categoryName="0" value="1"/><cx:separator> - </cx:separator></cx:dataLabel>"#,
            r#"</cx:dataLabels>"#
        )));
        let custom_svg = chart_svg(&custom, 600., 350.);
        assert_eq!(custom_svg.matches("data-dnacalc=\"chart-data-label\"").count(), 4, "{custom_svg}");
        assert!(custom_svg.contains(">Mon: 10</text>"), "{custom_svg}");
        assert!(custom_svg.contains(">Low - 12</text>"), "{custom_svg}");
        assert!(!custom_svg.contains(">Wed: 9</text>"), "{custom_svg}");
        assert!(custom_svg.contains(">Thu: 11</text>"), "{custom_svg}");
        assert!(custom_svg.contains(">Fri: 14</text>"), "{custom_svg}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn imported_plot_marks_and_saved_value_notices_use_the_host_projection() {
        use calc_host::{
            HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, SkinIntent,
        };
        use std::sync::Arc;
        let bytes = include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx");
        let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
        let mut book =
            HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let (charts, unread) = book.host().charts(book.host().sheets()[0].id());
        assert_eq!(unread, 0);
        assert_eq!(charts.len(), 6);
        for chart in &charts {
            let svg = chart_svg(chart, 600., 350.);
            assert!(svg.contains("data-point=\"0\""), "{}: {svg}", chart.name);
            assert!(!svg.contains("chart-cache"));
        }
        for index in [0, 5] {
            let mut hidden = charts[index].clone();
            hidden.axes[0].tick_labels_hidden = true;
            let target = format!("data-chart-text=\"axis:{}\"", hidden.axes[0].id);
            let svg = chart_svg(&hidden, 600., 350.);
            let tags: Vec<_> = svg.split('<').filter(|tag| tag.starts_with("text ") && tag.contains(&target)).collect();
            assert!(!tags.is_empty(), "{svg}");
            assert!(tags.iter().all(|tag| tag.contains("visibility=\"hidden\"")), "{svg}");
            assert!(svg.contains("<line "), "gridlines remain visible: {svg}");
        }
        let mut formatted = charts[0].clone();
        let value_axis = formatted.axes.iter_mut().find(|axis| axis.kind == "valAx").unwrap();
        let value_axis_id = value_axis.id;
        value_axis.number_format = Some("0.00%".into());
        assert_eq!(axis_label(&formatted, value_axis_id, 0.125, 0.1), "12.50%");
        let svg = chart_svg(&formatted, 600., 350.);
        assert!(svg.split('<').any(|tag| tag.starts_with("text ") && tag.contains("data-dnacalc=\"chart-axis-tick\"") && tag.contains('%')), "{svg}");
        let mut grid_chart = charts[0].clone();
        grid_chart.axes.iter_mut().find(|axis| axis.kind == "valAx").unwrap().major_gridline_color = Some("FF0000".into());
        let grid_svg = chart_svg(&grid_chart, 600., 350.);
        assert!(grid_svg.split('<').any(|tag| tag.starts_with("line ") && tag.contains("stroke=\"#FF0000\"")), "{grid_svg}");
        let mut colored_axis = charts[0].clone();
        colored_axis.axes.iter_mut().find(|axis| axis.kind == "catAx").unwrap().line_color = Some("FF0000".into());
        let colored_svg = chart_svg(&colored_axis, 600., 350.);
        assert!(colored_svg.split('<').any(|tag| tag.starts_with("line ") && tag.contains("stroke=\"#FF0000\"")), "{colored_svg}");
        let mut no_axis_line = charts[0].clone();
        let category = no_axis_line.axes.iter_mut().find(|axis| axis.kind == "catAx").unwrap();
        category.line_hidden = true;
        let category_line = format!("data-dnacalc=\"chart-axis-line\" data-axis=\"{}\"", category.id);
        let axis_lines = |svg: &str| svg.matches(&category_line).count();
        assert_eq!(axis_lines(&chart_svg(&charts[0], 600., 350.)), 1);
        let svg = chart_svg(&no_axis_line, 600., 350.);
        assert_eq!(axis_lines(&svg), 0);
        assert!(svg.contains("data-dnacalc=\"chart-gridline\""));
        let mut labelled = charts[0].clone();
        labelled.plots[0].series[0].value_labels = vec![Some("12 & units".into())];
        let svg = chart_svg(&labelled, 600., 350.);
        assert!(svg.contains("data-dnacalc=\"chart-value-label\""));
        assert!(svg.contains("12 &amp; units"));
        let mut line = charts[2].clone();
        line.plots[0].series[0].value_labels = vec![Some("20.00".into())];
        let svg = chart_svg(&line, 600., 350.);
        assert!(svg.contains("data-dnacalc=\"chart-value-label\""));
        assert!(svg.contains("20.00"));
        let mut cached = charts[0].clone();
        cached.plots[0].series[0].cached = true;
        // Said to who asks, not written over the chart.
        assert!(chart_svg(&cached, 600., 350.).contains("<desc data-dnacalc=\"chart-cache\">"));
        cached.plots.push(cached.plots[0].clone());
        // Two column plots are drawn over each other; columns with a radar are not.
        assert!(chart_svg(&cached, 600., 350.).contains("data-plot=\"1\""));
        cached.plots[1].kind = ChartKind::Radar;
        let svg = chart_svg(&cached, 600., 350.);
        assert!(svg.contains("Combination chart preserved"));
        assert!(!svg.contains("data-point="));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn logarithmic_live_line_has_equal_decade_spacing_and_real_gaps() {
        use calc_host::{
            HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent, WorkbookCommand,
        };
        use std::sync::Arc;
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        for (row, value) in [
            (1, "1"),
            (2, "10"),
            (3, "100"),
            (4, "0"),
            (5, "-2"),
            (6, "10"),
        ] {
            assert!(
                book.dispatch(SkinIntent::EnterCell {
                    at: calc_host::value::CellKey::new(sheet, row, 1).unwrap(),
                    text: value.into()
                })
                .accepted()
            );
        }
        let area = calc_host::value::GridArea::new(
            calc_host::value::CellKey::new(sheet, 1, 1).unwrap(),
            calc_host::value::CellKey::new(sheet, 6, 1).unwrap(),
        )
        .unwrap();
        let command = WorkbookCommand::ChartCreate {
            revision: book.host().revision().get(),
            area,
            kind: "line".into(),
            rows: false,
            headers: false,
            categories: false,
        };
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
        let command = WorkbookCommand::ChartLogAxis {
            sheet,
            revision: book.host().revision().get(),
            part: book.host().charts(sheet).0[0].part.clone(),
            axis: 2,
            base: Some("10".into()),
        };
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
        let svg = chart_svg(&book.host().charts(sheet).0[0], 600., 350.);
        assert!(!svg.contains("chart-notice"), "{svg}");
        assert!(!svg.contains("NaN"));
        assert!(!svg.contains("inf"));
        assert_eq!(svg.matches("data-dnacalc=\"chart-mark\"").count(), 4);
        assert!(!svg.contains("data-point=\"3\""));
        assert!(!svg.contains("data-point=\"4\""));
        let ys = svg
            .split("data-dnacalc=\"chart-mark\"")
            .skip(1)
            .map(|s| {
                s.split("cy=\"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert!(
            (ys[0] + ys[2] - 2. * ys[1]).abs() < 0.2,
            "Equal ratios must occupy equal distances: {ys:?}"
        );
        assert!((ys[1] - ys[3]).abs() < 0.2);
        let line = svg
            .split("<path d=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        assert_eq!(
            line.matches('M').count(),
            2,
            "Zero and negative points break the path: {line}"
        );
        let chart = &book.host().charts(sheet).0[0];
        let overlay = chart_comparison_svg(chart, chart, 600., 350.).unwrap();
        assert!(overlay.contains("data-dnacalc=\"chart-baseline\" stroke-dasharray=\"1 5\""));
        assert_eq!(overlay.matches("data-dnacalc=\"chart-mark\"").count(), 4);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn column_line_combination_aligns_categories_and_keeps_independent_value_axes() {
        use calc_host::{
            HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent, WorkbookCommand,
        };
        use std::sync::Arc;
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        for row in 1..=3 {
            for (column, value) in [
                (1, format!("Month {row}")),
                (2, row.to_string()),
                (3, (row * 1000).to_string()),
            ] {
                assert!(
                    book.dispatch(SkinIntent::EnterCell {
                        at: calc_host::value::CellKey::new(sheet, row, column).unwrap(),
                        text: value
                    })
                    .accepted()
                );
            }
        }
        let area = calc_host::value::GridArea::new(
            calc_host::value::CellKey::new(sheet, 1, 1).unwrap(),
            calc_host::value::CellKey::new(sheet, 3, 3).unwrap(),
        )
        .unwrap();
        let command = WorkbookCommand::ChartCreate {
            revision: book.host().revision().get(),
            area,
            kind: "combo".into(),
            rows: false,
            headers: false,
            categories: true,
        };
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
        let before = book.host().charts(sheet).0[0].clone();
        let svg = chart_svg(&before, 640., 360.);
        assert!(!svg.contains("chart-notice"), "{svg}");
        assert_eq!(svg.matches("data-dnacalc=\"chart-mark\"").count(), 6);
        assert_eq!(svg.matches("data-dnacalc=\"chart-legend\"").count(), 2);
        let attribute = |tag: &str, name: &str| {
            tag.split(&format!(" {name}=\""))
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .parse::<f64>()
                .unwrap()
        };
        let mark = |series: usize, point: usize| {
            svg.split('<')
                .find(|t| {
                    t.contains("data-dnacalc=\"chart-mark\"")
                        && t.contains(&format!("data-series=\"{series}\""))
                        && t.contains(&format!("data-point=\"{point}\""))
                })
                .unwrap()
        };
        for point in 0..3 {
            let bar = mark(0, point);
            let line = mark(1, point);
            assert!(
                (attribute(bar, "x") + attribute(bar, "width") / 2. - attribute(line, "cx")).abs()
                    < 0.2,
                "Shared category centre: {bar}; {line}"
            );
            assert!(
                (attribute(bar, "y") - attribute(line, "cy")).abs() < 0.2,
                "Proportional data on independent scales: {bar}; {line}"
            );
        }
        let command = WorkbookCommand::ChartAxis {
            sheet,
            revision: book.host().revision().get(),
            part: before.part.clone(),
            axis: 4,
            minimum: None,
            maximum: Some("10000".into()),
            major_unit: Some("2000".into()),
            reversed: false,
        };
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
        let after = book.host().charts(sheet).0[0].clone();
        let after_svg = chart_svg(&after, 640., 360.);
        let next_bar = after_svg
            .split('<')
            .find(|t| {
                t.contains("data-dnacalc=\"chart-mark\"")
                    && t.contains("data-series=\"0\"")
                    && t.contains("data-point=\"0\"")
            })
            .unwrap();
        assert_eq!(
            attribute(mark(0, 0), "y"),
            attribute(next_bar, "y"),
            "Secondary bounds keep the primary value position"
        );
        assert_eq!(
            attribute(mark(0, 0), "height"),
            attribute(next_bar, "height")
        );
        let mut orphan = before.clone();
        orphan.plots.truncate(1);
        assert!(!calc_host::chart::axes_associated(&orphan));
        assert!(calc_host::chart::category_scale(&orphan, &orphan.plots[0]).is_err());
        let notice = chart_svg(&orphan, 640., 360.);
        assert!(notice.contains("chart-notice"));
        assert!(!notice.contains("data-point="));
        let mut shared = before.clone();
        shared.axes.truncate(2);
        shared.plots[1].axis_ids = shared.plots[0].axis_ids.clone();
        assert!(calc_host::chart::combination_supported(&shared));
        let a = calc_host::chart::category_scale(&shared, &shared.plots[0]).unwrap();
        let b = calc_host::chart::category_scale(&shared, &shared.plots[1]).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.maximum, 3500.);
        assert!(!chart_svg(&shared, 640., 360.).contains("chart-notice"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn authored_legend_positions_move_the_plot_and_keep_all_marks() {
        use calc_host::{
            HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent, WorkbookCommand,
        };
        use std::sync::Arc;
        let bytes = include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx");
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(bytes.to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let sheet = book.host().sheets()[0].id();
        let chart = book.host().charts(sheet).0[0].clone();
        let attribute = |tag: &str, name: &str| {
            tag.split(&format!(" {name}=\""))
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .parse::<f64>()
                .unwrap()
        };
        let mut plots = std::collections::BTreeMap::new();
        for position in ["r", "l", "t", "b", "tr"] {
            assert!(
                book.dispatch(SkinIntent::Command(WorkbookCommand::ChartLegend {
                    sheet,
                    revision: book.host().revision().get(),
                    part: chart.part.clone(),
                    position: position.into()
                }))
                .accepted()
            );
            let svg = chart_svg(&book.host().charts(sheet).0[0], 640., 360.);
            assert_eq!(svg.matches("data-dnacalc=\"chart-mark\"").count(), 12);
            assert_eq!(
                svg.matches(&format!("data-position=\"{position}\""))
                    .count(),
                2
            );
            let tag = svg
                .split('<')
                .find(|t| t.contains("data-dnacalc=\"chart-plot\""))
                .unwrap();
            plots.insert(
                position,
                (
                    attribute(tag, "x"),
                    attribute(tag, "y"),
                    attribute(tag, "width"),
                    attribute(tag, "height"),
                ),
            );
        }
        assert!(plots["l"].0 > plots["r"].0);
        assert!(plots["t"].1 > plots["b"].1);
        assert!(plots["t"].2 > plots["r"].2);
        assert!(plots["b"].3 < plots["r"].3);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn crowded_legends_keep_labels_and_clip_every_visual_entry_to_the_frame() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
        use std::sync::Arc;
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(
                include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx")
                    .to_vec(),
            )),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let mut chart = book.host().charts(book.host().sheets()[0].id()).0[0].clone();
        let base = chart.plots[0].series[0].clone();
        for (w, h, n) in [
            (640., 360., 25),
            (300., 180., 25),
            (200., 50., 25),
            (100., 60., 255),
        ] {
            chart.plots[0].series = (0..n)
                .map(|i| {
                    let mut s = base.clone();
                    s.name = format!("Region {i}: a very long & unabridged series label");
                    s
                })
                .collect();
            for position in ["r", "l", "t", "b", "tr"] {
                chart.legend = Some(position.into());
                let svg = chart_svg(&chart, w, h);
                assert!(svg.contains(&escape(&format!(
                    "Region {}: a very long & unabridged series label",
                    n - 1
                ))));
                for tag in svg.split('<').filter(|t| t.starts_with("svg x=")) {
                    let a = |name: &str| {
                        tag.split(&format!("{name}=\""))
                            .nth(1)
                            .unwrap()
                            .split('"')
                            .next()
                            .unwrap()
                            .parse::<f64>()
                            .unwrap()
                    };
                    let (x, y, width, height) = (a("x"), a("y"), a("width"), a("height"));
                    assert!(
                        x >= 0. && y >= 0. && x + width <= w + 0.11 && y + height <= h + 0.11,
                        "{w}x{h} {position}: {tag}"
                    );
                }
                if w == 640. {
                    assert_eq!(svg.matches("data-dnacalc=\"chart-legend\"").count(), 25);
                }
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chart_text_colour_does_not_recolour_marks_and_legend_rows_grow_with_font() {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
        use std::sync::Arc;
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(
                include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx")
                    .to_vec(),
            )),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let mut chart = book.host().charts(book.host().sheets()[0].id()).0[0].clone();
        for series in &mut chart.plots[0].series {
            series.color = "595959".into();
            series.explicit_color = true;
        }
        chart.text_style = calc_host::chart::ChartTextStyle {
            family: Some("A & <Family>".into()),
            size: Some(1800),
            bold: Some(true),
            italic: Some(true),
            color: Some("FF0000".into()),
        };
        for position in ["r", "l", "t", "b", "tr"] {
            chart.legend = Some(position.into());
            let svg = chart_svg(&chart, 640., 360.);
            assert!(
                svg.contains("font-size=\"24.00\"")
                    && svg.contains("font-weight=\"700\"")
                    && svg.contains("font-style=\"italic\"")
            );
            assert!(svg.contains("A &amp; &lt;Family&gt;"));
            for tag in svg
                .split('<')
                .filter(|t| t.contains("data-dnacalc=\"chart-mark\""))
            {
                assert!(tag.contains("fill=\"#595959\""), "{tag}");
            }
            assert!(
                svg.split('<')
                    .filter(|t| t.starts_with("text "))
                    .all(|t| !t.contains("fill=\"#595959\""))
            );
            for tag in svg.split('<').filter(|t| t.starts_with("svg x=")) {
                let height = tag
                    .split("height=\"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap();
                assert!(height >= 36., "{tag}");
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reversed_category_combinations_align_each_series_at_the_same_category() {
        use calc_host::{
            HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent, WorkbookCommand,
        };
        use std::sync::Arc;
        for kind in [
            "combo",
            "combo-column-area",
            "combo-line-column",
            "combo-line-area",
            "combo-area-column",
            "combo-area-line",
        ] {
            let mut book = HostSession::open(
                Arc::new(MemorySource::new(
                    include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx")
                        .to_vec(),
                )),
                &OpenPolicy::default(),
                HostOptions::default(),
            )
            .unwrap();
            assert!(book.dispatch(SkinIntent::Recalculate).accepted());
            let sheet = book.host().sheets()[0].id();
            let area = calc_host::value::GridArea::new(
                calc_host::value::CellKey::new(sheet, 1, 1).unwrap(),
                calc_host::value::CellKey::new(sheet, 7, 3).unwrap(),
            )
            .unwrap();
            let command = WorkbookCommand::ChartCreate {
                revision: book.host().revision().get(),
                area,
                kind: kind.into(),
                rows: false,
                headers: true,
                categories: true,
            };
            assert!(book.dispatch(SkinIntent::Command(command)).accepted());
            let chart = book.host().charts(sheet).0.pop().unwrap();
            let svg = chart_svg(&chart, 640., 360.);
            if kind == "combo-area-line" {
                let mut shared = chart.clone();
                shared.axes.truncate(2);
                shared.plots[1].axis_ids = shared.plots[0].axis_ids.clone();
                for axis in &mut shared.axes {
                    if axis.kind == "valAx" {
                        axis.cross_between = None;
                    }
                }
                let svg = chart_svg(&shared, 640., 360.);
                assert!(!svg.contains("chart-notice"));
                for point in 0..6 {
                    let xs = svg
                        .split('<')
                        .filter(|tag| {
                            tag.contains("data-dnacalc=\"chart-mark\"")
                                && tag.contains(&format!("data-point=\"{point}\""))
                        })
                        .map(|tag| {
                            let attr = |key: &str| {
                                tag.split(&format!(" {key}=\""))
                                    .nth(1)
                                    .unwrap()
                                    .split('"')
                                    .next()
                                    .unwrap()
                                    .parse::<f64>()
                                    .unwrap()
                            };
                            if tag.starts_with("rect ") {
                                attr("x") + attr("width") / 2.
                            } else {
                                attr("cx")
                            }
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(xs.len(), 2);
                    assert!(
                        (xs[0] - xs[1]).abs() < 0.11,
                        "absent crossBetween with an area and a line crosses between categories: {xs:?}"
                    );
                }
            }
            if chart.plots.len() > 1 {
                let rank = |k: &ChartKind| match k {
                    ChartKind::Area => 0,
                    ChartKind::Column | ChartKind::Bar => 1,
                    _ => 2,
                };
                let mut seen: Vec<(usize, usize)> = (0..chart.plots.len())
                    .filter_map(|i| {
                        svg.find(&format!("<g data-plot=\"{i}\">"))
                            .map(|at| (at, i))
                    })
                    .collect();
                seen.sort();
                let ranks = seen
                    .iter()
                    .map(|&(_, i)| rank(&chart.plots[i].kind))
                    .collect::<Vec<_>>();
                assert!(
                    ranks.windows(2).all(|w| w[0] <= w[1]),
                    "{kind}: area under column under line, got {ranks:?}"
                );
            }

            for point in 0..6 {
                let positions = svg
                    .split('<')
                    .filter(|tag| {
                        tag.contains("data-dnacalc=\"chart-mark\"")
                            && tag.contains(&format!("data-point=\"{point}\""))
                    })
                    .map(|tag| {
                        let attr = |key: &str| {
                            tag.split(&format!(" {key}=\""))
                                .nth(1)
                                .unwrap()
                                .split('"')
                                .next()
                                .unwrap()
                                .parse::<f64>()
                                .unwrap()
                        };
                        if tag.starts_with("rect ") {
                            attr("x") + attr("width") / 2.
                        } else {
                            attr("cx")
                        }
                    })
                    .collect::<Vec<_>>();
                assert_eq!(positions.len(), 2, "{kind}: {svg}");
                assert!(
                    (positions[0] - positions[1]).abs() < 0.11,
                    "{kind}, point {point}: {positions:?}"
                );
            }
        }
        let book = HostSession::open(
            Arc::new(MemorySource::new(
                include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx")
                    .to_vec(),
            )),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        for index in [0, 1] {
            let mut chart = book.host().charts(sheet).0[index].clone();
            for axis in &mut chart.axes {
                if axis.kind == "valAx" {
                    axis.cross_between = Some("midCat".into());
                }
            }
            let svg = chart_svg(&chart, 640., 360.);
            assert!(svg.contains("Midpoint category crossing"));
            assert!(!svg.contains("data-dnacalc=\"chart-mark\""));
        }
    }

    /// Native-only: the axis arithmetic and escaping, without a page.
    #[test]
    fn a_label_with_two_lines_has_a_line_for_each() {
        let drawn = lines_of_labels("<g><text data-dnacalc=\"chart-value-label\" x=\"5.0\" y=\"9.0\">Best\n4</text><text data-dnacalc=\"chart-title\" x=\"1\">T</text></g>".into());
        assert_eq!(drawn, "<g><text data-dnacalc=\"chart-value-label\" x=\"5.0\" y=\"9.0\"><tspan x=\"5.0\" dy=\"-0.61em\">Best</tspan><tspan x=\"5.0\" dy=\"1.22em\">4</tspan></text><text data-dnacalc=\"chart-title\" x=\"1\">T</text></g>");
    }

    #[test]
    fn axes_round_out_and_text_is_escaped() {
        assert_eq!(axis(0.0, 27.0), (0.0, 30.0, 5.0));
        assert_eq!(axis(0.0, 40.0), (0.0, 45.0, 5.0));
        assert_eq!(axis(-3.0, 7.0), (-4.0, 8.0, 2.0));
        assert_eq!(label(0.5, 0.1), "0.5");
        assert_eq!(escape("a<b & \"c\""), "a&lt;b &amp; &quot;c&quot;");
    }
}

fn axis_notice(svg: &mut String, area: &Area, message: &str) {
    let _ = write!(
        svg,
        "<text data-dnacalc=\"chart-notice\" x=\"{}\" y=\"{}\" text-anchor=\"middle\" fill=\"{AXIS}\">{}</text>",
        (area.left + area.right) / 2.,
        (area.top + area.bottom) / 2.,
        escape(message)
    );
}

#[cfg(test)]
mod ui29_chart_tests {
    use super::*;
    use calc_host::{
        HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent, WorkbookCommand,
    };
    use std::sync::Arc;
    /// A column chart of East 3 and West 4.
    fn small_chart() -> ChartView {
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        let at = |row, col| calc_host::value::CellKey::new(sheet, row, col).unwrap();
        for (row, col, text) in [(1, 2, "Sales"), (2, 1, "East"), (2, 2, "3"), (3, 1, "West"), (3, 2, "4")] {
            assert!(book.dispatch(SkinIntent::EnterCell { at: at(row, col), text: text.into() }).accepted());
        }
        let result = book.dispatch(SkinIntent::Command(WorkbookCommand::ChartCreate {
            revision: book.host().revision().get(),
            area: calc_host::value::GridArea::new(at(1, 1), at(3, 2)).unwrap(),
            kind: "column".into(),
            rows: false,
            headers: true,
            categories: true,
        }));
        assert!(result.accepted(), "{result:?}");
        book.host().charts(sheet).0.remove(0)
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chart_three_plot_stacks_share_primary_extents_and_draw_each_axis_once() {
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        for (row, values) in [
            ["Region", "First", "Second", "Line", "Area"],
            ["East", "-2", "-5", "100", "8"],
            ["West", "3", "6", "200", "9"],
            ["North", "4", "7", "300", "10"],
        ]
        .into_iter()
        .enumerate()
        {
            for (col, text) in values.into_iter().enumerate() {
                assert!(
                    book.dispatch(SkinIntent::EnterCell {
                        at: calc_host::value::CellKey::new(sheet, row as u32 + 1, col as u32 + 1)
                            .unwrap(),
                        text: text.into()
                    })
                    .accepted()
                );
            }
        }
        let area = calc_host::value::GridArea::new(
            calc_host::value::CellKey::new(sheet, 1, 1).unwrap(),
            calc_host::value::CellKey::new(sheet, 4, 5).unwrap(),
        )
        .unwrap();
        let result = book.dispatch(SkinIntent::Command(WorkbookCommand::ChartCreate {
            revision: book.host().revision().get(),
            area,
            kind: "combo-three".into(),
            rows: false,
            headers: true,
            categories: true,
        }));
        assert!(result.accepted(), "{result:?}");
        let part = book.host().charts(sheet).0[0].part.clone();
        let result = book.dispatch(SkinIntent::Command(WorkbookCommand::ChartType {
            sheet,
            revision: book.host().revision().get(),
            part,
            plot: 0,
            kind: "column".into(),
            stacked: true,
        }));
        assert!(result.accepted(), "{result:?}");
        let chart = book.host().charts(sheet).0[0].clone();
        let mut titled = chart.clone();
        titled.title = Some("Chart title".into());
        titled.text_style.bold = Some(false);
        let axis = titled.axes.iter_mut().find(|axis| axis.position.as_deref() == Some("l")).unwrap();
        axis.title = Some("Revenue & costs".into());
        let key = format!("axis-title:{}", axis.id);
        titled.element_text.entry(key).or_default().family = Some("Arial".into());
        let titled_svg = chart_svg(&titled, 640., 360.);
        assert!(titled_svg.contains("data-dnacalc=\"chart-axis-title\""));
        assert!(titled_svg.contains("Revenue &amp; costs"));
        assert!(titled_svg.contains("&quot;Arial&quot;"));
        let title_tag = titled_svg.split("data-dnacalc=\"chart-title\"").nth(1).unwrap().split('>').next().unwrap();
        assert!(title_tag.contains("font-weight=\"400\""));
        let svg = chart_svg(&chart, 640., 360.);
        assert!(!svg.contains("chart-notice"), "{svg}");
        assert_eq!(svg.matches("data-dnacalc=\"chart-mark\"").count(), 12);
        for series in 0..4 {
            assert_eq!(
                svg.split('<')
                    .filter(|tag| tag.contains("data-dnacalc=\"chart-mark\"")
                        && tag.contains(&format!("data-series=\"{series}\"")))
                    .count(),
                3
            );
        }
        let ticks = calc_host::chart::category_scale(&chart, &chart.plots[0])
            .unwrap()
            .ticks()
            .into_iter()
            .count()
            + calc_host::chart::category_scale(&chart, &chart.plots[1])
                .unwrap()
                .ticks()
                .into_iter()
                .count();
        assert_eq!(
            svg.matches("data-dnacalc=\"chart-axis-tick\"").count(),
            ticks
        );
        let third = svg
            .split("<g data-plot=\"2\">")
            .nth(1)
            .unwrap()
            .split("</g>")
            .next()
            .unwrap();
        assert!(!third.contains("chart-axis-tick"));
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chart_element_fonts_render_on_only_their_selected_text_and_preserve_marks() {
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(
                include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx")
                    .to_vec(),
            )),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        let sheet = book.host().sheets()[0].id();
        let chart = book.host().charts(sheet).0[0].clone();
        let original = chart_svg(&chart, 640., 360.);
        for (target, size, color) in [
            ("title", 1800, "D02030"),
            ("legend", 1300, "209040"),
            ("axis:1264926064", 900, "2030C0"),
            ("axis:1264925584", 1100, "C06010"),
        ] {
            let result = book.dispatch(SkinIntent::Command(
                WorkbookCommand::ChartElementTextStyle {
                    sheet,
                    revision: book.host().revision().get(),
                    part: chart.part.clone(),
                    target: target.into(),
                    style: calc_host::chart::ChartTextStyle {
                        family: Some("Arial".into()),
                        size: Some(size),
                        color: Some(color.into()),
                        ..Default::default()
                    },
                },
            ));
            assert!(result.accepted(), "{result:?}");
        }
        let svg = chart_svg(&book.host().charts(sheet).0[0], 640., 360.);
        for (target, size, color) in [
            ("title", "24.00", "D02030"),
            ("legend", "17.33", "209040"),
            ("axis:1264926064", "12.00", "2030C0"),
            ("axis:1264925584", "14.67", "C06010"),
        ] {
            let tags = svg
                .split('<')
                .filter(|t| {
                    t.starts_with("text ") && t.contains(&format!("data-chart-text=\"{target}\""))
                })
                .collect::<Vec<_>>();
            assert!(!tags.is_empty(), "{target}: {svg}");
            for tag in tags {
                assert!(
                    tag.contains(&format!("font-size=\"{size}\""))
                        && tag.contains(&format!("fill=\"#{color}\""))
                        && tag.contains("Arial"),
                    "{tag}"
                );
            }
        }
        let attributes = |drawing: &str| {
            drawing
                .split('<')
                .filter(|t| t.contains("data-dnacalc=\"chart-mark\""))
                .map(|tag| {
                    ["data-series", "data-point", "data-value", "fill"].map(|key| {
                        tag.split(&format!(" {key}=\""))
                            .nth(1)
                            .unwrap()
                            .split('"')
                            .next()
                            .unwrap()
                            .to_owned()
                    })
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(attributes(&original), attributes(&svg));
        let result = book.dispatch(SkinIntent::Command(
            WorkbookCommand::ChartElementTextStyle {
                sheet,
                revision: book.host().revision().get(),
                part: chart.part,
                target: "title".into(),
                style: Default::default(),
            },
        ));
        assert!(result.accepted());
        let svg = chart_svg(&book.host().charts(sheet).0[0], 640., 360.);
        let title = svg
            .split('<')
            .find(|t| t.contains("data-dnacalc=\"chart-title\""))
            .unwrap();
        assert!(title.contains("font-size=\"24.00\"") && title.contains("fill=\"#000000\""));
        assert!(svg.contains("fill=\"#209040\"") && svg.contains("fill=\"#2030C0\""));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn shares_reach_one_hundred_percent_and_bars_follow_gap_and_overlap() {
        let mut chart = small_chart();
        let mut second = chart.plots[0].series[0].clone();
        chart.plots[0].series[0].values = vec![Some(3.), Some(4.)];
        second.values = vec![Some(1.), Some(-4.)];
        chart.plots[0].series.push(second);
        let rects = |chart: &ChartView| -> Vec<(f64, f64)> {
            let svg = chart_svg(chart, 640., 360.);
            let read = |tag: &str, name: &str| tag.split(&format!(" {name}=\"")).nth(1).unwrap().split('"').next().unwrap().parse::<f64>().unwrap();
            svg.split('<').filter(|t| t.starts_with("rect data-dnacalc=\"chart-mark\"")).map(|t| (read(t, "x"), read(t, "width"))).collect()
        };
        // Two bars side by side and a gap of one and a half: a band is three and a half bars.
        let bars = rects(&chart);
        let band = bars[1].0 - bars[0].0;
        assert!((band / bars[0].1 - 3.5).abs() < 0.02 && (bars[2].0 - bars[0].0 - bars[0].1).abs() < 0.2, "{bars:?}");
        chart.plots[0].bar_gap = 2.19;
        chart.plots[0].bar_overlap = -0.27;
        let bars = rects(&chart);
        assert!((band / bars[0].1 - 4.46).abs() < 0.03 && ((bars[2].0 - bars[0].0) / bars[0].1 - 1.27).abs() < 0.01, "{bars:?}");
        chart.plots[0].bar_overlap = 1.;
        chart.plots[0].stacked = true;
        chart.plots[0].percent = true;
        assert_eq!(calc_host::chart::stack_totals(&chart.plots[0]), [4., 8.]);
        assert_eq!(calc_host::chart::plot_value_range(&chart.plots[0]), (-0.5, 1.));
        chart.plots[0].series[1].values[1] = Some(4.);
        let scale = calc_host::chart::category_scale(&chart, &chart.plots[0]).unwrap();
        assert_eq!((scale.minimum, scale.maximum), (0., 1.));
        let svg = chart_svg(&chart, 640., 360.);
        assert!(svg.contains(">100%</text>") && !svg.contains(">120%</text>") && !svg.contains("chart-notice"), "{svg}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn names_that_do_not_fit_turn_and_then_thin_out() {
        let chart = small_chart();
        let axis = chart.axes.iter().find(|a| a.kind == "catAx").unwrap().id;
        let area = Area { left: 0., top: 0., right: 400., bottom: 200., names: 0. };
        let labels = |count, width: f64| category_labels(&chart, axis, &Categories::of(&chart, &chart.plots[0], axis, count), &area, (0., width));
        let wide = labels(3, 4000.);
        assert!(wide.turned.is_none() && wide.every == 1);
        let narrow = labels(3, 60.);
        assert!(narrow.turned.is_some() && narrow.height > wide.height && narrow.height <= 80.);
        assert!(labels(300, 400.).every > 1);
        assert_eq!(shortened("North region".into(), 6), "North\u{2026}");
        assert_eq!(shortened("North".into(), 5), "North");
    }

    /// What a macro gives titles, axes and legends is drawn (dc-3zb90).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn looks_of_titles_axes_and_legends_are_drawn() {
        let mut chart = small_chart();
        (chart.title, chart.legend) = (Some("Turnover".into()), Some("r".into()));
        let value = chart.axes.iter().position(|axis| axis.kind == "valAx").unwrap();
        let plain = chart_svg(&chart, 640., 360.);
        assert!(!plain.contains("Thousands") && !plain.contains("#ABCDEF"), "{plain}");
        let name = chart.plots[0].series[0].name.clone();
        assert!(!name.is_empty() && plain.matches(&format!(">{name}</text>")).count() == 1, "{plain}");

        (chart.axes[value].display_unit, chart.axes[value].display_unit_label) = (Some("thousands".into()), true);
        let units = chart_svg(&chart, 640., 360.);
        assert!(units.contains("Thousands"), "{units}");

        let paint = calc_host::chart::PaintView { fill: Some("ABCDEF".into()), ..Default::default() };
        chart.element_paint.insert("title".into(), paint);
        chart.element_turn.insert("title".into(), 30 * 60_000);
        let turned = chart_svg(&chart, 640., 360.);
        assert!(turned.contains("#ABCDEF") && turned.contains("rotate(30"), "{turned}");

        chart.legend_hidden.insert(0);
        let without = chart_svg(&chart, 640., 360.);
        assert!(!without.contains(&format!(">{name}</text>")), "{without}");
    }

    /// The shadows of marks lie beneath all marks of the plot and the legend's keys have none; a box shows its shadow around
    /// it alone (Excel 16.0.20729's pictures of 27 December).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn shadows_lie_beneath_the_marks_and_around_boxes() {
        let mut chart = small_chart();
        (chart.title, chart.legend) = (Some("Turnover".into()), Some("r".into()));
        let plain = chart_svg(&chart, 640., 360.);
        assert!(!plain.contains("shadow"), "{plain}");
        let shadow = calc_host::chart::ShadowView { offset: (3., 4.), blur: 5., color: "102030".into(), opacity: 0.4 };
        for series in &mut chart.plots[0].series {
            series.paint.shadow = Some(shadow.clone());
        }
        let svg = chart_svg(&chart, 640., 360.);
        let marks = svg.matches("data-dnacalc=\"chart-mark\"").count();
        assert_eq!(svg.matches("filter=\"url(#shadow-0)\"").count(), marks, "{svg}");
        assert_eq!(svg.matches("<filter ").count(), 1);
        assert!(svg.contains("flood-color=\"#102030\" flood-opacity=\"0.400\"") && svg.contains("dx=\"3.00\" dy=\"4.00\"") && svg.contains("stdDeviation=\"1.67\""), "{svg}");
        assert!(svg.rfind("url(#shadow-0)").unwrap() < svg.find("data-dnacalc=\"chart-mark\"").unwrap(), "{svg}");
        let marks_of = |svg: &str| svg.split('<').filter(|tag| tag.contains("chart-mark\"")).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(marks_of(&svg), marks_of(&plain), "the marks themselves stay");

        for series in &mut chart.plots[0].series {
            series.paint.shadow = None;
        }
        chart.element_paint.insert("title".into(), calc_host::chart::PaintView { shadow: Some(shadow), ..Default::default() });
        let boxed = chart_svg(&chart, 640., 360.);
        assert!(boxed.contains("data-dnacalc=\"chart-shadow\"") && boxed.contains("operator=\"out\"") && !boxed.contains("chart-element-paint"), "{boxed}");
        assert!(boxed.find("data-dnacalc=\"chart-shadow\"").unwrap() < boxed.find(">Turnover<").unwrap());
    }

    /// A label that was moved has a line to its point: out of its side where the point is beside it, else from its bottom or
    /// top, and none where it lies on its own mark (Excel 16.0.20729's pictures of 27 December).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn moved_labels_have_lines_to_their_points() {
        let mut chart = small_chart();
        let labels = |moved: (f64, f64), leaders| calc_host::ChartLabels {
            value: true, leaders, position: Some("outEnd".into()),
            points: vec![(0, calc_host::ChartLabels {
                value: true, position: Some("outEnd".into()),
                moved: Some(((moved.0 / 640.).to_string(), (moved.1 / 360.).to_string())), ..Default::default()
            })],
            ..Default::default()
        };
        chart.plots[0].series.iter_mut().for_each(|series| series.value_labels = series.values.iter().map(|value| value.map(|value| value.to_string())).collect());
        let mut lines = |moved, leaders| {
            chart.plots[0].series[0].labels = Some(labels(moved, leaders));
            let svg = chart_svg(&chart, 640., 360.);
            assert!(!svg.contains("data-leader"), "{svg}");
            svg.split("data-dnacalc=\"chart-leader-line\" d=\"").skip(1).map(|rest| rest.split('"').next().unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(lines((0., 0.), true), Vec::<String>::new());
        assert_eq!(lines((40., -30.), false), Vec::<String>::new());
        let beside = lines((40., -30.), true);
        assert_eq!(beside.len(), 1, "{beside:?}");
        assert_eq!(beside[0].matches('L').count(), 2, "{beside:?}");
        let above = lines((3., -30.), true);
        assert_eq!((above.len(), above[0].matches('L').count()), (1, 1), "{above:?}");
        assert_eq!(lines((0., 40.), true), Vec::<String>::new(), "on its own column");
    }

    /// A slice whose label only stands elsewhere shows its share in the number format of the series' labels.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_moved_label_of_a_slice_keeps_the_format_of_the_shares() {
        let mut chart = small_chart();
        chart.plots[0].kind = ChartKind::Pie;
        let series = &mut chart.plots[0].series[0];
        series.values = vec![Some(1.), Some(3.)];
        series.formatted_values.clear();
        let own = calc_host::ChartLabels { percent: true, position: Some("ctr".into()), ..Default::default() };
        let all = calc_host::ChartLabels { percent: true, number_format: Some(("0.0%".into(), false)), points: vec![(0, own)], ..Default::default() };
        series.labels = Some(all);
        let svg = chart_svg(&chart, 640., 360.);
        assert!(svg.contains(">25.0%<") && svg.contains(">75.0%<"), "{svg}");
    }

    /// Beside the pie stand the slices of its second plot, and the pie has one slice for them at its right.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_pie_has_a_second_plot() {
        let mut chart = small_chart();
        chart.plots[0].kind = ChartKind::Pie;
        chart.plots[0].vary_colors = true;
        let count = chart.plots[0].series[0].values.len();
        chart.plots[0].series[0].labels = Some(calc_host::ChartLabels { category: true, percent: true, ..Default::default() });
        let points = vec![count - 1];
        let mut second = calc_host::chart::SecondPlot { bar: false, points, size: 0.75, gap: 1.5, lines: true, line: Default::default() };
        for bar in [false, true] {
            second.bar = bar;
            chart.plots[0].second = Some(second.clone());
            let svg = chart_svg(&chart, 640., 360.);
            assert_eq!(svg.matches("data-dnacalc=\"chart-mark\"").count(), count + 1, "{svg}");
            assert_eq!(svg.matches("<rect data-dnacalc=\"chart-mark\"").count(), usize::from(bar), "{svg}");
            assert_eq!(svg.matches("chart-series-line").count(), 2, "{svg}");
            assert!(svg.contains(">Other") && !svg.contains("Other, "), "{svg}");
        }
    }

    /// The labels of each ring of a doughnut are those of its own series: their keys, and where someone moved, turned or
    /// filled one.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_labels_of_a_ring_are_those_of_its_series() {
        let mut chart = small_chart();
        let plot = &mut chart.plots[0];
        (plot.kind, plot.hole, plot.vary_colors) = (ChartKind::Doughnut, 0.5, false);
        let mut budget = plot.series[0].clone();
        (budget.values, budget.color, budget.explicit_color) = (vec![Some(47.), Some(11.)], "FF0000".into(), true);
        budget.formatted_values.clear();
        let mut actual = budget.clone();
        (actual.values, actual.color) = (vec![Some(22.), Some(35.)], "0000FF".into());
        let keyed = calc_host::ChartLabels { value: true, legend_key: true, ..Default::default() };
        plot.series = vec![budget, actual];
        let keys = |chart: &ChartView| -> Vec<String> {
            chart_svg(chart, 600., 360.).split('<').filter(|tag| tag.contains("chart-label-key"))
                .map(|tag| tag.split("fill=\"#").nth(1).unwrap()[..6].to_owned()).collect()
        };
        for series in &mut chart.plots[0].series {
            series.labels = Some(keyed.clone());
        }
        assert_eq!(keys(&chart), ["FF0000", "FF0000", "0000FF", "0000FF"]);
        chart.plots[0].series[0].labels = Some(calc_host::ChartLabels { legend_key: false, ..keyed.clone() });
        assert_eq!(keys(&chart), ["0000FF", "0000FF"]);
        // Only the second label of the outer ring is moved, turned and filled.
        let plain = calc_host::ChartLabels { value: true, ..Default::default() };
        let mut own = calc_host::ChartLabels { moved: Some(("0.1".into(), "0".into())), turn: Some(30 * 60_000), ..plain.clone() };
        own.paint.fill = Some("CA13DA".into());
        let label = |chart: &ChartView, text: &str| {
            let svg = chart_svg(chart, 600., 360.);
            let place = svg.find(&format!(">{text}</text>")).unwrap_or_else(|| panic!("{text} in {svg}"));
            svg[svg[..place].rfind("<text ").unwrap()..place].to_owned()
        };
        for series in &mut chart.plots[0].series {
            series.labels = Some(plain.clone());
        }
        let before = ["47", "11", "22", "35"].map(|text| label(&chart, text));
        chart.plots[0].series[1].labels = Some(calc_host::ChartLabels { points: vec![(1, own)], ..plain });
        let after = ["47", "11", "22", "35"].map(|text| label(&chart, text));
        assert_eq!(before[..3], after[..3]);
        assert!((attribute(&after[3], "x") - attribute(&before[3], "x") - 60.).abs() < 0.11 && after[3].contains("rotate(30"), "{after:?}");
        assert_eq!(chart_svg(&chart, 600., 360.).matches("CA13DA").count(), 1);
    }

    /// The slices of a pie and of its second pie stand where Excel 16.0.20729 has them, for 24 sizes and gaps: the answers of
    /// `PieSliceLocation` in the plot area that Excel gives with them.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_pie_and_its_second_plot_stand_as_in_excel() {
        let mut chart = small_chart();
        chart.plots[0].kind = ChartKind::Pie;
        chart.plots[0].series.truncate(1);
        chart.plots[0].series[0].values = (1..=6).map(|value| Some(f64::from(value))).collect();
        let answers = include_str!("../../calc-host-vba/tests/fixtures/chart-kinds/excel.tsv");
        let mut seen = 0;
        for line in answers.lines().filter(|line| line.starts_with("places ") && line.contains("size")) {
            let (what, told) = line.split_once('\t').unwrap();
            let words: Vec<_> = what.split(' ').collect();
            let number = |at: usize| words[at].parse::<f64>().unwrap();
            if words[6] == "plot" {
                let sides: Vec<f64> = told.split(' ').filter_map(|word| word.parse().ok()).collect();
                let inside: [f64; 4] = sides.try_into().unwrap();
                let second = calc_host::chart::SecondPlot {
                    bar: words[1] == "71", points: vec![4, 5], size: number(3) / 100., gap: number(5) / 100., lines: true, line: Default::default(),
                };
                let area = Area { left: inside[0], top: inside[1], right: inside[0] + inside[2], bottom: inside[1] + inside[3], names: 0. };
                PLACES.with_borrow_mut(Places::clear);
                pie_and_second(&mut String::new(), &chart, &chart.plots[0], (&chart.plots[0].series[0], &second), &area, 0);
                continue;
            }
            let point = words[7].parse::<usize>().unwrap() - 1;
            let ours = PLACES.with_borrow(|places| Some((*places.get(&format!("slice:0:{point}"))?, *places.get(&format!("slice-turn:0:{point}"))?)));
            if told.starts_with("error") {
                assert!(ours.is_none(), "{line}");
                continue;
            }
            let ([x, y, _, r], [start, sweep, ..]) = ours.unwrap();
            // The end of the slice, its middle and its start on the circle, the middle of the start's side, the center.
            let places = [(1., r), (0.5, r), (0., r), (0., r / 2.), (0., 0.)].map(|(turn, reach)| {
                let angle = start + turn * sweep;
                (x + reach * angle.sin(), y - reach * angle.cos())
            });
            for (place, told) in places.into_iter().zip(told.split("; ")) {
                let (along, down) = told.split_once(' ').unwrap();
                let (along, down): (f64, f64) = (along.parse().unwrap(), down.parse().unwrap());
                assert!((place.0 - along).abs() < 0.06 && (place.1 - down).abs() < 0.06, "{line}: {place:?}, {told}");
                seen += 1;
            }
        }
        assert_eq!(seen, 12 * 7 * 5 + 12 * 5 * 5);
    }

    /// Pies with their labels, long titles and names on an axis, beside what Excel answered for the same charts.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__pies_titles_and_names_have_excels_places() {
        const PIXELS: f64 = 4. / 3.;
        let answers = include_str!("../fixtures/excel-shapes.tsv");
        let told = |chart: &str, what: &str| -> Option<Vec<f64>> {
            let line = answers.lines().find(|line| line.starts_with(&format!("{chart}\t{what}\t")))?;
            Some(line.rsplit('\t').next()?.split(' ').map(|word| word.parse().unwrap()).collect())
        };
        let text = |text: &str| Some(calc_value::CalcValue::text(calc_value::ExcelText::from_interop_assignment(text)));
        let base = |title: &str, names: &[&str], values: &[f64]| {
            let mut chart = small_chart();
            chart.title = Some(title.into());
            chart.element_text.entry("title".into()).or_default().size = Some(1400);
            chart.legend = None;
            chart.text_style.size = Some(900);
            let series = &mut chart.plots[0].series[0];
            series.values = values.iter().copied().map(Some).collect();
            series.categories = names.iter().map(|name| text(name)).collect();
            series.formatted_values.clear();
            chart
        };
        let mut wrong = Vec::new();
        let mut check = |what: String, ours: [f64; 4], told: &[f64], off: f64| {
            // Excel counts from the chart area, four points inside of the chart.
            let ours = [ours[0] / PIXELS - 4., ours[1] / PIXELS - 4., ours[2] / PIXELS, ours[3] / PIXELS];
            if ours.iter().zip(told).any(|(ours, told)| (ours - told).abs() > off) {
                wrong.push(format!("{what}: {ours:.1?}, Excel {told:?}"));
            }
        };
        let (plain, long) = (["a", "b", "c", "d"], ["Northern region", "South", "Eastern hills and lakes", "West"]);
        for (name, names, position, size, (width, height)) in [
            ("pie-none", plain, "", 9, (360., 220.)),
            ("pie-9-best", plain, "bestFit", 9, (360., 220.)),
            ("pie-9-out", plain, "outEnd", 9, (360., 220.)),
            ("pie-9-in", plain, "inEnd", 9, (360., 220.)),
            ("pie-9-center", plain, "ctr", 9, (360., 220.)),
            ("pie-18-out", plain, "outEnd", 18, (360., 220.)),
            ("pie-18-center", plain, "ctr", 18, (360., 220.)),
            ("pie-36-center", plain, "ctr", 36, (360., 220.)),
            ("pie-names-out", long, "outEnd", 9, (360., 220.)),
            ("pie-names-center", long, "ctr", 9, (360., 220.)),
            ("pie-names-best", long, "bestFit", 9, (360., 220.)),
            ("pie-tall-out", plain, "outEnd", 9, (200., 320.)),
            ("pie-small-out", plain, "outEnd", 9, (160., 110.)),
            ("ring-none", plain, "", 9, (360., 220.)),
            ("ring-9", plain, "", 9, (360., 220.)),
        ] {
            let mut chart = base("One", &names, &[5., 7., 4., 9.]);
            chart.legend = Some("b".into());
            let ring = name.starts_with("ring");
            chart.plots[0].kind = if ring { ChartKind::Doughnut } else { ChartKind::Pie };
            chart.plots[0].hole = 0.75;
            let labelled = !name.ends_with("none");
            chart.plots[0].series[0].labels = labelled.then(|| calc_host::ChartLabels {
                value: !name.contains("names"), category: name.contains("names"), position: (!ring).then(|| position.to_owned()),
                text: calc_host::chart::ChartTextStyle { size: Some(size * 100), ..Default::default() }, ..Default::default()
            });
            let svg = chart_svg(&chart, width * PIXELS, height * PIXELS);
            let places = places(&chart, width * PIXELS, height * PIXELS, false);
            check(name.into(), places["plot"], &told(name, "inside").unwrap(), 1.5);
            for point in 0..if labelled { 4 } else { 0 } {
                let label = svg.split("<text ").find(|tag| tag.starts_with("data-dnacalc=\"chart-data-label\"") && tag.contains(&format!("data-point=\"{point}\""))).unwrap();
                let (x, y) = (attribute(label, "x"), attribute(label, "y"));
                let pixels = f64::from(size) * PIXELS;
                let words = label.split("</text>").next().unwrap().split_once('>').unwrap().1;
                let words = words.split('<').map(|part| part.rsplit('>').next().unwrap()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n");
                let (half_width, half_height) = half_box(&words, (pixels, pixels));
                let middle = y - pixels * 0.34;
                let told = told(name, &format!("label 1.{}", point + 1)).unwrap();
                check(format!("{name} {words:?}"), [x - half_width, middle - half_height, 2. * half_width, 2. * half_height], &told[..4], 4.5);
            }
        }
        let mut wrong_lines = Vec::new();
        let words = "Habitat retention by category for all sites on and off the river in the northern region this year and last year";
        for length in [30, 45, 60, 75, 108] {
            for width in [240., 360.] {
                let name = format!("title-{length}-{width}");
                let chart = base(&words[..length], &plain, &[5., 7., 4., 9.]);
                let places = places(&chart, width * PIXELS, 220. * PIXELS, false);
                let (told, inside) = (told(&name, "title").unwrap(), told(&name, "inside").unwrap());
                let rows = |high: f64| ((high - 3.) / 17.09).round();
                if rows(places["title"][3] / PIXELS) != rows(told[3]) {
                    wrong_lines.push(format!("{name}: {:?}, Excel {told:?}", places["title"]));
                }
                assert!((places["plot-inside"][1] / PIXELS - 4. - inside[1]).abs() < 1., "{name}: {:?}", places["plot-inside"]);
            }
        }
        let names = [
            "Length retained", "Length proposed for enhancement", "On-site and off-site length lost", "Length", "Unbreakablelongcategoryname", "Units",
            "Total on-site", "Net change", "Hedges", "Rivers and lakes", "Trees", "Other",
        ];
        for count in [3, 5, 8, 12] {
            for width in [180., 260., 360., 540.] {
                let name = format!("names-{count}-{width}");
                let chart = base("One", &names[..count], &(0..count).map(|at| (at % 5 + 2) as f64).collect::<Vec<_>>());
                let svg = chart_svg(&chart, width * PIXELS, 220. * PIXELS);
                let places = places(&chart, width * PIXELS, 220. * PIXELS, false);
                check(name.clone(), places["plot-inside"], &told(&name, "inside").unwrap(), 7.5);
                let turn = if count == 3 && width > 200. { None } else if (count, width) == (12, 180.) { Some("rotate(-90 ") } else { Some("rotate(-45 ") };
                assert_eq!(svg.matches(turn.unwrap_or("rotate(")).count(), turn.map_or(0, |_| count), "{name}");
                assert_eq!(svg.contains("Length proposed for\u{2026}<"), turn.is_some(), "{name}");
                assert_eq!(svg.contains(">On-site and off-site length lost<"), (count, width) != (12, 180.) && turn.is_some() || width == 540., "{name}");
            }
        }
        for width in [180., 360.] {
            let name = format!("names-bar-{width}");
            let mut chart = base("One", &names, &(0..12).map(|at| (at % 5 + 2) as f64).collect::<Vec<_>>());
            chart.plots[0].kind = ChartKind::Bar;
            let svg = chart_svg(&chart, width * PIXELS, 260. * PIXELS);
            let places = places(&chart, width * PIXELS, 260. * PIXELS, false);
            check(name.clone(), places["plot-inside"], &told(&name, "inside").unwrap(), 8.);
            assert_eq!(svg.contains(">Length proposed\u{2026}<"), width == 180., "{name}");
        }
        // The second round of answers: slices at every angle and narrow ones, longer names, and very many.
        let mut overlapping = Vec::new();
        let causes = ["Operational support", "Network faults", "Business support", "Tree cutting", "Other", "Quality of supply"];
        for (name, names, values, first, (value, category), position, (width, height)) in [
            ("straight-out-0", &["North", "East", "South", "West"][..], &[1.; 4][..], 315., (false, true), "outEnd", (360., 220.)),
            ("straight-out-5", &["North", "East", "South", "West"], &[1.; 4], 320., (false, true), "outEnd", (360., 220.)),
            ("straight-out-10", &["North", "East", "South", "West"], &[1.; 4], 325., (false, true), "outEnd", (360., 220.)),
            ("straight-out-20", &["North", "East", "South", "West"], &[1.; 4], 335., (false, true), "outEnd", (360., 220.)),
            ("straight-out-30", &["North", "East", "South", "West"], &[1.; 4], 345., (false, true), "outEnd", (360., 220.)),
            ("straight-best", &["North", "East", "South", "West"], &[1.; 4], 315., (false, true), "bestFit", (360., 220.)),
            ("narrow-value-best", &causes, &[440., 378., 16., 9., 60., 120.], 0., (true, false), "bestFit", (360., 220.)),
            ("narrow-name-best", &causes, &[440., 378., 16., 9., 60., 120.], 0., (false, true), "bestFit", (360., 220.)),
            ("narrow-both-best", &causes, &[440., 378., 16., 9., 60., 120.], 0., (true, true), "bestFit", (360., 220.)),
            ("narrow-name-best-large", &causes, &[440., 378., 16., 9., 60., 120.], 0., (false, true), "bestFit", (540., 400.)),
            ("narrow-name-best-small", &causes, &[440., 378., 16., 9., 60., 120.], 0., (false, true), "bestFit", (240., 160.)),
            ("narrow-name-in", &causes, &[440., 378., 16., 9., 60., 120.], 0., (false, true), "inEnd", (360., 220.)),
            ("narrow-name-out", &causes, &[440., 378., 16., 9., 60., 120.], 0., (false, true), "outEnd", (360., 220.)),
        ] {
            let mut chart = base("One", names, values);
            chart.legend = Some("b".into());
            chart.plots[0].kind = ChartKind::Pie;
            chart.plots[0].vary_colors = true;
            chart.plots[0].first_slice = first;
            chart.plots[0].series[0].labels = Some(calc_host::ChartLabels {
                value, category, position: Some(position.to_owned()),
                text: calc_host::chart::ChartTextStyle { size: Some(900), ..Default::default() }, ..Default::default()
            });
            let svg = chart_svg(&chart, width * PIXELS, height * PIXELS);
            let places = places(&chart, width * PIXELS, height * PIXELS, false);
            check(name.into(), places["plot"], &told(name, "inside").unwrap(), 2.);
            // Among narrow slices the best places are near Excel's, not the same. Excel puts
            // the longer name of the narrowest farther out, and in the small chart most are elsewhere.
            let (off, mut boxes) = (if position == "bestFit" && name.starts_with("narrow") { 24. } else { 6. }, Vec::<[f64; 4]>::new());
            for point in 0..names.len() {
                let label = svg.split("<text ").find(|tag| tag.starts_with("data-dnacalc=\"chart-data-label\"") && tag.contains(&format!("data-point=\"{point}\""))).unwrap();
                let (x, y) = (attribute(label, "x"), attribute(label, "y"));
                let words = label.split("</text>").next().unwrap().split_once('>').unwrap().1;
                let words = words.split('<').map(|part| part.rsplit('>').next().unwrap()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n");
                let (half_width, half_height) = half_box(&words, (12., 12.));
                let told = told(name, &format!("label 1.{}", point + 1)).unwrap();
                check(format!("{name} {words:?}"), [x - half_width, y - 12. * 0.34 - half_height, 2. * half_width, 2. * half_height], &told[..4], if name.ends_with("small") { 60. } else if words == "Tree cutting, 9" { 40. } else { off });
                let own = [x - half_width + 2., y - 12. * 0.34 - half_height, x + half_width - 2., y - 12. * 0.34 + half_height];
                if position == "bestFit" && boxes.iter().any(|other| own[0] < other[2] && own[2] > other[0] && own[1] < other[3] && own[3] > other[1]) {
                    overlapping.push(format!("{name} {words:?} lies over another label"));
                }
                boxes.push(own);
            }
        }
        let long = [
            "Total on-site and off-site baseline area and length retained", "Area and length proposed for new work",
            "Total lost in all of the years up to now and in this one", "Units", "Trees and shrubs in lines", "Other",
        ];
        for (kind, bars) in [("51", false), ("57", true)] {
            for count in [2, 3, 6] {
                for width in [180., 260., 400.] {
                    let name = format!("words-{kind}-{count}-{width}");
                    let mut chart = base("One", &long[..count], &[2., 3., 4., 5., 6., 2.][..count]);
                    if bars { chart.plots[0].kind = ChartKind::Bar; }
                    let places = places(&chart, width * PIXELS, 220. * PIXELS, false);
                    // At the narrowest one name takes a line less than in Excel, whose letters differ a little in width.
                    check(name.clone(), places["plot-inside"], &told(&name, "inside").unwrap(), if name == "words-51-3-180" { 12. } else { 8. });
                }
            }
        }
        assert_eq!(wrapped("The off-site years 2011-12", 12., 1.), "The\noff-\nsite\nyears\n2011-12");
        for (count, every, turn) in [(20usize, 1, "rotate(-45 "), (40, 2, "rotate(-45 "), (90, 3, "rotate(-90 ")] {
            let name = format!("many-{count}");
            let names: Vec<String> = (1..=count).map(|at| format!("Place {at}")).collect();
            let chart = base("One", &names.iter().map(String::as_str).collect::<Vec<_>>(), &(0..count).map(|at| (at % 7 + 1) as f64).collect::<Vec<_>>());
            let svg = chart_svg(&chart, 360. * PIXELS, 220. * PIXELS);
            let places = places(&chart, 360. * PIXELS, 220. * PIXELS, false);
            check(name.clone(), places["plot-inside"], &told(&name, "inside").unwrap(), 8.);
            assert_eq!(told(&name, "steps").unwrap()[0] as usize, every);
            assert_eq!(svg.matches(turn).count(), count.div_ceil(every), "{name}");
        }
        // A legend without enough room lists its first entries, as many as Excel, and says nothing of the others.
        let mut chart = base("One", &names, &(0..12).map(|at| (at % 5 + 2) as f64).collect::<Vec<_>>());
        chart.plots[0].kind = ChartKind::Pie;
        chart.plots[0].vary_colors = true;
        chart.legend = Some("r".into());
        let svg = chart_svg(&chart, 240. * PIXELS, 160. * PIXELS);
        let entries: Vec<&str> = svg.split("<g data-dnacalc=\"chart-legend\"").skip(1).map(|entry| entry.split("</g>").next().unwrap()).collect();
        let rows: Vec<usize> = entries.iter().map(|entry| entry.matches("<tspan").count()).collect();
        assert_eq!(rows, [0, 2, 2, 0]);
        assert!(entries[1].contains(">Length proposed<") && entries[1].contains(">for enhancement<"), "{}", entries[1]);
        wrong.extend(wrong_lines);
        wrong.extend(overlapping);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// A label shows the text of its cell before its other parts, and its key before its text.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn labels_show_their_cells_and_keys() {
        let mut chart = small_chart();
        let series = &mut chart.plots[0].series[0];
        series.label_cells = vec![Some("good & new".into())];
        let without = chart_svg(&chart, 640., 360.);
        assert!(!without.contains("good"), "{without}");
        chart.plots[0].series[0].labels = Some(calc_host::ChartLabels { value: true, cells: true, ..Default::default() });
        let cells = chart_svg(&chart, 640., 360.);
        assert!(cells.contains(">good &amp; new, "), "{cells}");
        chart.plots[0].series[0].labels = Some(calc_host::ChartLabels { cells: true, legend_key: true, ..Default::default() });
        let keyed = chart_svg(&chart, 640., 360.);
        assert!(keyed.contains(">good &amp; new<"), "{keyed}");
        assert!(keyed.matches("<rect").count() > cells.matches("<rect").count(), "{keyed}");
    }

    /// dc-zjsg.6: every kind of chart that Insert makes besides the first ones is drawn, saved and read again as the
    /// same picture, and reads its cells after both.
    /// Titles and legends of inserted charts (Excel 16.0.20625, dc-zjsg.6): with one series its name and no legend, with
    /// more "Chart Title" and a legend at the bottom, which a pie and a doughnut always have.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__an_inserted_chart_has_the_title_and_the_legend_excel_gives_it() {
        use calc_host::value::{CellKey, GridArea};
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
        use std::sync::Arc;
        let open = |bytes: Vec<u8>| HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        let one = "Day,Ann\nMon,3\nTue,5\nWed,4";
        let unnamed = "Mon,3\nTue,5\nWed,4";
        let two = "Day,Ann,Ben\nMon,3,4\nTue,5,2\nWed,4,4";
        let points = "X,Ann\n1,3\n2,5\n3,4";
        let cases = [
            ("column", one, "Ann", None), ("column", unnamed, "Chart Title", None), ("column", two, "Chart Title", Some("b")),
            ("column-stacked", one, "Ann", None), ("bar", one, "Ann", None), ("bar", two, "Chart Title", Some("b")),
            ("line", one, "Ann", None), ("line", two, "Chart Title", Some("b")), ("area", one, "Ann", None),
            ("scatter", points, "Ann", None),
            ("pie", one, "Ann", Some("b")), ("pie", two, "Ann", Some("b")), ("pie", unnamed, "Chart Title", Some("b")),
            ("doughnut", one, "Ann", Some("b")), ("doughnut", two, "Chart Title", Some("b")),
        ];
        for (kind, cells, title, legend) in cases {
            let mut book = open(calc_host::blank_package());
            let sheet = book.host().sheets()[0].id();
            let at = |row: usize, column: usize| CellKey::new(sheet, row as u32 + 1, column as u32 + 1).unwrap();
            let mut last = at(0, 0);
            for (row, line) in cells.lines().enumerate() {
                for (column, text) in line.split(',').enumerate() {
                    last = at(row, column);
                    assert!(book.dispatch(SkinIntent::EnterCell { at: last, text: text.into() }).accepted());
                }
            }
            let edits = book.prepare_new_chart(GridArea::new(at(0, 0), last).unwrap(), kind, GridArea::new(at(0, 0), at(30, 12)).unwrap(), None).unwrap();
            assert!(book.dispatch(SkinIntent::Edit { edits }).accepted(), "{kind}");
            let mut saved = Vec::new();
            book.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
            let document = calc_doc::open(Arc::new(MemorySource::new(saved.clone())), &OpenPolicy::default()).unwrap();
            let xml = String::from_utf8(document.package().read_part("xl/charts/dnaChart.xml").unwrap()).unwrap();
            // Excel names the chart itself, as it does its own.
            assert!(xml.contains("<c:title><c:overlay val=\"0\"/><c:txPr ") && xml.contains(" val=\"0\"/><c:plotArea>"), "{kind}: {xml}");
            for book in [&book, &open(saved)] {
                let chart = &book.host().charts(sheet).0[0];
                assert_eq!((chart.title.as_deref(), chart.legend.as_deref()), (Some(title), legend), "{kind} {cells}");
                assert!(!chart.title_bold || chart.element_text["title"].bold == Some(false), "{kind}");
            }
        }
    }

    /// A sheet with a table, and a chart of `kind` over the first `width` columns of it: made now, or read from a file.
    fn newer_chart(kind: &str, width: usize, from_file: bool) -> calc_host::HostSession {
        use calc_host::value::CellKey;
        use calc_host::SkinIntent;
        let mut book = opened(calc_host::blank_package());
        let sheet = book.host().sheets()[0].id();
        let table = "Name,One,Two,Three,Four\nA,3,14,9,12\nB,5,15,11,11\nC,4,13,8,9\nD,2,12,7,10\nE,6,12,9,11\nF,7,13,9,11";
        for (row, line) in table.lines().enumerate() {
            for (column, text) in line.split(',').enumerate() {
                let at = CellKey::new(sheet, row as u32 + 1, column as u32 + 1).unwrap();
                assert!(book.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
            }
        }
        let edits = book.prepare_new_chart(first_cells(&book, 7, width), kind, first_cells(&book, 30, 12), None).unwrap();
        assert!(book.dispatch(SkinIntent::Edit { edits }).accepted(), "{kind}");
        if from_file { opened(written(&mut book).unwrap()) } else { book }
    }

    /// Excel 16.0.20729 draws one drop line in each category, from its highest point, and its dashes begin at the axis. In a
    /// stacked chart the points stand on those below them, and the lines and bars between points follow.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__drop_lines_reach_the_highest_point_as_it_is_drawn() {
        let book = newer_chart("line", 3, false);
        let sheet = book.host().sheets()[0].id();
        let mut chart = book.host().charts(sheet).0.remove(0);
        let plot = &mut chart.plots[0];
        (plot.drop_lines, plot.high_low_lines, plot.up_down_bars) = (true, true, true);
        plot.drop_paint.dash = Some("dash".into());
        let tags = |svg: &str, what: &str| svg.split('<').filter(|tag| tag.contains(what)).map(str::to_owned).collect::<Vec<_>>();
        for (stacked, percent) in [(false, false), (true, false), (true, true)] {
            (chart.plots[0].stacked, chart.plots[0].percent) = (stacked, percent);
            let svg = chart_svg(&chart, 480., 288.);
            let heights: Vec<Vec<f64>> = tags(&svg, "stroke-linejoin").iter().map(|line| {
                let way = line.split(" d=\"").nth(1).unwrap().split('"').next().unwrap();
                way.split(['M', 'L']).skip(1).map(|at| at.split_whitespace().nth(1).unwrap().parse().unwrap()).collect()
            }).collect();
            assert_eq!(heights.len(), 2, "{svg}");
            let (drops, spans) = (tags(&svg, "chart-drop-line"), tags(&svg, "chart-high-low"));
            assert_eq!((drops.len(), spans.len()), (6, 6));
            for at in 0..6 {
                let (top, foot) = (heights[0][at].min(heights[1][at]), heights[0][at].max(heights[1][at]));
                assert!((attribute(&drops[at], "y2") - top).abs() < 0.11 && attribute(&drops[at], "y1") > foot, "{stacked} {percent} {at}: {} {heights:?}", drops[at]);
                assert!((attribute(&spans[at], "y2") - top).abs() < 0.11 && (attribute(&spans[at], "y1") - foot).abs() < 0.11, "{}", spans[at]);
            }
            let first = tags(&svg, "chart-up-down-bar")[0].to_owned();
            assert!((attribute(&first, "y") - heights[0][0].min(heights[1][0])).abs() < 0.11, "{first}");
        }
    }

    /// Up and down bars, and the bodies of a stock chart, reach from one value to the other also where the axis runs down.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn up_and_down_bars_reach_both_values_on_a_reversed_axis() {
        for (kind, rows, bar) in [
            (ChartKind::Line, vec![[10., 80.], [90., 30.]], "chart-up-down-bar"),
            (ChartKind::Stock, vec![[10., 90.], [90., 90.], [10., 30.], [90., 30.]], "chart-mark"),
        ] {
            let mut chart = small_chart();
            let one = chart.plots[0].series[0].clone();
            let plot = &mut chart.plots[0];
            (plot.kind, plot.up_down_bars, plot.high_low_lines) = (kind, true, true);
            plot.series = rows.iter().map(|row| {
                calc_host::chart::SeriesView { values: row.map(Some).to_vec(), formatted_values: Vec::new(), ..one.clone() }
            }).collect();
            for (reversed, base) in [(false, None), (true, None), (false, Some("10")), (true, Some("10"))] {
                let axis = chart.axes.iter_mut().find(|axis| axis.kind == "valAx").unwrap();
                (axis.reversed, axis.log_base) = (reversed, base.map(str::to_owned));
                let svg = chart_svg(&chart, 480., 288.);
                let tags = |what: &str| svg.split('<').filter(|tag| tag.contains(what)).map(str::to_owned).collect::<Vec<_>>();
                let bars: Vec<_> = tags(bar).into_iter().filter(|tag| tag.starts_with("rect ")).collect();
                let spans = tags("chart-high-low");
                assert_eq!((bars.len(), spans.len()), (2, 2), "{svg}");
                for (bar, span) in bars.iter().zip(&spans) {
                    let (one, other) = (attribute(span, "y1"), attribute(span, "y2"));
                    let (top, tall) = (attribute(bar, "y"), attribute(bar, "height"));
                    assert!((top - one.min(other)).abs() < 0.11 && (tall - (one - other).abs()).abs() < 0.16, "{reversed} {base:?}: {bar} {span}");
                }
            }
        }
    }

    /// The first chart of the test workbook: columns of North and South over six months.
    fn columns_by_month() -> ChartView {
        let book = opened(include_bytes!("../../../crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx").to_vec());
        let sheet = book.host().sheets()[0].id();
        book.host().charts(sheet).0.remove(0)
    }

    fn attribute(tag: &str, name: &str) -> f64 {
        tag.split(&format!(" {name}=\"")).nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
    }

    /// The minor gridlines of the categories stand at them, where the minor tick marks do, below the major ones.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_categories_have_minor_gridlines_too() {
        for (kind, across) in [(ChartKind::Column, "x1"), (ChartKind::Bar, "y1"), (ChartKind::Line, "x1")] {
            let mut chart = small_chart();
            chart.plots[0].kind = kind.clone();
            let id = chart.axes.iter().find(|axis| axis.kind == "catAx").unwrap().id;
            let lines = |chart: &ChartView, minor: bool| -> Vec<f64> {
                let marks = format!("data-dnacalc=\"chart-gridline\" data-axis=\"{id}\" data-minor=\"{minor}\"");
                chart_svg(chart, 480., 288.).split('<').filter(|tag| tag.contains(&marks))
                    .inspect(|tag| assert!(!minor || tag.contains("#CA13DA"), "{tag}")).map(|tag| attribute(tag, across)).collect()
            };
            assert_eq!((lines(&chart, true).len(), lines(&chart, false).len()), (0, 0));
            for reversed in [false, true] {
                let axis = chart.axes.iter_mut().find(|axis| axis.id == id).unwrap();
                axis.reversed = reversed;
                axis.major_gridlines = Some(Default::default());
                axis.minor_gridlines = Some(Default::default());
                axis.minor_gridlines.as_mut().unwrap().line = Some("CA13DA".into());
                let (mut minor, mut major) = (lines(&chart, true), lines(&chart, false));
                minor.sort_by(f64::total_cmp);
                major.sort_by(f64::total_cmp);
                assert_eq!((minor.len(), major.len()), (2, 3), "{minor:?} {major:?}");
                for (at, ends) in minor.iter().zip(major.windows(2)) {
                    assert!((at - (ends[0] + ends[1]) / 2.).abs() < 0.11, "{minor:?} {major:?}");
                }
                let svg = chart_svg(&chart, 480., 288.);
                let of = |minor: bool| format!("data-axis=\"{id}\" data-minor=\"{minor}\"");
                assert!(svg.rfind(&of(true)) < svg.find(&of(false)), "the major ones lie over them");
                if kind == ChartKind::Line {
                    // Where the value axis crosses at a category, the major ones stand at the two and the minor one halfway.
                    let crossing = |chart: &mut ChartView, how: Option<&str>| {
                        chart.axes.iter_mut().find(|axis| axis.kind == "valAx").unwrap().cross_between = how.map(str::to_owned);
                    };
                    let held = chart.axes.iter().find(|axis| axis.kind == "valAx").unwrap().cross_between.clone();
                    crossing(&mut chart, Some("midCat"));
                    let (minor, major) = (lines(&chart, true), lines(&chart, false));
                    assert_eq!((minor.len(), major.len()), (1, 2), "{minor:?} {major:?}");
                    assert!((minor[0] - (major[0] + major[1]) / 2.).abs() < 0.11, "{minor:?} {major:?}");
                    crossing(&mut chart, held.as_deref());
                }
            }
        }
    }

    /// The left edges of the columns of the series `series`, by point.
    fn column_edges(svg: &str, series: usize) -> Vec<f64> {
        (0..6)
            .map(|point| {
                let marks = format!("data-series=\"{series}\" data-point=\"{point}\"");
                attribute(svg.split('<').find(|tag| tag.starts_with("rect ") && tag.contains(&marks)).unwrap(), "x")
            })
            .collect()
    }

    /// The names along the category axis, with their places.
    fn category_names(svg: &str, axis: u32) -> Vec<(f64, String)> {
        let start = format!("text data-chart-text=\"axis:{axis}\"");
        svg.split('<')
            .filter(|tag| tag.starts_with(&start) && !tag.contains("data-level"))
            .map(|tag| (attribute(tag, "x"), tag.split('>').nth(1).unwrap().to_owned()))
            .collect()
    }

    /// Finding 19 of the charts review: the columns of a date axis stand at their dates, named in the axis' format.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_date_axis_places_points_by_their_dates() {
        let mut chart = columns_by_month();
        let dates = [44927., 44928., 44947., 44948., 44949., 44950.];
        for series in &mut chart.plots[0].series {
            series.categories = dates.iter().map(|date| Some(calc_value::CalcValue::number(*date))).collect();
        }
        let axis = chart.axes.iter_mut().find(|axis| axis.kind == "catAx").unwrap();
        (axis.kind, axis.number_format) = ("dateAx".into(), Some("yyyy-mm-dd".into()));
        let id = axis.id;
        let svg = chart_svg(&chart, 680., 440.);
        let edges = column_edges(&svg, 0);
        // The drawing has tenths of a pixel, so a day is measured over all of them.
        let day = (edges[5] - edges[0]) / (dates[5] - dates[0]);
        for (edge, date) in edges.iter().zip(dates) {
            assert!((edge - edges[0] - (date - dates[0]) * day).abs() < 0.16, "{edges:?}");
        }
        let names = category_names(&svg, id);
        assert_eq!(names[0].1, "2023-01-01");
        assert!(names.iter().all(|(_, name)| name.starts_with("2023-01-")), "{names:?}");
        assert!(names.windows(2).all(|pair| pair[1].0 - pair[0].0 > 50.), "{names:?}");

        // Dates a month apart are counted in months, however long the month is.
        for series in &mut chart.plots[0].series {
            series.categories = [44927., 44958., 44986., 45017., 45047., 45078.].map(|date| Some(calc_value::CalcValue::number(date))).to_vec();
        }
        let edges = column_edges(&chart_svg(&chart, 680., 440.), 0);
        assert!(edges.windows(2).all(|pair| (pair[1] - pair[0] - (edges[1] - edges[0])).abs() < 0.3), "{edges:?}");
        // Text isn't a date: the axis is drawn as one of names.
        for series in &mut chart.plots[0].series {
            series.categories[2] = Some(calc_value::CalcValue::text(calc_value::ExcelText::from_utf16_code_units("later".encode_utf16().collect())));
        }
        assert!(chart_svg(&chart, 680., 440.).contains(">later<"));
    }

    /// Every kind of chart draws the fill and the outline of its plot, once and behind its marks. A pie's plot is the
    /// square around it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_plot_shows_its_fill_and_outline() {
        for kind in ["column", "scatter", "pie", "doughnut", "pie-of-pie", "bar-of-pie", "radar", "waterfall", "funnel", "histogram", "box-whisker", "treemap", "sunburst"] {
            let (made, second) = kind.split_once("-of-").map_or((kind, None), |(second, _)| ("pie", Some(second == "bar")));
            let book = newer_chart(made, if matches!(kind, "column" | "scatter" | "doughnut" | "radar") { 3 } else { 2 }, false);
            let sheet = book.host().sheets()[0].id();
            let mut chart = book.host().charts(sheet).0.remove(0);
            let areas = |chart: &ChartView| -> Vec<(usize, String)> {
                chart_svg(chart, 480., 288.).match_indices("<rect data-dnacalc=\"chart-plot-area\"").map(|(at, _)| at)
                    .map(|at| (at, chart_svg(chart, 480., 288.)[at..].split('>').next().unwrap().to_owned())).collect()
            };
            chart.plots[0].second = second.map(|bar| calc_host::chart::SecondPlot { bar, points: vec![4, 5], size: 0.75, gap: 1., lines: false, line: Default::default() });
            chart.plot_paint = Default::default();
            assert!(areas(&chart).is_empty(), "{kind}");
            (chart.plot_paint.fill, chart.plot_paint.line) = (Some("1254EA".into()), Some("CA13DA".into()));
            let drawn = areas(&chart);
            assert_eq!(drawn.len(), 1, "{kind}");
            let (at, tag) = &drawn[0];
            assert!(tag.contains("fill=\"#1254EA\"") && tag.contains("stroke=\"#CA13DA\""), "{kind}: {tag}");
            let svg = chart_svg(&chart, 480., 288.);
            assert!(svg[..*at].find("chart-mark").is_none() && svg[*at..].contains("chart-mark"), "{kind}");
            if matches!(kind, "pie" | "doughnut") {
                assert!((attribute(tag, "width") - attribute(tag, "height")).abs() < 0.11, "{tag}");
            }
        }
    }

    /// Finding 20: categories in reverse order run from the right, their series with them, and the value axis stands there.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_reversed_category_axis_turns_the_columns_round() {
        let mut chart = columns_by_month();
        let axis = chart.axes.iter_mut().find(|axis| axis.kind == "catAx").unwrap();
        let id = axis.id;
        axis.reversed = true;
        let svg = chart_svg(&chart, 680., 440.);
        let (first, second) = (column_edges(&svg, 0), column_edges(&svg, 1));
        assert!(first.windows(2).all(|pair| pair[1] < pair[0]), "{first:?}");
        assert!(first.iter().zip(&second).all(|(first, second)| second < first), "{first:?} {second:?}");
        let names = category_names(&svg, id);
        assert_eq!(names.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>(), ["Jan", "Feb", "Mar", "Apr", "May", "Jun"]);
        for ((at, name), first) in names.iter().zip(&first) {
            assert!((at - first).abs() < 5., "{name} at {at}, its column from {first}");
        }
        let values = chart.axes.iter().find(|axis| axis.kind == "valAx").unwrap().id;
        assert!(category_names(&svg, values).iter().all(|(at, _)| *at > first[0]), "the value axis is at the right");
    }

    /// Finding 9: the names above the last level have a row of their own, each in the middle of its categories.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_outer_level_of_names_stands_under_its_categories() {
        let mut chart = columns_by_month();
        for series in &mut chart.plots[0].series {
            series.outer_levels = vec![vec![Some("First half".into()), None, None, Some("Spring".into()), None, None]];
        }
        let svg = chart_svg(&chart, 680., 440.);
        let level = |name: &str| {
            let tag = svg.split('<').find(|tag| tag.contains("data-level=\"1\"") && tag.ends_with(&format!(">{name}"))).unwrap();
            (attribute(tag, "x"), attribute(tag, "y"))
        };
        let id = chart.axes.iter().find(|axis| axis.kind == "catAx").unwrap().id;
        let names = category_names(&svg, id);
        assert!((level("First half").0 - names[1].0).abs() < 0.2);
        assert!((level("Spring").0 - names[4].0).abs() < 0.2);
        assert!(level("Spring").1 > column_edges(&svg, 0)[0] && svg.contains(">Jun<"));
    }

    /// Finding 6: the label of a point that shows a cell.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_label_of_a_cell_is_drawn() {
        let mut chart = columns_by_month();
        let labels = chart.plots[0].series[0].labels.insert(Default::default());
        let mut own = labels.clone();
        own.source = Some(Default::default());
        own.source.as_mut().unwrap().cache = vec![Some("Total".into())];
        labels.points = vec![(0, own)];
        let svg = chart_svg(&chart, 680., 440.);
        assert_eq!(svg.matches(">Total<").count(), 1, "{svg}");
    }

    fn opened(bytes: Vec<u8>) -> calc_host::HostSession {
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
        let mut book = HostSession::open(std::sync::Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
        assert!(book.dispatch(SkinIntent::Recalculate).accepted());
        book
    }

    fn written(book: &mut calc_host::HostSession) -> Result<Vec<u8>, String> {
        let mut saved = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut saved).map(|_| saved).map_err(|error| error.to_string())
    }

    /// The first `rows` rows and `columns` columns of the first sheet.
    fn first_cells(book: &calc_host::HostSession, rows: u32, columns: usize) -> calc_host::value::GridArea {
        use calc_host::value::{CellKey, GridArea};
        let sheet = book.host().sheets()[0].id();
        GridArea::new(CellKey::new(sheet, 1, 1).unwrap(), CellKey::new(sheet, rows, columns as u32).unwrap()).unwrap()
    }

    /// The one chart of the first sheet as it is drawn.
    fn one_picture(book: &calc_host::HostSession) -> String {
        let (charts, unread) = book.host().charts(book.host().sheets()[0].id());
        assert_eq!((charts.len(), unread), (1, 0));
        chart_svg(&charts[0], 480., 288.)
    }

    /// Makes `change` to the one chart: whether it was refused or had nothing to do, else what is wrong with the
    /// picture then or after saving and reading again.
    fn changed_chart(book: &mut calc_host::HostSession, change: &calc_host::ChartDesign) -> &'static str {
        let sheet = book.host().sheets()[0].id();
        let name = book.host().model().definitions().charts(sheet)[0].name.clone();
        let before = one_picture(book);
        let edits = match book.prepare_chart_design(sheet, &name, change) {
            Ok(edits) if edits.is_empty() => return "nothing to do",
            Ok(edits) => edits,
            Err(_) => return "refused",
        };
        assert!(book.dispatch(calc_host::SkinIntent::Edit { edits }).accepted(), "{change:?}");
        assert_eq!(book.host().model().definitions().charts(sheet)[0].name, name, "it keeps its name");
        let now = one_picture(book);
        if now.contains("chart-notice") {
            return "not drawn";
        }
        let Ok(saved) = written(book) else { return "not saved" };
        let again = opened(saved);
        if one_picture(&again) != now {
            "different after reopening"
        } else if now == before {
            "same picture"
        } else {
            "changed"
        }
    }

    /// What the Chart Design tab does to a chart of each of the newer kinds shows at once, is saved and read again, for
    /// charts just made and those of a file.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__the_newer_charts_change_after_they_are_made() {
        use calc_host::ChartDesign;
        let mut failed = Vec::new();
        for (kind, width) in [
            ("radar", 3), ("radar-markers", 3), ("radar-filled", 3), ("bubble", 3), ("stock", 4), ("waterfall", 2), ("funnel", 2),
            ("treemap", 2), ("sunburst", 2), ("histogram", 2), ("pareto", 2), ("box-whisker", 3),
        ] {
            for from_file in [false, true] {
                let changes = [
                    ("title", ChartDesign::Title(Some("Mine".into()))),
                    ("no title", ChartDesign::Title(None)),
                    ("legend", ChartDesign::Legend(Some("r".into()))),
                    ("no legend", ChartDesign::Legend(None)),
                    ("labels", ChartDesign::Labels(Some(None))),
                    ("no labels", ChartDesign::Labels(None)),
                    ("axis title", ChartDesign::AxisTitle { vertical: true, title: Some("Up".into()) }),
                    ("no axis", ChartDesign::Axis { vertical: true, shown: false }),
                    ("no gridlines", ChartDesign::Gridlines { vertical: true, minor: false, shown: false }),
                    ("minor gridlines", ChartDesign::Gridlines { vertical: true, minor: true, shown: true }),
                    ("names title", ChartDesign::AxisTitle { vertical: false, title: Some("Along & down".into()) }),
                    ("no names", ChartDesign::Axis { vertical: false, shown: false }),
                    ("names gridlines", ChartDesign::Gridlines { vertical: false, minor: false, shown: true }),
                    ("fewer rows", ChartDesign::Source(first_cells(&newer_chart(kind, width, false), 5, width))),
                    ("switch", ChartDesign::SwitchRowColumn),
                ];
                for (what, change) in changes {
                    let result = changed_chart(&mut newer_chart(kind, width, from_file), &change);
                    let modern = !matches!(kind, "radar" | "radar-markers" | "radar-filled" | "bubble" | "stock");
                    let labelled = matches!(kind, "waterfall" | "funnel" | "treemap" | "sunburst");
                    let expected = match what {
                        // One series has none, and these kinds none at first.
                        "no legend" if !matches!(kind, "radar" | "radar-markers" | "radar-filled" | "stock" | "waterfall" | "treemap") => "nothing to do",
                        "labels" if labelled => "same picture",
                        "no labels" if !labelled && !modern && from_file => "same picture",
                        "no labels" if !labelled => "nothing to do",
                        "names title" | "no names" | "names gridlines" | "minor gridlines" if !modern => continue,
                        "axis title" | "no axis" | "no gridlines" | "minor gridlines" | "names title" | "no names" | "names gridlines"
                            if matches!(kind, "treemap" | "sunburst") => "refused",
                        // It has the axis of its names alone, which stands upright.
                        "names title" | "no names" | "names gridlines" if kind == "funnel" => "refused",
                        "no gridlines" if kind == "funnel" => "nothing to do",
                        // Its file holds them, and nothing shows.
                        "minor gridlines" if kind == "funnel" => "same picture",
                        // Its rows are not three or four prices.
                        "switch" if kind == "stock" => "refused",
                        _ => "changed",
                    };
                    if result != expected {
                        failed.push(format!("{kind} {} {what}: {result}", if from_file { "file" } else { "new" }));
                    }
                }
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// Add Chart Element's trendlines, error bars, lines and up/down bars show at once, are saved and read again, and go
    /// again, in a chart just made and in one of a file (dc-sei2d). A kind that cannot have them loses them.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__trendlines_error_bars_and_lines_come_and_go() {
        use calc_host::{ChartDesign, ChartTrendline};
        let trend = |series, kind: &str, order, period, forward: Option<&str>| ChartDesign::Trendline {
            series,
            line: ChartTrendline { kind: kind.into(), order, period, forward: forward.map(str::to_owned), ..Default::default() },
        };
        let bars = |kind, amount: Option<&str>| ChartDesign::ErrorBars(Some((kind, amount.map(str::to_owned))));
        let mut failed = Vec::new();
        for kind in ["column", "bar", "line", "area", "scatter", "bubble", "column-stacked", "line-percent", "combo", "pie", "radar", "stock", "waterfall"] {
            let width = match kind { "bubble" => 5, "stock" => 4, "waterfall" => 2, _ => 3 };
            for from_file in [false, true] {
                let points = matches!(kind, "scatter" | "bubble");
                let plain = points || matches!(kind, "column" | "bar" | "line" | "area" | "combo");
                let can_error = plain || kind == "column-stacked";
                let lines = matches!(kind, "line" | "area" | "combo");
                let mut book = newer_chart(kind, width, from_file);
                // Each on top of the ones before it.
                for (what, change, can, mark, marks) in [
                    ("linear", trend(0, "linear", None, None, Some("2")), plain, "chart-trendline", 1),
                    ("poly", trend(0, "poly", Some(3), None, None), plain, "chart-trendline", 2),
                    ("average", trend(usize::from(!points), "movingAvg", None, Some(2), None), plain, "chart-trendline", 3),
                    ("order", trend(0, "poly", Some(7), None, None), false, "chart-trendline", 3),
                    ("series", trend(9, "linear", None, None, None), false, "chart-trendline", 3),
                    ("errors", bars("stdErr", None), can_error, "chart-error-bar", 1),
                    ("percent", bars("percentage", Some("5")), can_error, "chart-error-bar", 1),
                    ("drop", ChartDesign::Lines { drop: true, high_low: false }, lines, "chart-drop-line", 1),
                    ("high-low", ChartDesign::Lines { drop: false, high_low: true }, matches!(kind, "line" | "combo"), "chart-high-low", if kind == "combo" { 0 } else { 6 }),
                    ("up and down", ChartDesign::UpDownBars(true), kind == "line", "chart-up-down-bar", 6),
                    ("labels", ChartDesign::Labels(Some(None)), plain, "chart-trendline", 3),
                    ("no lines", ChartDesign::Lines { drop: false, high_low: false }, lines, "chart-high-low", 0),
                    ("no up and down", ChartDesign::UpDownBars(false), kind == "line", "chart-up-down-bar", 0),
                    ("no errors", ChartDesign::ErrorBars(None), can_error, "chart-error-bar", 0),
                    ("no trendlines", ChartDesign::NoTrendlines, plain, "chart-trendline", 0),
                ] {
                    if what == "labels" && !can {
                        continue;
                    }
                    let result = changed_chart(&mut book, &change);
                    let drawn = one_picture(&book).matches(&format!("data-dnacalc=\"{mark}\"")).count();
                    let fits = match (can, result) {
                        (false, "refused" | "nothing to do") => true,
                        (true, "changed") => if mark == "chart-error-bar" || mark == "chart-drop-line" { (drawn > 0) == (marks > 0) } else { drawn == marks },
                        // Labels of an area chart that stand where they like are not drawn yet.
                        (true, "same picture") if what == "labels" => kind == "area",
                        // A line of one series in a combination has no highest and lowest point.
                        (true, "same picture") => kind == "combo" && marks == 0,
                        _ => false,
                    };
                    if !fits {
                        failed.push(format!("{kind} {} {what}: {result}, {drawn} drawn", if from_file { "file" } else { "new" }));
                    }
                }
                if kind == "line" {
                    for change in [trend(0, "linear", None, None, None), bars("stdDev", Some("1")), ChartDesign::UpDownBars(true), ChartDesign::Lines { drop: false, high_low: true }] {
                        assert_eq!(changed_chart(&mut book, &change), "changed");
                    }
                    assert!(one_picture(&book).contains("Linear (One)"));
                    for next in ["line-stacked", "column", "pie"] {
                        let mut copy = opened(written(&mut book).unwrap());
                        for (which, book) in [("open", &mut copy)].into_iter().chain((next == "pie").then_some(("same", &mut book))) {
                            let result = changed_chart(book, &ChartDesign::Kind(next.into()));
                            let left = ["chart-trendline", "chart-up-down-bar", "chart-high-low"].map(|mark| one_picture(book).contains(mark));
                            if result != "changed" || left[1] && next == "column" || left[0] && next != "column" {
                                failed.push(format!("line to {next} {which}: {result} {left:?}"));
                            }
                        }
                    }
                }
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// The labels a person adds to a pie are dark gray inside it, also after saving (Excel 16.0.20625, dc-zjsg.6).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__labels_added_to_a_pie_look_like_excels() {
        for from_file in [false, true] {
            let mut book = newer_chart("pie", 2, from_file);
            assert_eq!(changed_chart(&mut book, &calc_host::ChartDesign::Labels(Some(None))), "changed", "{from_file}");
            let picture = one_picture(&book);
            assert!(picture.matches("text-anchor=\"middle\" fill=\"#404040\" font-size=\"12.00\"").count() > 2, "{picture}");
        }
    }

    /// The table under the plot shows every value, names the categories in place of the axis, and is saved.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__a_data_table_stands_under_the_plot() {
        use calc_host::ChartDesign::{DataTable, Kind};
        for kind in ["column", "column-percent", "bar", "line", "area", "combo", "pie", "scatter", "radar", "treemap"] {
            for from_file in [false, true] {
                let what = format!("{kind} {from_file}");
                let mut book = newer_chart(kind, 3, from_file);
                if matches!(kind, "pie" | "scatter" | "radar" | "treemap") {
                    assert_eq!(changed_chart(&mut book, &DataTable(Some(true))), "refused", "{what}");
                    continue;
                }
                let (plain, count) = (one_picture(&book), |picture: &str, mark: &str| picture.matches(mark).count());
                assert_eq!(changed_chart(&mut book, &DataTable(Some(true))), "changed", "{what}");
                let picture = one_picture(&book);
                let (names, series) = (count(&picture, "chart-table-name"), count(&picture, "chart-table-series"));
                assert_eq!((names, series, count(&picture, "chart-table-value")), (6, 2, 12), "{what}");
                // The names stand in the middle of the columns, once.
                let shown = picture.split("<text ").filter(|text| text.contains(">A</text>") && !text.contains("visibility=\"hidden\"")).count();
                assert_eq!(shown, if kind == "bar" { 2 } else { 1 }, "{what}: {picture}");
                assert_eq!(count(&picture, "translate("), 2, "{what}");
                assert_eq!(changed_chart(&mut book, &DataTable(Some(false))), "changed", "{what}");
                assert_eq!(count(&one_picture(&book), "translate("), 0, "{what}");
                // From a file it goes and comes there too.
                let mut again = opened(written(&mut book).unwrap());
                assert_eq!(changed_chart(&mut again, &DataTable(Some(true))), "changed", "{what}");
                assert_eq!(one_picture(&again), picture, "{what}");
                assert_eq!(changed_chart(&mut again, &DataTable(None)), "changed", "{what}");
                assert_eq!(one_picture(&again), plain, "{what}");
                // It stays with a kind that can have one.
                assert_eq!(changed_chart(&mut book, &Kind("column-stacked".into())), "changed", "{what}");
                assert_eq!(count(&one_picture(&book), "chart-table-value"), 12, "{what}");
                assert_eq!(changed_chart(&mut book, &Kind("pie".into())), "changed", "{what}");
                assert_eq!(count(&one_picture(&book), "chart-data-table"), 0, "{what}");
            }
        }
    }

    /// Excel's own bar, stacked column and stock charts with a data table, drawn at their size (Excel 16.0.20625, 23
    /// December 2026): the order of the rows and of the legend, the room over the table of bars, the closing dots, the
    /// color of the high-low lines and the steps of the axis.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__the_data_tables_that_excel_made_look_like_excels() {
        let picture = |bytes: &[u8]| {
            let book = opened(bytes.to_vec());
            let (charts, _) = book.host().charts(book.host().sheets()[0].id());
            chart_svg(&charts[0], 641., 385.)
        };
        // The text of each element with this mark, and where it stands from above.
        let texts = |picture: &str, mark: &str| -> Vec<(String, f64)> {
            picture.split("<text ").filter(|text| text.contains(mark)).map(|text| {
                let y = text.split(" y=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
                (text.split('>').nth(1).unwrap().split('<').next().unwrap().to_owned(), y)
            }).collect()
        };
        let names = |picture: &str, mark: &str| texts(picture, mark).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        let legend = |picture: &str| picture.split("chart-legend-description\">").nth(1).unwrap().split('<').next().unwrap().to_owned();
        let (forward, backward) = (["North", "South", "West"], ["West", "South", "North"]);

        let bar = picture(include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-table-by-excel-bar.xlsx"));
        assert_eq!(names(&bar, "chart-table-series"), backward, "{bar}");
        assert_eq!(legend(&bar), "Legend: West; South; North");
        assert_eq!(texts(&bar, "chart-axis-tick").len(), 11, "0 to 20 in steps of 2: {bar}");
        let (axis, head) = (texts(&bar, "chart-axis-tick")[0].1, texts(&bar, "chart-table-name")[0].1);
        // 25 pixels from the middle of the numbers to the middle of the names.
        assert!((head - axis - 25.).abs() < 1., "{axis} {head}");

        let stacked = picture(include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-table-by-excel-stacked.xlsx"));
        assert_eq!(names(&stacked, "chart-table-series"), backward, "{stacked}");
        assert_eq!(legend(&stacked), "Legend: North; South; West");

        let stock = picture(include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-table-by-excel-stock.xlsx"));
        assert_eq!(names(&stock, "chart-table-series"), forward, "{stock}");
        assert_eq!(names(&stock, "chart-axis-tick").len(), 11, "{stock}");
        let lines: Vec<_> = stock.split('<').filter(|part| part.contains("chart-high-low")).collect();
        assert!(lines.len() == 4 && lines.iter().all(|line| line.contains("stroke=\"#404040\" stroke-width=\"1\"")), "{lines:?}");
        assert_eq!(stock.matches("<path data-dnacalc=\"chart-mark\"").count(), 4, "{stock}");
        // A dot for the closing prices alone, in the table and in the legend.
        assert_eq!(stock.matches("196B24").count(), 2 * (4 + 2), "{stock}");
        // The rows are 19 and 20 pixels high, that of the names 18.
        let rows = texts(&stock, "chart-table-series");
        assert!((rows[1].1 - rows[0].1 - 19.3).abs() < 0.4, "{rows:?}");
    }

    /// A title in a color of the theme keeps it in the file when it begins to show a cell.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_linked_title_keeps_its_theme_color() {
        let mut book = opened(include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-by-excel-radar.xlsx").to_vec());
        let link = calc_host::ChartDesign::Formula(calc_host::ChartPiece::Title, "=$A$2".into());
        assert_eq!(changed_chart(&mut book, &link), "changed");
        let picture = one_picture(&opened(written(&mut book).unwrap()));
        let title = picture.split("data-dnacalc=\"chart-title\"").nth(1).unwrap().split('>').next().unwrap();
        assert!(title.contains("fill=\"#595959\""), "{title}");
    }

    /// Charts that Excel saved, whose cells go by hidden names and whose colors are the theme's, change as well.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__charts_that_excel_saved_change() {
        use calc_host::ChartDesign;
        for (what, bytes, rows) in [
            ("radar", &include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-by-excel-radar.xlsx")[..], 3),
            ("box and whisker", &include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-by-excel-box-whisker.xlsx")[..], 5),
        ] {
            for change in [
                ChartDesign::Title(Some("Mine".into())),
                ChartDesign::Title(None),
                ChartDesign::Legend(Some("l".into())),
                ChartDesign::Labels(Some(None)),
                ChartDesign::AxisTitle { vertical: true, title: Some("Up & <away>".into()) },
                ChartDesign::Axis { vertical: true, shown: false },
                ChartDesign::Gridlines { vertical: true, minor: false, shown: false },
                ChartDesign::Gridlines { vertical: true, minor: true, shown: true },
                ChartDesign::Source(first_cells(&opened(bytes.to_vec()), rows, 3)),
                ChartDesign::SwitchRowColumn,
                ChartDesign::Kind("column".into()),
                ChartDesign::Kind("treemap".into()),
            ] {
                let mut book = opened(bytes.to_vec());
                assert_eq!(changed_chart(&mut book, &change), "changed", "{what}: {change:?}");
                // Excel refuses a workbook whose chart of 2016 names its namespaces again inside the part.
                let saved = written(&mut book).unwrap();
                for entry in zip_support::parse_zip(&saved).entries.iter().filter(|entry| entry.name.starts_with("xl/charts/chartEx")) {
                    let payload = entry.payload(&saved);
                    let part = if entry.method == 0 { payload.to_vec() } else { miniz_oxide::inflate::decompress_to_vec(payload).unwrap() };
                    assert_eq!(String::from_utf8(part).unwrap().matches("xmlns:cx=").count(), 1, "{what}: {change:?}");
                }
            }
        }
    }

    /// A chart of 2016 keeps the text its title showed; one of the older kinds shows the cell further.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_linked_title_goes_along_to_another_kind() {
        use calc_host::ChartDesign;
        let bytes = &include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-by-excel-radar.xlsx")[..];
        for (kind, linked) in [("column", true), ("treemap", false)] {
            let mut book = opened(bytes.to_vec());
            let sheet = book.host().sheets()[0].id();
            let name = book.host().model().definitions().charts(sheet)[0].name.clone();
            let link = ChartDesign::Formula(calc_host::ChartPiece::Title, "=$A$2".into());
            let edits = book.prepare_chart_design(sheet, &name, &link).unwrap();
            assert!(book.dispatch(calc_host::SkinIntent::Edit { edits }).accepted());
            let title = |book: &calc_host::HostSession| {
                let (host, sheet) = (book.host(), book.host().sheets()[0].id());
                let chart = &host.model().definitions().charts(sheet)[0];
                (host.shown_chart_title(sheet, chart), chart.title_formula.is_some())
            };
            let (shown, _) = title(&book);
            assert!(shown.as_ref().is_some_and(|text| !text.is_empty()));
            assert_eq!(changed_chart(&mut book, &ChartDesign::Kind(kind.into())), "changed", "{kind}");
            assert_eq!(title(&book), (shown.clone(), linked), "{kind}");
            assert_eq!(title(&opened(written(&mut book).unwrap())), (shown, linked), "{kind}, saved");
        }
    }

    /// An axis that was hidden, titled or given gridlines goes back to what Excel saved.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__the_axes_of_a_chart_of_2016_go_back() {
        use calc_host::ChartDesign::{Axis, AxisTitle, Gridlines};
        let bytes = &include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-by-excel-box-whisker.xlsx")[..];
        let title = |vertical: bool, title: Option<&str>| AxisTitle { vertical, title: title.map(str::to_owned) };
        let first = one_picture(&opened(bytes.to_vec()));
        for [there, back] in [
            [Axis { vertical: true, shown: false }, Axis { vertical: true, shown: true }],
            [Axis { vertical: false, shown: false }, Axis { vertical: false, shown: true }],
            [title(true, Some("Up")), title(true, None)],
            [title(false, Some("Along")), title(false, None)],
            [Gridlines { vertical: true, minor: false, shown: false }, Gridlines { vertical: true, minor: false, shown: true }],
            [Gridlines { vertical: false, minor: false, shown: true }, Gridlines { vertical: false, minor: false, shown: false }],
            [Gridlines { vertical: false, minor: true, shown: true }, Gridlines { vertical: false, minor: true, shown: false }],
        ] {
            let mut book = opened(bytes.to_vec());
            assert_eq!(changed_chart(&mut book, &there), "changed", "{there:?}");
            let mut again = opened(written(&mut book).unwrap());
            assert_eq!(changed_chart(&mut again, &back), "changed", "{back:?}");
            assert_eq!(one_picture(&again), first, "{back:?}");
        }
    }

    /// The lines of the axes of these charts are as pale as their gridlines, minor ones too, and a funnel shows no
    /// gridlines though its file has them (Excel 16.0.20625, 23 December 2026).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__the_lines_of_the_charts_of_2016_are_pale() {
        use calc_host::ChartDesign::{Axis, Gridlines};
        for (kind, lines) in [("waterfall", 2), ("histogram", 2), ("pareto", 2), ("box-whisker", 2), ("funnel", 1)] {
            let mut book = newer_chart(kind, 6, false);
            for minor in [true, false] {
                let expected = if kind == "funnel" { "same picture" } else { "changed" };
                assert_eq!(changed_chart(&mut book, &Gridlines { vertical: kind == "funnel", minor, shown: true }), expected, "{kind}");
            }
            let drawn = one_picture(&book);
            assert_eq!(drawn.matches("data-dnacalc=\"chart-axis-line\"").count(), lines, "{kind}");
            assert_eq!(drawn.contains("chart-gridline"), kind != "funnel", "{kind}");
            for line in drawn.split("<line ").skip(1).filter(|line| line.starts_with("data-dnacalc=\"chart-gridline") || line.starts_with("data-dnacalc=\"chart-axis-line")) {
                assert!(line.contains(&format!("stroke=\"{GRID}\"")), "{kind}: {line}");
            }
            // The line at the values goes with their axis.
            if kind != "funnel" {
                assert_eq!(changed_chart(&mut book, &Axis { vertical: true, shown: false }), "changed", "{kind}");
                assert_eq!(one_picture(&book).matches("data-dnacalc=\"chart-axis-line\"").count(), 1, "{kind}");
            }
        }
    }

    /// Change Chart Type takes a chart from any kind to any other.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__a_chart_becomes_any_other_kind() {
        let kinds = [
            "column", "column-percent", "bar-stacked", "line", "area", "pie", "doughnut", "scatter", "combo", "radar", "radar-filled", "bubble", "stock",
            "waterfall", "treemap", "histogram", "box-whisker",
        ];
        let mut failed = Vec::new();
        for (i, from) in kinds.into_iter().enumerate() {
            for (j, to) in kinds.into_iter().enumerate().filter(|(j, _)| *j != i) {
                // Every other pair from a file.
                let from_file = (i + j) % 2 == 0;
                let result = changed_chart(&mut newer_chart(from, 4, from_file), &calc_host::ChartDesign::Kind(to.into()));
                // One series is no combination and no stock chart. Without X values a scatter chart counts its points, as in Excel.
                let single = matches!(from, "waterfall" | "treemap" | "histogram") && matches!(to, "combo" | "stock");
                let expected = if single { "refused" } else { "changed" };
                if result != expected {
                    failed.push(format!("{from} {} {to}: {result}", if from_file { "file" } else { "new" }));
                }
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_zjsg_6__radar_bubble_stock_and_the_charts_of_2016_are_made_saved_and_read_again() {
        use calc_doc::model::{Axis, AxisChange, AxisEdit};
        use calc_host::value::{CellKey, GridArea};
        use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
        use std::sync::Arc;
        let open = |bytes: Vec<u8>| {
            let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), HostOptions::default()).unwrap();
            assert!(book.dispatch(SkinIntent::Recalculate).accepted());
            book
        };
        let count = |svg: &str, needle: &str| svg.matches(needle).count();
        let prices = "Day,Open,High,Low,Close\nMon,10,14,9,12\nTue,12,15,11,11\nWed,11,13,8,9\nThu,9,12,7,10\nFri,10,12,9,11";
        let groups = "Region,City,Sales\nNorth,Oslo,8\n,Bergen,4\nSouth,Rome,6\n,Bari,2";
        let named = "Kind,Count\nB,3\nA,5\nB,4\nC,1";
        // The kind, its cells, the plot in the file, the series, and a mark that its picture has as often as said.
        let cases: [(&str, &str, &str, usize, &str, usize); 16] = [
            ("radar", "Skill,Ann,Ben\nSpeed,3,4\nPower,5,2\nCare,4,4", "radarChart", 2, "chart-radar-ring", 0),
            ("radar-markers", "Skill,Ann,Ben\nSpeed,3,4\nPower,5,2\nCare,4,4", "radarChart", 2, "chart-mark\" d=", 6),
            ("radar-filled", "Skill,Ann,Ben\nSpeed,3,4\nPower,5,2\nCare,4,4", "radarChart", 2, "chart-mark\" d=", 0),
            // More rows than columns below the headings run down, others across.
            ("bubble", "X,Y,Size\n1,2,10\n2,4,20\n3,3,40\n4,1,30", "bubbleChart", 1, "data-size=", 4),
            ("bubble", ",P,Q,R\nk,1,2,3\nl,4,6,5\nm,7,8,9", "bubbleChart", 2, "data-size=", 6),
            ("stock", prices, "stockChart", 4, "chart-high-low", 5),
            ("stock", "Day,High,Low,Close\nMon,14,9,12\nTue,15,11,11\nWed,13,8,9", "stockChart", 3, "chart-high-low", 3),
            ("waterfall", "Step,Change\nStart,10\nLoss,-4\nGain,6", "cx:waterfall", 1, "chart-mark", 3),
            ("funnel", "Stage,People\nSeen,100\nAsked,40\nBought,15", "cx:funnel", 1, "chart-mark", 3),
            ("treemap", groups, "cx:treemap", 1, "chart-mark", 4),
            ("sunburst", groups, "cx:sunburst", 1, "chart-mark", 6),
            ("histogram", "Size\n1\n2\n2\n3\n9", "cx:clusteredColumn", 1, "chart-pareto", 0),
            ("histogram", "Kind,Size\na,5\nb,7\nc,1\nd,3", "cx:clusteredColumn", 1, "chart-mark", 2),
            ("pareto", named, "cx:clusteredColumn", 1, "chart-pareto", 1),
            ("box-whisker", "Class,Old,New\nA,1,2\nA,3,5\nA,8,6\nB,2,3\nB,4,4\nB,9,8", "cx:boxWhisker", 2, "chart-mark", 4),
            // Along rows.
            ("sunburst", "Region,North,,South\nCity,Oslo,Bergen,Rome\nSales,8,4,6", "cx:sunburst", 1, "chart-mark", 5),
        ];
        for (kind, cells, plot, series, mark, marks) in cases {
            let mut book = open(calc_host::blank_package());
            let sheet = book.host().sheets()[0].id();
            let at = |row: usize, column: usize| CellKey::new(sheet, row as u32 + 1, column as u32 + 1).unwrap();
            let mut last = (0, 0);
            for (row, line) in cells.lines().enumerate() {
                for (column, text) in line.split(',').enumerate() {
                    last = (row, column);
                    if !text.is_empty() {
                        assert!(book.dispatch(SkinIntent::EnterCell { at: at(row, column), text: text.into() }).accepted());
                    }
                }
            }
            let shown = GridArea::new(at(0, 0), at(30, 12)).unwrap();
            let selected = GridArea::new(at(0, 0), at(last.0, last.1)).unwrap();
            // An empty selection makes no chart of a kind that needs its data.
            if plot.starts_with("cx:") {
                assert!(book.prepare_new_chart(GridArea::cell(at(40, 40)), kind, shown, None).is_err(), "{kind}");
            }
            let edits = book.prepare_new_chart(selected, kind, shown, None).unwrap_or_else(|reason| panic!("{kind}: {reason}"));
            assert!(book.dispatch(SkinIntent::Edit { edits }).accepted(), "{kind}");
            let picture = |book: &HostSession| {
                let (charts, unread) = book.host().charts(sheet);
                assert_eq!((charts.len(), unread), (1, 0), "{kind}");
                chart_svg(&charts[0], 480., 288.)
            };
            let made = &book.host().model().definitions().charts(sheet)[0].plots[0];
            assert_eq!((made.kind.as_str(), made.series.len()), (plot, series), "{kind}");
            let first = picture(&book);
            assert!(!first.contains("chart-notice") && !first.contains("is not drawn here"), "{kind}: {first}");
            if marks > 0 || mark == "chart-pareto" || mark.starts_with("chart-mark") {
                assert_eq!(count(&first, mark), marks, "{kind}: {first}");
            }
            match kind {
                "waterfall" => assert!(["Increase", "Decrease", "Total", "-4"].iter().all(|text| first.contains(&format!(">{text}</text>"))), "{first}"),
                "treemap" => assert!(first.contains("Legend: North; South<"), "{first}"),
                // The axes have room for the largest bubble (Excel 16.0.20625).
                "bubble" => {
                    let axes = if series == 1 { [(0., 5.), (0., 5.)] } else { [(0., 3.5), (-2., 12.)] };
                    for (name, (low, high)) in ["x", "y"].into_iter().zip(axes) {
                        assert!(first.contains(&format!("data-{name}-min=\"{low}\" data-{name}-max=\"{high}\"")), "{first}");
                    }
                }
                "sunburst" if cells == groups => {
                    for name in ["North", "South", "Oslo", "Bergen", "Rome", "Bari"] {
                        assert!(first.contains(&format!(">{name}</text>")), "{name}: {first}");
                    }
                }
                "box-whisker" => assert!(first.contains(">9</text>") && first.contains(">10</text>") && !first.contains(">11</text>"), "{first}"),
                "histogram" => {
                    let bins = if cells.starts_with("Kind") { ["[1, 6.7]", "(6.7, 12.4]"] } else { ["[1, 7.6]", "(7.6, 14.2]"] };
                    assert!(bins.iter().all(|bin| first.contains(&format!(">{bin}</text>"))), "{first}");
                }
                _ => {}
            }
            let mut saved = Vec::new();
            book.save(&calc_host::SavePolicy::default(), &mut saved).unwrap_or_else(|error| panic!("{kind}: {error}"));
            // Bubbles that lie over each other all show (Excel 16.0.20625).
            if kind == "bubble" {
                let document = calc_doc::open(Arc::new(MemorySource::new(saved.clone())), &OpenPolicy::default()).unwrap();
                let part = String::from_utf8(document.package().read_part("xl/charts/dnaChart.xml").unwrap()).unwrap();
                assert_eq!(part.matches("<a:alpha val=\"75000\"/>").count(), series, "{part}");
                assert!(first.contains("fill-opacity=\"0.75\""), "{first}");
            }
            // Excel refuses the whole file when one of these charts has no style or no colors, and shows no title whose
            // look is stated without its text (dc-zjsg.6).
            if plot.starts_with("cx:") {
                let document = calc_doc::open(Arc::new(MemorySource::new(saved.clone())), &OpenPolicy::default()).unwrap();
                let package = document.package();
                let text = |name: &str| String::from_utf8(package.read_part(name).unwrap_or_else(|_| panic!("{kind}: {name}"))).unwrap();
                let links = package.relationships_of(Some("xl/charts/dnaChart.xml")).expect("the chart's relationships");
                for (relationship, part, content, elements) in [
                    ("chartStyle", "xl/charts/dnaStyle.xml", "application/vnd.ms-office.chartstyle+xml", 31),
                    ("chartColorStyle", "xl/charts/dnaColors.xml", "application/vnd.ms-office.chartcolorstyle+xml", 0),
                ] {
                    let kind_of = format!("http://schemas.microsoft.com/office/2011/relationships/{relationship}");
                    assert!(links.items().iter().any(|link| link.kind == kind_of && link.resolved.as_deref() == Some(part)), "{kind}");
                    assert_eq!(package.part(part).and_then(|part| part.content_type()), Some(content), "{kind}");
                    assert_eq!(text(part).matches("<cs:effectRef").count() + text(part).matches("MarkerLayout").count(), elements, "{kind}");
                }
                assert!(text("xl/charts/dnaChart.xml").contains("<a:t>Chart Title</a:t></a:r></a:p></cx:txPr></cx:title>"), "{kind}");
            }
            let mut again = open(saved);
            assert_eq!(picture(&again), first, "{kind}");
            // Both read the cells, not what the file keeps of them.
            let value = at(last.0, last.1);
            for book in [&mut book, &mut again] {
                assert!(book.dispatch(SkinIntent::EnterCell { at: value, text: "7".into() }).accepted());
            }
            let changed = picture(&book);
            assert_ne!(changed, first, "{kind}");
            assert_eq!(picture(&again), changed, "{kind}");
        }
        // Waterfall and the others of 2016 follow their cells when a row comes in above, in the file too.
        let mut book = open(calc_host::blank_package());
        let sheet = book.host().sheets()[0].id();
        let at = |row, column| CellKey::new(sheet, row, column).unwrap();
        for (row, (name, value)) in [("Start", "10"), ("Loss", "-4"), ("Gain", "6")].into_iter().enumerate() {
            for (column, text) in [(1, name), (2, value)] {
                assert!(book.dispatch(SkinIntent::EnterCell { at: at(row as u32 + 1, column), text: text.into() }).accepted());
            }
        }
        let edits = book.prepare_new_chart(GridArea::new(at(1, 1), at(3, 2)).unwrap(), "waterfall", GridArea::new(at(1, 1), at(30, 12)).unwrap(), None).unwrap();
        assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
        let drawn = |book: &HostSession| chart_svg(&book.host().charts(sheet).0[0], 480., 288.);
        let before = drawn(&book);
        let mut saved = Vec::new();
        book.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
        for mut book in [book, open(saved)] {
            let edit = AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, 1, 2).unwrap();
            assert!(book.dispatch(SkinIntent::EditAxis(edit)).accepted());
            assert_eq!(drawn(&book), before);
            let mut saved = Vec::new();
            book.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
            let again = open(saved);
            assert_eq!(drawn(&again), before);
            let formula = again.host().model().definitions().charts(sheet)[0].plots[0].series[0].values.as_ref().unwrap().formula.clone();
            assert_eq!(formula.as_deref(), Some("Sheet1!$B$3:$B$5"));
        }
    }
}
