//! The chart styles (dc-3zb90): what `Chart.ChartStyle`, `ChartColor` and `ClearToMatchStyle` give the parts of a chart.
//! The styles from 201 are read from `chart_styles.txt`, which says for a family of charts and a number what Excel
//! 16.0.20729 wrote for it on 26 December 2026; the older ones, 1 to 48, follow a scheme of six looks by eight colors.
//! A style that states a shadow is drawn without it.
use calc_doc_model::{Chart, ChartAxis, ChartBorder, ChartGradient, ChartLabels, ChartMarker, ChartPaint, ChartPlot, ChartSeries, ChartTextStyle};

/// A line for each style: the family, the number, then the parts as `part=what`. A paint is `fill/line/width/dash`, a
/// text `size/bold/italic/color/font`, a `.` states nothing and a `-` no fill. The color `ph` is that of the series.
const STYLES: &str = include_str!("chart_styles.txt");

/// The style that `Shapes.AddChart2` gives a chart of this type when it is not told one: the first of the family.
pub fn first_style(chart: &Chart) -> Option<u16> {
    let family = family(chart)?;
    STYLES.lines().find_map(|line| line.strip_prefix(family)?.strip_prefix(' ')?.split(' ').next()?.parse().ok())
}

/// The family whose styles a chart has.
fn family(chart: &Chart) -> Option<&'static str> {
    let plot = chart.plots.first()?;
    let stacked = matches!(plot.grouping.as_deref(), Some("stacked" | "percentStacked"));
    Some(match plot.kind.as_str() {
        "barChart" if stacked => "column_stacked",
        "barChart" if plot.bar_direction.as_deref() == Some("bar") => "bar",
        "barChart" => "column",
        "lineChart" if plot.markers => "line_markers",
        "lineChart" => "line",
        "areaChart" | "area3DChart" => "area",
        "pieChart" => "pie",
        "doughnutChart" => "doughnut",
        "scatterChart" => "scatter",
        "radarChart" => "radar",
        "bubbleChart" => "bubble",
        "bar3DChart" => "depth",
        "pie3DChart" => "depth_pie",
        "ofPieChart" => "of_pie",
        "line3DChart" | "surfaceChart" | "surface3DChart" => "other",
        _ => return None,
    })
}

/// What `part=` of a style's line says.
fn part<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split(' ').find_map(|word| word.strip_prefix(name)?.strip_prefix('='))
}

fn stated(text: &str) -> Option<&str> {
    Some(text).filter(|text| !matches!(*text, "." | ""))
}

/// `text` with the color of the series in the place of `ph`.
fn colored(text: &str, own: &str) -> String {
    match text.strip_prefix("ph") {
        Some(modifiers) if modifiers.is_empty() || modifiers.starts_with('+') => format!("{own}{modifiers}"),
        _ => text.to_owned(),
    }
}

fn paint(text: &str, own: &str) -> ChartPaint {
    let mut words = text.split('/');
    let mut next = || words.next().and_then(stated);
    let mut made = ChartPaint::default();
    match next() {
        None => {}
        Some("-") => made.no_fill = true,
        Some(fill) => match fill.strip_prefix("gradient:") {
            Some(gradient) => {
                let (angle, stops) = gradient.split_once('|').unwrap_or(("", gradient));
                let stops: Vec<_> = stops.split('|').filter_map(|stop| {
                    let (at, color) = stop.split_once(':')?;
                    Some((at.parse().ok()?, Some(colored(color, own))))
                }).collect();
                made.fill = stops.first().and_then(|(_, color)| color.clone());
                made.gradient = Some(ChartGradient { stops, angle: angle.parse().ok(), path: angle == "path", ..Default::default() });
            }
            None if fill.starts_with("pattern:") => {
                let mut words = fill["pattern:".len()..].split('|');
                let pattern = words.next().map(str::to_owned);
                let stops: Vec<_> = words.enumerate().map(|(at, color)| (at as u32, Some(colored(color, own)))).collect();
                made.fill = stops.first().and_then(|(_, color)| color.clone());
                made.gradient = Some(ChartGradient { stops, pattern, ..Default::default() });
            }
            None => {
                let color = fill;
                made.alpha = color.split('+').find_map(|part| part.strip_prefix("alpha=")?.parse().ok());
                made.fill = Some(colored(color, own));
            }
        },
    }
    match next() {
        None => {}
        Some("-") => made.no_line = true,
        Some(line) => made.line = Some(colored(line, own)),
    }
    made.width = next().and_then(|width| width.parse().ok());
    made.dash = next().map(str::to_owned);
    made
}

fn text_style(text: &str, own: &str) -> ChartTextStyle {
    let mut words = text.split('/');
    let mut next = || words.next().and_then(stated);
    ChartTextStyle {
        size: next().and_then(|size| size.parse().ok()),
        bold: next().map(|bold| bold == "b"),
        italic: next().map(|italic| italic == "i"),
        color: next().map(|color| colored(color, own)),
        family: next().map(|family| if family == "major" { "+mj-lt".to_owned() } else { family.replace('_', " ") }),
    }
}

/// The titles of axes and the labels that came after the style, in its letters.
pub(crate) fn dress_added(chart: &mut Chart) {
    let Some(line) = Some(chart.looks.style).filter(|style| *style > 48).and_then(|style| line_of(chart, style)) else { return };
    if let Some(title) = part(line, "axisTitle") {
        for axis in chart.axes.iter().filter(|axis| axis.title.is_some()) {
            chart.element_text.entry(format!("axis-title:{}", axis.id)).or_insert_with(|| text_style(title, ""));
        }
    }
    // Gridlines that were added have the line of the first style.
    for axis in &mut chart.axes {
        for (lines, color, token) in [
            (&mut axis.major_gridlines, "D9D9D9", "tx1+lumMod=15000+lumOff=85000"),
            (&mut axis.minor_gridlines, "F2F2F2", "tx1+lumMod=5000+lumOff=95000"),
        ] {
            if let Some(line) = lines.as_mut().and_then(|lines| lines.line.as_mut()).filter(|line| *line == color) {
                *line = token.to_owned();
            }
        }
    }
    if let Some(label) = part(line, "dataLabel") {
        let labels = chart.plots.iter_mut().flat_map(|plot| &mut plot.series).filter_map(|series| series.labels.as_mut());
        for labels in labels.filter(|labels| !labels.deleted && labels.text == ChartTextStyle::default()) {
            labels.text = text_style(label, "");
        }
    }
}

/// The outline a paint says.
pub(crate) fn border(paint: &ChartPaint) -> ChartBorder {
    ChartBorder { none: paint.no_line, color: paint.line.clone(), dash: paint.dash.clone(), width: paint.width }
}

/// The colors of a chart: `meth` and the accents, then the changes of each further round.
#[derive(Clone, Copy)]
enum Palette {
    /// The accents in this order, then again with each of the changes.
    Cycle(&'static [u8]),
    /// One accent, from dark to light; 0 is black.
    Shades(u8, bool),
}

/// `ChartColor`: 10 to 13 are of several colors, 14 to 19 of one from dark to light, 20 of gray, 21 to 26 of one from
/// light to dark. Those of the older styles, 1 to 8, are gray, colorful and one for each accent.
fn palette(colors: u8) -> Palette {
    match colors {
        1 | 20 => Palette::Shades(0, false),
        3..=8 => Palette::Shades(colors - 2, false),
        11 => Palette::Cycle(&[1, 3, 5]),
        12 => Palette::Cycle(&[2, 4, 6]),
        13 => Palette::Cycle(&[6, 5, 4]),
        14..=19 => Palette::Shades(colors - 13, false),
        21..=26 => Palette::Shades(colors - 20, true),
        _ => Palette::Cycle(&[1, 2, 3, 4, 5, 6]),
    }
}

/// The color of the mark at `at` of `count`.
fn color_of(colors: u8, at: usize, count: usize) -> String {
    match palette(colors) {
        Palette::Cycle(accents) => {
            const ROUNDS: [&str; 9] = [
                "", "+lumMod=60000", "+lumMod=80000+lumOff=20000", "+lumMod=80000", "+lumMod=60000+lumOff=40000", "+lumMod=50000",
                "+lumMod=70000+lumOff=30000", "+lumMod=70000", "+lumMod=50000+lumOff=50000",
            ];
            format!("accent{}{}", accents[at % accents.len()], ROUNDS[(at / accents.len()) % ROUNDS.len()])
        }
        Palette::Shades(0, _) => {
            const TINTS: [u32; 7] = [88_500, 55_000, 75_000, 98_500, 30_000, 60_000, 80_000];
            format!("tx1+tint={}", TINTS[at % TINTS.len()])
        }
        Palette::Shades(accent, light_first) => {
            let at = if light_first { count.saturating_sub(1).saturating_sub(at) } else { at };
            let away = count as f64 - 1. - 2. * at as f64;
            let part = (1. - 0.7 * away.abs() / (count as f64 + 1.)) * 100.;
            match away {
                0. => format!("accent{accent}"),
                // The darker half in whole percents below, the lighter one above.
                _ if away > 0. => format!("accent{accent}+shade={}", (part + 1e-9).floor() as u32 * 1000),
                _ => format!("accent{accent}+tint={}", (part - 1e-9).ceil() as u32 * 1000),
            }
        }
    }
}

/// Whether `ChartColor` takes the number.
pub fn is_color(colors: i64) -> bool {
    (1..=26).contains(&colors) && colors != 9
}

/// The style's line for the chart: its own family's, or else the one of the family that counts it.
fn line_of(chart: &Chart, style: u16) -> Option<&'static str> {
    let number = style.to_string();
    let of = |line: &&str| line.split(' ').nth(1) == Some(number.as_str());
    let own = family(chart)?;
    STYLES.lines().filter(of).find(|line| line.split(' ').next() == Some(own)).or_else(|| STYLES.lines().find(of))
}

/// Whether `ChartStyle` takes the number.
pub fn is_style(chart: &Chart, style: i64) -> bool {
    (1..=48).contains(&style) || u16::try_from(style).is_ok_and(|style| line_of(chart, style).is_some())
}

/// The styles that Chart Styles offers for the chart, in their order: those of its family.
pub fn styles_of(chart: &Chart) -> Vec<u16> {
    let Some(own) = family(chart) else { return Vec::new() };
    let of = |family: &'static str| STYLES.lines()
        .filter_map(move |line| line.strip_prefix(family)?.strip_prefix(' ')?.split(' ').next()?.parse().ok());
    // A kind of which only the first style is on record takes the others of the kind that is nearest to it.
    let nearest = match own {
        "line_markers" => "line",
        "bubble" => "scatter",
        "depth" => "column",
        "depth_pie" | "of_pie" => "pie",
        _ => return of(own).collect(),
    };
    of(own).chain(of(nearest).skip(1)).collect()
}

/// The six colors that Change Colors shows of a palette, as red, green and blue.
pub fn shown_colors(host: &crate::HostState, colors: u8) -> [Option<[u8; 3]>; 6] {
    std::array::from_fn(|at| {
        let named = color_of(colors, at, 6);
        let mut parts = named.split('+');
        let base = match parts.next()?.strip_prefix("accent") {
            Some(accent) => host.theme_accent(accent.parse::<usize>().ok()? - 1)?,
            None => host.theme_colours().first()?.clone(),
        };
        let changes: Vec<(String, i64)> = parts.filter_map(|part| part.split_once('=')).filter_map(|(name, value)| Some((name.to_owned(), value.parse().ok()?))).collect();
        let [_, red, green, blue] = crate::shape_colour::modify(u32::from_str_radix(&base, 16).ok()?, &changes).rgb.to_be_bytes();
        Some([red, green, blue])
    })
}

/// The chart in the look of a style, whatever it looked like before.
fn dressed(chart: &Chart, style: u16, colors: u8) -> Chart {
    let mut made = chart.clone();
    (made.looks.style, made.looks.colors) = (style, colors);
    if style <= 48 {
        older(&mut made, style, colors);
    } else if let Some(line) = line_of(chart, style) {
        newer(&mut made, line, colors);
    }
    made
}

/// How many points a series has: as many as were read, or its cells in a chart that was not drawn yet.
fn point_count(values: &calc_doc_model::ChartData) -> usize {
    let cells = |formula: &str| -> Option<usize> {
        let place = |text: &str| -> Option<(usize, usize)> {
            let text = text.replace('$', "").to_ascii_uppercase();
            let (letters, digits) = text.split_at(text.find(|c: char| c.is_ascii_digit())?);
            Some((letters.bytes().fold(0, |sum, letter| sum * 26 + usize::from(letter - b'A') + 1), digits.parse().ok()?))
        };
        let range = formula.rsplit_once('!').map_or(formula, |(_, range)| range);
        let (first, last) = range.split_once(':').unwrap_or((range, range));
        let ((left, top), (right, bottom)) = (place(first)?, place(last)?);
        Some((right.abs_diff(left) + 1) * (bottom.abs_diff(top) + 1))
    };
    if values.cache.is_empty() { values.formula.as_deref().and_then(cells).unwrap_or(0) } else { values.cache.len() }
}

/// Whether the series of a scatter chart shows its points alone. A chart made here says so by saying nothing.
pub(crate) fn bare(series: &ChartSeries, made: bool) -> bool {
    series.line.none || series.paint.no_line
        || made && series.line == ChartBorder::default() && series.paint.line.is_none() && series.paint.width.is_none()
}

/// Sets the colored parts of every series: `look` makes the paint of a mark from its color.
fn series_looks(chart: &mut Chart, colors: u8, look: impl Fn(&str) -> ChartPaint) {
    let count = chart.plots.iter().map(|plot| plot.series.len()).sum::<usize>();
    let mut at = 0;
    for plot in &mut chart.plots {
        let lines = matches!(plot.kind.as_str(), "lineChart" | "scatterChart") || plot.kind == "radarChart" && plot.style.as_deref() != Some("filled");
        let by_point = matches!(plot.kind.as_str(), "pieChart" | "doughnutChart");
        for series in &mut plot.series {
            if by_point {
                let points = series.values.as_ref().map_or(0, point_count);
                let first = look(&color_of(colors, 0, points.max(1)));
                (series.paint, series.fill, series.line) = (ChartPaint { fill: None, gradient: None, no_fill: false, ..first.clone() }, None, border(&first));
                // Slices in the theme's own colors need no record of their own.
                let plain = first.fill.as_deref() == Some("accent1") && first.gradient.is_none() && points <= 6;
                series.points = if plain { Vec::new() } else {
                    (0..points).map(|point| (point as u32, look(&color_of(colors, point, points)))).collect()
                };
                continue;
            }
            let own = look(&color_of(colors, at, count));
            series.line = border(&own);
            series.fill = if lines || own.gradient.is_some() { None } else { own.fill.clone() };
            series.paint = own;
            series.points.clear();
            at += 1;
        }
    }
}

fn newer(chart: &mut Chart, line: &str, colors: u8) {
    let says = |name: &str| part(line, name);
    let area = paint(says("area").unwrap_or("."), "");
    (chart.area_fill, chart.area_border, chart.area_paint) = (area.fill.clone().filter(|_| area.gradient.is_none()), border(&area), area);
    let plot = paint(says("plot").unwrap_or("."), "");
    (chart.plot_fill, chart.plot_border, chart.plot_paint) = (plot.fill.clone().filter(|_| plot.gradient.is_none()), border(&plot), plot);
    chart.text_style = text_style(says("text").unwrap_or("."), "");
    match says("title") {
        None | Some("none") => {}
        Some(title) => {
            chart.element_text.insert("title".into(), text_style(title, ""));
        }
    }
    chart.element_paint.remove("title");
    if let Some((place, text)) = says("legend").and_then(|legend| legend.split_once(';')) {
        if chart.legend.is_some() {
            chart.legend = Some(place.to_owned());
        }
        chart.element_text.insert("legend".into(), text_style(text, ""));
        chart.element_paint.remove("legend");
    }
    if says("legend") == Some("none") {
        chart.legend = None;
    }
    let mut texts = Vec::new();
    for axis in &mut chart.axes {
        let across = matches!(axis.position.as_deref(), Some("b" | "t")) == (chart.plots.first().is_none_or(|plot| plot.bar_direction.as_deref() != Some("bar")));
        let Some(look) = says(if across { "x" } else { "y" }) else { continue };
        if look == "off" {
            axis.deleted = true;
            continue;
        }
        axis.deleted = false;
        let mut words = look.split(';');
        texts.push((format!("axis:{}", axis.id), text_style(words.next().unwrap_or("."), "")));
        axis_line(axis, paint(words.next().unwrap_or("."), ""));
        for word in words {
            match word.split_once('=') {
                Some(("major", grid)) => {
                    axis.major_gridlines = (grid != "none").then(|| paint(grid, ""));
                    axis.major_gridline_color = axis.major_gridlines.as_ref().and_then(|grid| grid.line.clone());
                }
                Some(("minor", grid)) => axis.minor_gridlines = (grid != "none").then(|| paint(grid, "")),
                Some(("ticks", ticks)) => {
                    let (major, minor) = ticks.split_once(',').unwrap_or((ticks, "none"));
                    (axis.major_tick, axis.minor_tick) = (Some(major.to_owned()), Some(minor.to_owned()));
                }
                _ => {}
            }
        }
    }
    chart.element_text.extend(texts);
    let series = says("series").unwrap_or(".").to_owned();
    let made = chart.made;
    let held: Vec<(bool, bool)> = chart.plots.iter().flat_map(|plot| plot.series.iter().map(move |series| {
        let scatter = plot.kind == "scatterChart";
        (scatter && !bare(series, made), scatter && series.marker.as_ref().is_some_and(|marker| marker.symbol.as_deref() == Some("none")))
    })).collect();
    series_looks(chart, colors, |own| paint(&series, own));
    let count = chart.plots.iter().map(|plot| plot.series.len()).sum::<usize>();
    let mut at = 0;
    for plot in &mut chart.plots {
        plot_layout(plot, &says);
        for series in &mut plot.series {
            let own = color_of(colors, at, count);
            let (lined, unmarked) = held.get(at).copied().unwrap_or_default();
            at += 1;
            if lined {
                // The styles say how the points look; lines between them are a point and a half wide.
                series.paint = ChartPaint { line: Some(own.clone()), width: Some(19_050), ..Default::default() };
                series.line = border(&series.paint);
            }
            if let Some(marker) = says("marker").filter(|_| plot.kind != "barChart") {
                let mut words = marker.split(';');
                series.marker = Some(ChartMarker {
                    symbol: words.next().map(str::to_owned),
                    size: words.next().and_then(|size| size.parse().ok()),
                    paint: paint(words.next().unwrap_or("."), &own),
                });
                if unmarked {
                    series.marker = Some(ChartMarker { symbol: Some("none".into()), ..Default::default() });
                }
            }
            series.labels = says("labels").map(|labels| {
                let mut words = labels.split(';');
                let place = words.next().and_then(stated).map(str::to_owned);
                let shown = words.next().unwrap_or("v").to_owned();
                ChartLabels {
                    value: shown.contains('v'), category: shown.contains('c'), series: shown.contains('s'), percent: shown.contains('p'),
                    position: place, leaders: true, text: text_style(words.next().unwrap_or("."), &own), ..Default::default()
                }
            });
        }
    }
}

fn axis_line(axis: &mut ChartAxis, line: ChartPaint) {
    axis.line_hidden = line.no_line;
    axis.line_color = line.line.clone();
    axis.paint = line;
}

fn plot_layout<'a>(plot: &mut ChartPlot, says: &impl Fn(&str) -> Option<&'a str>) {
    let number = |name: &str| says(name).and_then(|value| value.parse::<i32>().ok());
    match plot.kind.as_str() {
        "barChart" => {
            plot.bar_gap = number("gapWidth").and_then(|gap| u32::try_from(gap).ok()).unwrap_or(150);
            plot.bar_overlap = number("overlap").unwrap_or(0);
        }
        "doughnutChart" => plot.hole = number("holeSize").and_then(|hole| u8::try_from(hole).ok()).unwrap_or(plot.hole),
        "lineChart" | "areaChart" => {
            let lines = |name: &str| says(name).map(|look| paint(look, ""));
            (plot.drop_lines, plot.drop_paint) = lines("dropLines").map_or_else(Default::default, |look| (true, look));
            if plot.kind == "lineChart" {
                (plot.high_low_lines, plot.high_low_paint) = lines("hiLowLines").map_or_else(Default::default, |look| (true, look));
            }
        }
        _ => {}
    }
}

/// The gradients of the two looks with a light from above.
const SOFT: &str = "gradient:5400000|0:ph+satMod=103000+lumMod=102000+tint=94000|50000:ph+satMod=110000+lumMod=100000+shade=100000|100000:ph+lumMod=99000+satMod=120000+shade=78000";

/// One of the styles 1 to 48: six rows of eight, whose columns are the colors.
fn older(chart: &mut Chart, style: u16, colors: u8) {
    let row = (style.max(1) - 1) / 8;
    let accent = match palette(colors) {
        Palette::Shades(accent, _) => accent,
        Palette::Cycle(_) => 0,
    };
    let dark = row == 5;
    let ink = if dark { "bg1" } else { "tx1" };
    let edge = |color: &str| ChartPaint { line: Some(color.to_owned()), width: Some(12_700), ..Default::default() };
    let gray = "tx1+tint=75000";
    let area = ChartPaint { fill: Some(if dark { "tx1" } else { "bg1" }.into()), no_line: dark, ..if dark { ChartPaint::default() } else { edge(gray) } };
    (chart.area_fill, chart.area_border, chart.area_paint) = (area.fill.clone(), border(&area), area);
    let round = chart.plots.iter().all(|plot| matches!(plot.kind.as_str(), "pieChart" | "doughnutChart"));
    let plot = match row {
        _ if round => ChartPaint { no_fill: true, ..Default::default() },
        4 => ChartPaint { fill: Some("tx1+tint=20000".into()), ..Default::default() },
        5 => ChartPaint { fill: Some("tx1+tint=95000".into()), ..Default::default() },
        _ => ChartPaint { fill: Some("bg1".into()), ..Default::default() },
    };
    (chart.plot_fill, chart.plot_border, chart.plot_paint) = (plot.fill.clone(), ChartBorder::default(), plot);
    let text = |size: u32, bold: bool| ChartTextStyle { size: Some(size), bold: Some(bold), color: Some(ink.into()), ..Default::default() };
    chart.text_style = text(1000, false);
    chart.element_text.insert("title".into(), text(1800, true));
    chart.element_text.insert("legend".into(), text(1000, false));
    for axis in &mut chart.axes {
        chart.element_text.insert(format!("axis:{}", axis.id), text(1000, false));
        axis_line(axis, edge(gray));
        if let Some(grid) = &mut axis.major_gridlines {
            *grid = edge(gray);
            axis.major_gridline_color = Some(gray.into());
        }
        if let Some(grid) = &mut axis.minor_gridlines {
            *grid = edge("tx1+tint=50000");
        }
    }
    let lines: Vec<bool> = chart.plots.iter().map(|plot| matches!(plot.kind.as_str(), "lineChart" | "scatterChart" | "radarChart")).collect();
    let all_lines = !lines.is_empty() && lines.iter().all(|line| *line);
    let bare = chart.plots.iter().any(|plot| plot.kind == "scatterChart" && plot.series.iter().any(|series| bare(series, chart.made)));
    series_looks(chart, colors, |own| {
        if all_lines {
            let width = [3, 5, 5, 7, 5, 5][usize::from(row.min(5))] * 12_700;
            return if bare { ChartPaint { no_line: true, ..Default::default() } } else {
                ChartPaint { line: Some(own.to_owned()), width: Some(width), ..Default::default() }
            };
        }
        match row {
            0 => ChartPaint { fill: Some(own.to_owned()), ..Default::default() },
            1 => ChartPaint { fill: Some(own.to_owned()), ..edge("bg1") },
            4 => ChartPaint {
                fill: Some(own.to_owned()),
                ..edge(&match accent { 0 if colors == 1 => "tx1+tint=95000".to_owned(), 0 => format!("{own}+shade=50000"), accent => format!("accent{accent}+shade=50000") })
            },
            _ => paint(SOFT, own),
        }
    });
    for plot in &mut chart.plots {
        let marked = plot.markers || plot.kind == "scatterChart";
        for series in plot.series.iter_mut().filter(|_| marked) {
            if series.marker.as_ref().is_none_or(|marker| marker.symbol.as_deref() != Some("none")) {
                series.marker = Some(ChartMarker { size: Some(9), ..Default::default() });
            }
        }
    }
}

/// A part of a chart after the change: one that someone gave a look of its own keeps it.
fn follow<T: Clone + PartialEq + Default>(now: &mut T, before: &T, after: &T) {
    if *now == *before || *now == T::default() {
        now.clone_from(after);
    }
}

fn follow_text(now: &mut ChartTextStyle, before: &ChartTextStyle, after: &ChartTextStyle) {
    follow(&mut now.size, &before.size, &after.size);
    follow(&mut now.bold, &before.bold, &after.bold);
    follow(&mut now.italic, &before.italic, &after.italic);
    follow(&mut now.color, &before.color, &after.color);
    follow(&mut now.family, &before.family, &after.family);
}

/// The colors a chart begins with in a style.
fn own_colors(style: u16) -> u8 {
    if style <= 48 { ((style.max(1) - 1) % 8 + 1) as u8 } else { 10 }
}

/// `ChartStyle` and `ChartColor` of a chart: the numbers it says, or those of a chart that says none.
pub fn style_of(chart: &Chart) -> (u16, u8) {
    let style = match chart.looks.style {
        // Excel's window makes a chart in the first style of its kind.
        0 if crate::chart::page_look(chart) => styles_of(chart).first().copied().unwrap_or(2),
        0 => 2,
        style => style,
    };
    (style, if chart.looks.colors == 0 { own_colors(style) } else { chart.looks.colors })
}

/// The chart as its style alone makes it.
pub(crate) fn plain(chart: &Chart) -> Chart {
    if crate::chart::page_look(chart) {
        return crate::chart::as_made(chart);
    }
    let (style, colors) = style_of(chart);
    dressed(chart, style, colors)
}

/// Gives the chart a style or colors. What someone set by hand stays, but for the arrangement: which gridlines and
/// labels there are, where the legend stands, and the space between the bars.
pub fn restyle(chart: &mut Chart, style: Option<u16>, colors: Option<u8>) {
    if style.is_none() && crate::chart::page_look(chart) {
        restyle(chart, Some(style_of(chart).0), None);
    }
    let (old_style, old_colors) = style_of(chart);
    let new_style = style.unwrap_or(old_style);
    // Another style keeps the chart's colors within the newer ones.
    let kept = if (old_style <= 48) == (new_style <= 48) && new_style > 48 { old_colors } else { own_colors(new_style) };
    let new_colors = colors.unwrap_or(kept);
    let (before, after) = (plain(chart), dressed(chart, new_style, new_colors));
    let held = std::mem::replace(chart, after.clone());
    if style.is_none() {
        // New colors change the colors of the series alone.
        let looks = chart.looks;
        let plots = std::mem::take(&mut chart.plots);
        *chart = held.clone();
        chart.looks = looks;
        for (own, new) in chart.plots.iter_mut().flat_map(|plot| &mut plot.series).zip(plots.into_iter().flat_map(|plot| plot.series)) {
            (own.fill, own.line, own.paint, own.points) = (new.fill, new.line, new.paint, new.points);
            if let (Some(own), Some(new)) = (&mut own.marker, new.marker) {
                own.paint = new.paint;
            }
        }
    }
    let area = (held.area_fill.clone(), held.area_paint.fill.clone(), held.area_paint.gradient.clone());
    let was = (before.area_fill.clone(), before.area_paint.fill.clone(), before.area_paint.gradient.clone());
    if area != was && area.0.is_some() {
        chart.area_fill = held.area_fill.clone();
        (chart.area_paint.fill, chart.area_paint.gradient, chart.area_paint.no_fill) = (held.area_paint.fill.clone(), held.area_paint.gradient.clone(), held.area_paint.no_fill);
    }
    let plot = held.plot_fill.clone();
    if plot != before.plot_fill && plot.is_some() {
        chart.plot_fill = plot;
        (chart.plot_paint.fill, chart.plot_paint.gradient, chart.plot_paint.no_fill) = (held.plot_paint.fill.clone(), held.plot_paint.gradient.clone(), held.plot_paint.no_fill);
    }
    let keep = |now: &mut ChartBorder, held: &ChartBorder, before: &ChartBorder| {
        let after = now.clone();
        now.clone_from(held);
        follow(now, before, &after);
    };
    keep(&mut chart.area_border, &held.area_border, &before.area_border);
    keep(&mut chart.plot_border, &held.plot_border, &before.plot_border);
    let nothing = ChartTextStyle::default();
    for (part, own) in &held.element_text {
        let after = chart.element_text.get(part).cloned().unwrap_or_default();
        let mut own = own.clone();
        follow_text(&mut own, before.element_text.get(part).unwrap_or(&nothing), &after);
        chart.element_text.insert(part.clone(), own);
    }
    for (now, held, before) in chart.axes.iter_mut().zip(&held.axes).zip(&before.axes).map(|((now, held), before)| (now, held, before)) {
        if held.paint != before.paint && held.paint != ChartPaint::default() || held.line_color != before.line_color && held.line_color.is_some() {
            (now.paint, now.line_color, now.line_hidden) = (held.paint.clone(), held.line_color.clone(), held.line_hidden);
        }
        let own = |held: &Option<ChartPaint>, before: &Option<ChartPaint>| held.as_ref().filter(|held| **held != ChartPaint::default() && Some(*held) != before.as_ref()).cloned();
        if let (Some(now_line), Some(line)) = (&mut now.major_gridlines, own(&held.major_gridlines, &before.major_gridlines)) {
            *now_line = line;
            now.major_gridline_color.clone_from(&held.major_gridline_color);
        }
        if let (Some(now), Some(line)) = (&mut now.minor_gridlines, own(&held.minor_gridlines, &before.minor_gridlines)) {
            *now = line;
        }
    }
    let of = |chart: &Chart| chart.plots.iter().flat_map(|plot| plot.series.clone()).collect::<Vec<_>>();
    let (held, before) = (of(&held), of(&before));
    for ((now, held), before) in chart.plots.iter_mut().flat_map(|plot| &mut plot.series).zip(&held).zip(&before) {
        keep_series(now, held, before);
    }
}

/// The look someone gave the series, in the place of the style's.
fn keep_series(now: &mut ChartSeries, held: &ChartSeries, before: &ChartSeries) {
    if held.fill != before.fill && held.fill.is_some() {
        now.fill.clone_from(&held.fill);
        (now.paint.fill, now.paint.gradient, now.paint.no_fill, now.paint.alpha) = (held.paint.fill.clone(), held.paint.gradient.clone(), held.paint.no_fill, held.paint.alpha);
    }
    if held.line != before.line && held.line != ChartBorder::default() {
        now.line.clone_from(&held.line);
        (now.paint.line, now.paint.no_line, now.paint.width, now.paint.dash) = (held.paint.line.clone(), held.paint.no_line, held.paint.width, held.paint.dash.clone());
    }
    if held.points != before.points && !held.points.is_empty() {
        now.points.clone_from(&held.points);
    }
    // The labels someone asked for stay where the style has none.
    if now.labels.is_none() {
        now.labels.clone_from(&held.labels);
    }
}

/// The chart without the fills and lines of the parts that no style says anything about.
fn unpainted(chart: &Chart) -> Chart {
    let mut own = chart.clone();
    own.element_paint.clear();
    for plot in &mut own.plots {
        for paint in [&mut plot.series_lines_paint, &mut plot.drop_paint, &mut plot.high_low_paint, &mut plot.up_paint, &mut plot.down_paint] {
            *paint = ChartPaint::default();
        }
        for series in &mut plot.series {
            series.labels.iter_mut().for_each(|labels| labels.paint = ChartPaint::default());
            series.error_bars.iter_mut().for_each(|bars| bars.paint = ChartPaint::default());
            series.trendlines.iter_mut().for_each(|line| line.paint = ChartPaint::default());
        }
    }
    own
}

/// The chart as it would look without a fill or a line of its own anywhere.
pub(crate) fn matching(chart: &Chart) -> Chart {
    plain(&unpainted(chart))
}


/// `ClearToMatchStyle`: every part looks as the style says again. The arrangement stays.
pub fn clear(chart: &mut Chart) {
    let held = std::mem::replace(chart, matching(chart));
    chart.legend = held.legend;
    for (now, held) in chart.axes.iter_mut().zip(&held.axes) {
        now.deleted = held.deleted;
        (now.major_tick, now.minor_tick) = (held.major_tick.clone(), held.minor_tick.clone());
        for (now, held) in [(&mut now.major_gridlines, &held.major_gridlines), (&mut now.minor_gridlines, &held.minor_gridlines)] {
            match held {
                None => *now = None,
                Some(_) => {
                    now.get_or_insert_default();
                }
            }
        }
    }
    for (now, held) in chart.plots.iter_mut().zip(held.plots) {
        (now.bar_gap, now.bar_overlap, now.hole) = (held.bar_gap, held.bar_overlap, held.hole);
        (now.drop_lines, now.high_low_lines) = (held.drop_lines, held.high_low_lines);
        for (now, held) in now.series.iter_mut().zip(held.series) {
            now.labels = held.labels.map(|labels| ChartLabels {
                text: now.labels.as_ref().map(|own| own.text.clone()).unwrap_or_default(),
                paint: Default::default(),
                ..labels
            });
        }
    }
}

/// `Series.ClearFormats`: the series at this place in the plots looks as the style says.
pub fn clear_series(chart: &mut Chart, place: usize) {
    let plain = plain(chart);
    let Some(own) = plain.plots.into_iter().flat_map(|plot| plot.series).nth(place) else { return };
    if let Some(series) = chart.plots.iter_mut().flat_map(|plot| &mut plot.series).nth(place) {
        (series.fill, series.line, series.paint, series.points, series.marker) = (own.fill, own.line, own.paint, own.points, own.marker);
    }
}
