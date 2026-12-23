//! A sparkline as an image in its cell (dc-zjsg.7), as Excel 16 draws it in cells of 64 by 20 px at 100% and 200%
//! (Windows run of 2026-11-20): 4 px above and below; columns 2 px in from the cell's sides and 72% of their slot; a
//! line's first and last points about 7 px in; markers diamonds; the axis a solid line over the bars. Assumed: the
//! marker's size (1.5 line widths, at least 2 px, to its corners), and that columns of one sign stand on zero.

use calc_skin::{EmptyPoints, Sparkline, SparklineKind};
use std::fmt::Write as _;

/// Above and below every sparkline; beside columns; beside a line's end points (px at 100%).
const PAD_Y: f64 = 4.0;
const PAD_COLUMNS: f64 = 2.0;
const PAD_LINE: f64 = 7.0;

fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

/// The sparkline as a background image for its cell.
pub(crate) fn image(s: &Sparkline, size: (f64, f64), zoom: f64, ink: &dyn Fn([u8; 3]) -> String) -> Option<String> {
    let svg = svg(s, size, zoom, ink);
    (!svg.is_empty()).then(|| format!("url(\"data:image/svg+xml,{}\")",
        svg.replace('#', "%23").replace('<', "%3C").replace('>', "%3E")))
}

/// The SVG of `s` in a cell `w` by `h` pixels at `zoom`; empty when it has no values to draw.
fn svg(s: &Sparkline, (w, h): (f64, f64), zoom: f64, ink: &dyn Fn([u8; 3]) -> String) -> String {
    let weight = s.weight * 96. / 72.;
    let mut values: Vec<Option<f64>> = s.values.clone();
    // On a date axis a point stands at its date; one without a date is not drawn.
    let mut positions: Vec<Option<f64>> = if s.positions.is_empty() { Vec::new() } else { s.positions.clone() };
    if !positions.is_empty() {
        positions.resize(values.len(), None);
        for (v, p) in values.iter_mut().zip(&positions) {
            if p.is_none() {
                *v = None;
            }
        }
    }
    if s.right_to_left {
        values.reverse();
        positions.reverse();
        positions.iter_mut().flatten().for_each(|p| *p = 1.0 - *p);
    }
    if s.empty == EmptyPoints::Zero {
        values.iter_mut().enumerate().filter(|(i, v)| v.is_none() && positions.get(*i).is_none_or(Option::is_some))
            .for_each(|(_, v)| *v = Some(0.0));
    }
    let n = values.len();
    if n == 0 || values.iter().all(Option::is_none) {
        return String::new();
    }
    let pad = if s.kind == SparklineKind::Line { PAD_LINE } else { PAD_COLUMNS } * zoom;
    let pad_y = PAD_Y * zoom;
    let (x0, x1, y0, y1) = (pad.min(w / 2.0), (w - pad).max(w / 2.0), pad_y.min(h / 2.0), (h - pad_y).max(h / 2.0));
    let (lo, hi) = (s.min, s.max);
    let y_of = |v: f64| if hi > lo { y1 - (v - lo) / (hi - lo) * (y1 - y0) } else { (y0 + y1) / 2.0 };
    let present: Vec<(usize, f64)> = values.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))).collect();
    let high = present.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let low = present.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let (first, last) = (present.first().map(|p| p.0), present.last().map(|p| p.0));
    // The color of point `i` with value `v`: high and low first, then first and last, then negative.
    let special = |i: usize, v: f64| -> Option<[u8; 3]> {
        (v == high).then_some(s.high).flatten()
            .or_else(|| (v == low).then_some(s.low).flatten())
            .or_else(|| (Some(i) == first).then_some(s.first).flatten())
            .or_else(|| (Some(i) == last).then_some(s.last).flatten())
            .or_else(|| (v < 0.0).then_some(s.negative).flatten())
    };
    let mut out = format!("<svg xmlns='http://www.w3.org/2000/svg' width='{}' height='{}'>", number(w), number(h));
    // The axis, drawn last over the marks as a crisp line of whole pixels, from the cell's padding to its padding.
    let mut axis = String::new();
    let axis_at = |out: &mut String, y: f64| {
        if let Some(color) = s.axis.map(ink) {
            let width = zoom.round().max(1.0);
            let y = if width as i64 % 2 == 1 { y.floor() + 0.5 } else { y.round() };
            let _ = write!(out, "<path d='M{} {}H{}' stroke='{color}' stroke-width='{}'/>", number(x0.min(PAD_COLUMNS * zoom)), number(y), number(x1.max(w - PAD_COLUMNS * zoom)), number(width));
        }
    };
    match s.kind {
        SparklineKind::Column | SparklineKind::WinLoss => {
            let slot = (x1 - x0) / n as f64;
            let bar = slot * 0.72;
            let (base, top, bottom) = if s.kind == SparklineKind::WinLoss {
                let mid = (y0 + y1) / 2.0;
                (mid, y0, y1)
            } else {
                (y_of(if lo <= 0.0 && hi >= 0.0 { 0.0 } else if lo > 0.0 { lo.min(0.0) } else { hi }), y0, y1)
            };
            let base = base.clamp(top, bottom);
            if s.kind == SparklineKind::WinLoss || lo < 0.0 && hi > 0.0 {
                axis_at(&mut axis, base);
            }
            for &(i, v) in &present {
                let x = match positions.get(i).copied().flatten() {
                    // By date: the slot's middle across the cell less a slot.
                    Some(p) => x0 + slot / 2.0 + (x1 - x0 - slot) * p - bar / 2.0,
                    None => x0 + slot * i as f64 + (slot - bar) / 2.0,
                };
                let y = if s.kind == SparklineKind::WinLoss {
                    if v > 0.0 { top } else if v < 0.0 { bottom } else { continue }
                } else {
                    y_of(v).clamp(top, bottom)
                };
                let color = special(i, v).unwrap_or(s.series);
                let color = ink(color);
                let (from, to) = if y < base { (y, base) } else { (base, y) };
                let _ = write!(
                    out,
                    "<rect x='{}' y='{}' width='{}' height='{}' fill='{color}'/>",
                    number(x),
                    number(from),
                    number(bar),
                    number((to - from).max(zoom.min(1.0)))
                );
            }
        }
        SparklineKind::Line => {
            let x_of = |i: usize| match positions.get(i).copied().flatten() {
                Some(p) => x0 + (x1 - x0) * p,
                None if n > 1 => x0 + (x1 - x0) * i as f64 / (n - 1) as f64,
                None => (x0 + x1) / 2.0,
            };
            if s.axis.is_some() && lo < 0.0 && hi > 0.0 {
                axis_at(&mut axis, y_of(0.0));
            }
            let mut d = String::new();
            let mut pen = false;
            for (i, v) in values.iter().enumerate() {
                match v {
                    Some(v) => {
                        let _ = write!(d, "{}{} {}", if pen { "L" } else { "M" }, number(x_of(i)), number(y_of(*v)));
                        pen = true;
                    }
                    // A gap lifts the pen; `span` joins the points either side.
                    None if s.empty != EmptyPoints::Span => pen = false,
                    None => {}
                }
            }
            // Excel (dw3 Windows item 3): snaps line weights >= 0.75 pt to whole pixels (round-half-up, min 1 px);
            // thinner weights (< 1 px at 100%) draw as a 1 px hairline scaling with zoom.
            let stroke_width = if weight < 1.0 {
                zoom.max(1.0)
            } else {
                (weight * zoom).round().max(1.0)
            };
            let _ = write!(
                out,
                "<path d='{d}' fill='none' stroke='{}' stroke-width='{}' stroke-linejoin='round' stroke-linecap='round'/>",
                ink(s.series),
                number(stroke_width)
            );
            let radius = (weight * 1.5).max(2.0) * zoom;
            for &(i, v) in &present {
                let color = special(i, v).or(s.markers);
                if let Some(color) = color.map(ink) {
                    // A diamond, as Excel draws a sparkline's marker.
                    let (x, y) = (x_of(i), y_of(v));
                    let _ = write!(
                        out,
                        "<path d='M{} {}L{} {}L{} {}L{} {}Z' fill='{color}'/>",
                        number(x), number(y - radius), number(x + radius), number(y), number(x), number(y + radius), number(x - radius), number(y)
                    );
                }
            }
        }
    }
    out.push_str(&axis);
    out.push_str("</svg>");
    out
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn line(values: &[Option<f64>]) -> Sparkline {
        Sparkline {
            kind: SparklineKind::Line,
            values: values.to_vec(),
            positions: Vec::new(),
            min: 0.0,
            max: 4.0,
            empty: EmptyPoints::Gap,
            weight: 0.75,
            right_to_left: false,
            series: [0x37, 0x60, 0x92],
            axis: None,
            markers: None,
            negative: None,
            first: None,
            last: None,
            high: None,
            low: None,
            lowest: Default::default(),
            highest: Default::default(),
            hidden_data: false,
        }
    }

    fn sparkline_svg(s: &Sparkline, w: f64, h: f64, zoom: f64) -> String {
        svg(s, (w, h), zoom, &|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"))
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_7__a_line_spans_the_cell_and_a_gap_lifts_the_pen() {
        // A 64 by 20 cell: x from 7 to 57, y from 16 (the minimum) to 4 (the maximum), as Excel insets a line.
        let svg = sparkline_svg(&line(&[Some(0.0), Some(4.0), None, Some(2.0)]), 64.0, 20.0, 1.0);
        assert!(svg.contains("d='M7 16L23.67 4M57 10'"), "{svg}");
        let mut span = line(&[Some(0.0), Some(4.0), None, Some(2.0)]);
        span.empty = EmptyPoints::Span;
        assert!(sparkline_svg(&span, 64.0, 20.0, 1.0).contains("d='M7 16L23.67 4L57 10'"));
        let mut zero = span.clone();
        zero.empty = EmptyPoints::Zero;
        assert!(sparkline_svg(&zero, 64.0, 20.0, 1.0).contains("L40.33 16L57 10"));
        assert_eq!(sparkline_svg(&line(&[None, None]), 64.0, 20.0, 1.0), "");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_7__markers_columns_and_win_loss() {
        let mut s = line(&[Some(1.0), Some(4.0), Some(0.0)]);
        s.markers = Some([0x00, 0x00, 0x00]);
        s.high = Some([0x00, 0xB0, 0x50]);
        let svg = sparkline_svg(&s, 64.0, 20.0, 1.0);
        assert_eq!(svg.matches("Z'").count(), 3);
        // The high point a diamond of 2 px to its corners at x 32, y 4.
        assert!(svg.contains("d='M32 2L34 4L32 6L30 4Z' fill='#00B050'"), "{svg}");
        let mut col = line(&[Some(-2.0), Some(4.0)]);
        col.kind = SparklineKind::Column;
        col.min = -2.0;
        col.negative = Some([0xC0, 0x00, 0x00]);
        col.axis = Some([0x00, 0x00, 0x00]);
        let svg = sparkline_svg(&col, 64.0, 20.0, 1.0);
        assert_eq!(svg.matches("<rect").count(), 2);
        assert!(svg.contains("fill='#C00000'") && svg.contains("<path d='M2 "), "{svg}");
        let mut wl = line(&[Some(3.0), Some(-1.0), Some(0.0)]);
        wl.kind = SparklineKind::WinLoss;
        let svg = sparkline_svg(&wl, 64.0, 20.0, 1.0);
        // A gain fills the upper half, a loss the lower, nothing for zero: 6 px each, 72% of a 20 px slot wide.
        assert!(svg.contains("y='4' width='14.4' height='6'") && svg.contains("y='10' width='14.4' height='6'"), "{svg}");
        assert_eq!(svg.matches("<rect").count(), 2);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_7__on_a_date_axis_points_stand_at_their_dates() {
        // Dates 0, 1 and 4 of 0..4: x at 7, 19.5 and 57 across a 64 px cell (7 px each side).
        let mut s = line(&[Some(0.0), Some(4.0), Some(2.0)]);
        s.positions = vec![Some(0.0), Some(0.25), Some(1.0)];
        assert!(sparkline_svg(&s, 64.0, 20.0, 1.0).contains("d='M7 16L19.5 4L57 10'"));
        // A point without a date is not drawn.
        s.positions = vec![Some(0.0), None, Some(1.0)];
        s.empty = EmptyPoints::Gap;
        assert!(sparkline_svg(&s, 64.0, 20.0, 1.0).contains("d='M7 16M57 10'"));
    }

    /// dc-zjsg.7 (dw4): Excel-measured sparkline line weights across zooms (dw3 Windows item 3):
    /// round-half-up to whole pixels (min 1 px), with <0.75 pt as a 1 px hairline scaling with zoom.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dw4_dc_zjsg_7__line_weight_snaps_to_excel_pixels_at_each_zoom() {
        for (pt, expected) in [
            (0.5, [(1.0, "1"), (1.5, "1.5"), (2.0, "2")]),
            (0.75, [(1.0, "1"), (1.5, "2"), (2.0, "2")]),
            (1.0, [(1.0, "1"), (1.5, "2"), (2.0, "3")]),
            (2.25, [(1.0, "3"), (1.5, "5"), (2.0, "6")]),
            (4.5, [(1.0, "6"), (1.5, "9"), (2.0, "12")]),
        ] {
            let mut s = line(&[Some(1.0), Some(3.0)]);
            s.weight = pt;
            for (zoom, want) in expected {
                let svg = sparkline_svg(&s, 64.0 * zoom, 20.0 * zoom, zoom);
                let needle = format!("stroke-width='{want}'");
                assert!(svg.contains(&needle), "pt={pt} zoom={zoom}: expected {needle} in {svg}");
            }
        }
    }
}
