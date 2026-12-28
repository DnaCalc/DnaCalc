//! What a conditional-format rule gives a value (dc-6yw), the part of the evaluation that needs no
//! workbook: the look types, the colour arithmetic, the statistics a rule reads over its range and
//! the aggregate rules (colour scale, data bar, icon set, top and bottom, above and below average,
//! duplicate and unique values).
//!
//! calc-host applies these to a sheet's cells through the engine's detached formulas, DNA Calc's
//! grid painting them; DNA OneCalc applies the same functions to the cells of a formula's result.
//! Moved out of calc-host's `conditional` module so that OneCalc, which depends on neither
//! calc-host nor calc-engine, runs the code DNA Calc runs. Rules that hold a formula (a `cellIs`
//! comparison, text, blank, error and date rules, `expression`) are tested by the caller with its
//! own evaluator; [`condition_formula`] gives the formula text calc-host writes for a `cellIs` rule.
//!
//! Colours: an `rgb` colour as it is; a theme colour from the workbook's theme with its tint
//! applied as Windows' HLS arithmetic does (luminance in 0 to 240, measured on Excel 16.0.20430:
//! accent1 156082 at tint 0.6 shows as 83CCEB); an indexed colour by its index, for the caller's
//! palette ([`LookColor::Indexed`]).

use crate::{BarAxis, ConditionalRule, DataBar, Threshold};
use calc_doc_model::{DifferentialFormat, StyleColor};
use calc_doc_model::value::{CalcValue, CoreRef};
use std::collections::BTreeMap;

/// A colour of a look: `#rrggbb`, or an index into the workbook's palette (`indexed`), which the
/// caller resolves with the palette it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookColor {
    /// Color stored as RGB or ARGB text.
    Rgb(String),
    /// Index into the workbook's color palette.
    Indexed(u32),
}

/// A data bar in a cell: how much of the cell's width it fills (0 to 1), its colour, whether it
/// is a gradient, and whether the cell's value is shown beside it; for a bar with an axis, where
/// zero stands.
#[derive(Clone, Debug, PartialEq)]
pub struct BarLook {
    /// Fraction of the cell width occupied by the bar.
    pub fraction: f64,
    /// Resolved bar color, if available.
    pub color: Option<LookColor>,
    /// Whether to draw a gradient.
    pub gradient: bool,
    /// Whether to show the cell value alongside the bar.
    pub show_value: bool,
    /// Where zero stands in the cell's width (0 to 1), for a bar that starts at an axis.
    pub axis: Option<f64>,
    /// The axis line's color.
    pub axis_color: Option<LookColor>,
    /// Whether the bar runs from the axis towards the lower values.
    pub negative: bool,
    /// The line around the bar.
    pub border: Option<LookColor>,
    /// Whether the bar runs from right to left.
    pub right_to_left: bool,
}

/// Whether the numbers `lo` and `hi` lie further apart than the largest number. Halved, the same shares hold.
fn too_far_apart(lo: f64, hi: f64) -> bool {
    lo.is_finite() && hi.is_finite() && !(hi - lo).is_finite()
}

/// How much of the cell `value`'s bar fills, and where its axis stands, between the bounds `lo` and `hi`.
/// Measured in Excel 16.0.20625 (dc-971p.74): with an axis the longest bar on each side has the same scale.
fn bar_extent(bar: &DataBar, value: f64, (lo, hi): (f64, f64)) -> (f64, Option<f64>) {
    if too_far_apart(lo, hi) {
        return bar_extent(bar, value / 2.0, (lo / 2.0, hi / 2.0));
    }
    let (min, max) = (
        f64::from(bar.min_length) / 100.0,
        f64::from(bar.max_length) / 100.0,
    );
    let plain = || {
        let share = if hi > lo {
            ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (min + (max - min) * share, None)
    };
    let held = value.clamp(lo.min(hi), hi.max(lo));
    match bar
        .extension
        .as_ref()
        .map_or(BarAxis::None, |extension| extension.axis)
    {
        BarAxis::Middle => {
            let longest = lo.abs().max(hi.abs());
            if longest > 0.0 {
                (max * held.abs() / longest / 2.0, Some(0.5))
            } else {
                plain()
            }
        }
        // Every value is below zero: the bars start at the right edge.
        BarAxis::Automatic if lo < 0.0 && hi <= 0.0 && hi > lo => {
            (min + (max - min) * (hi - held) / (hi - lo), Some(1.0))
        }
        BarAxis::Automatic if lo < 0.0 && hi > lo => {
            (max * held.abs() / (hi - lo), Some(-lo / (hi - lo)))
        }
        BarAxis::Automatic | BarAxis::None => plain(),
    }
}

/// An icon of an icon set: the set's name (`3Arrows`, ...), the icon's index in it (0 is the
/// lowest band's), and whether the value is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconLook {
    /// Name of the selected icon set, or [`NO_ICON`](crate::NO_ICON) where the rule shows none.
    pub set: String,
    /// Index of the selected icon in the set.
    pub index: usize,
    /// Whether to show the cell value alongside the icon.
    pub show_value: bool,
}

impl IconLook {
    /// Whether the cell shows an icon. A rule may choose none for some values.
    pub fn is_drawn(&self) -> bool {
        self.set != crate::NO_ICON
    }
}

/// The underline a conditional format draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookUnderline {
    /// The rule takes the cell's own underline away.
    None,
    Single,
    Double,
}

impl LookUnderline {
    /// The underline of a font's `u` value. The accounting lines are drawn as the plain ones.
    pub fn named(name: &str) -> Self {
        match name {
            "none" => Self::None,
            "double" | "doubleAccounting" => Self::Double,
            _ => Self::Single,
        }
    }
}

/// What a cell's conditional formats give it; a part left `None` is the cell's own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellLook {
    /// Conditional cell fill, when supplied by the matching rules.
    pub fill: Option<LookColor>,
    /// Conditional font color, when supplied by the matching rules.
    pub font_color: Option<LookColor>,
    /// Conditional bold override.
    pub bold: Option<bool>,
    /// Conditional italic override.
    pub italic: Option<bool>,
    /// Conditional underline override.
    pub underline: Option<LookUnderline>,
    /// Conditional strikethrough override.
    pub strike: Option<bool>,
    /// Conditional number format code.
    pub number_format: Option<String>,
    /// Conditional borders: a side left `None` is the cell's own.
    pub border: Option<calc_doc_model::Border>,
    /// Conditional data bar for this cell.
    pub bar: Option<BarLook>,
    /// Conditional icon for this cell.
    pub icon: Option<IconLook>,
}

impl CellLook {
    /// Whether no rule changed anything.
    pub fn is_empty(&self) -> bool {
        *self == CellLook::default()
    }
}

/// A differential format's look (a rule's `dxfId`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Appearance {
    /// Fill override declared by the differential style.
    pub fill: Option<LookColor>,
    /// Font color override declared by the differential style.
    pub font_color: Option<LookColor>,
    /// Bold override declared by the differential style.
    pub bold: Option<bool>,
    /// Italic override declared by the differential style.
    pub italic: Option<bool>,
    /// Underline override declared by the differential style.
    pub underline: Option<LookUnderline>,
    /// Strikethrough override declared by the differential style.
    pub strike: Option<bool>,
    /// Number format code declared by the differential style.
    pub number_format: Option<String>,
    /// Borders declared by the differential style.
    pub border: Option<calc_doc_model::Border>,
}

/// What a differential format gives a cell, in the colours of `theme`.
pub fn appearance(format: &DifferentialFormat, theme: &[String]) -> Appearance {
    let font = format.font.as_ref();
    Appearance {
        fill: format.fill.as_ref().and_then(|fill| {
            let color = match fill.pattern_type.as_deref() {
                Some("solid") => fill.bg_color.as_ref(), // Excel: a dxf solid fill is its bgColor
                _ => fill.bg_color.as_ref().or(fill.fg_color.as_ref()),
            }?;
            resolve_color(color, theme)
        }),
        font_color: font.and_then(|font| font.color.as_ref()).and_then(|color| resolve_color(color, theme)),
        bold: font.and_then(|font| font.bold.then_some(true).or_else(|| font.bold_off.then_some(false))),
        italic: font.and_then(|font| font.italic.then_some(true).or_else(|| font.italic_off.then_some(false))),
        underline: font.and_then(|font| font.underline.as_deref().map(LookUnderline::named)),
        strike: font.and_then(|font| font.strike.then_some(true)),
        number_format: format.number_format.as_ref().map(|number| number.code.clone()),
        border: format.border.clone(),
    }
}

/// What a rule reads over its whole areas.
#[derive(Clone, Debug, Default)]
pub struct RuleStats {
    /// The numbers, ascending.
    pub numbers: Vec<f64>,
    /// How often each value occurs (blanks left out), by a key equal for values Excel takes as
    /// duplicates.
    pub counts: BTreeMap<String, usize>,
}

impl RuleStats {
    /// Counts one value of the range.
    pub fn add(&mut self, value: &CalcValue) {
        if let Some(n) = number_of(value) {
            self.numbers.push(n);
        }
        if let Some(key) = value_key(value) {
            *self.counts.entry(key).or_default() += 1;
        }
    }

    /// Orders the numbers; call once after the last [`RuleStats::add`].
    pub fn finish(&mut self) {
        self.numbers.sort_by(f64::total_cmp);
    }
}

/// Whether a rule of this `type` is one [`apply_aggregate`] decides from the range's statistics.
pub fn is_aggregate(kind: &str) -> bool {
    matches!(
        kind,
        "colorScale"
            | "dataBar"
            | "iconSet"
            | "top10"
            | "aboveAverage"
            | "duplicateValues"
            | "uniqueValues"
    )
}

/// How an aggregate rule fared on one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    /// The rule holds for the value; the look carries what it gave.
    Held,
    /// The rule does not hold (or the value or a threshold is not a number).
    NotHeld,
    /// The rule's bound could not be calculated; it does not hold and the caller counts it.
    Refused,
}

/// Applies one aggregate rule to `value`, setting what `look` leaves unset. `None` when the rule is
/// not an aggregate one ([`is_aggregate`]). `stats` are the range's; `average` is the bound of an
/// `aboveAverage` rule, calculated by the caller; `formula_threshold` gives the number of the
/// `index`th threshold whose value is a formula or a number written as one.
pub fn apply_aggregate(
    rule: &ConditionalRule,
    appearance: &Appearance,
    stats: Option<&RuleStats>,
    average: Option<Result<f64, ()>>,
    value: Option<&CalcValue>,
    theme: &[String],
    formula_threshold: &dyn Fn(usize) -> Option<f64>,
    look: &mut CellLook,
) -> Option<Applied> {
    let number = value.and_then(number_of);
    let held = |held: bool| {
        if held {
            Applied::Held
        } else {
            Applied::NotHeld
        }
    };
    Some(match rule.kind.as_str() {
        "colorScale" => {
            let (Some(scale), Some(n), Some(stats)) = (rule.color_scale.as_ref(), number, stats)
            else {
                return Some(Applied::NotHeld);
            };
            let points: Vec<f64> = scale
                .thresholds
                .iter()
                .enumerate()
                .filter_map(|(i, t)| threshold_value(t, stats, || formula_threshold(i)))
                .collect();
            let colors: Vec<Option<(u8, u8, u8)>> =
                scale.colors.iter().map(|c| rgb_triple(c, theme)).collect();
            if points.is_empty() || points.len() != scale.thresholds.len() || colors.len() < points.len() {
                return Some(Applied::NotHeld);
            }
            let Some(color) = interpolate(&points, &colors, n) else {
                return Some(Applied::NotHeld);
            };
            if look.fill.is_none() {
                look.fill = Some(LookColor::Rgb(hex(color)));
            }
            Applied::Held
        }
        "dataBar" => {
            let (Some(bar), Some(n), Some(stats)) = (rule.data_bar.as_ref(), number, stats) else {
                return Some(Applied::NotHeld);
            };
            let lo = bar
                .thresholds
                .first()
                .and_then(|t| threshold_value(t, stats, || formula_threshold(0)));
            let hi = bar
                .thresholds
                .get(1)
                .and_then(|t| threshold_value(t, stats, || formula_threshold(1)));
            let (Some(lo), Some(hi)) = (lo, hi) else {
                return Some(Applied::NotHeld);
            };
            let extension = bar.extension.as_ref();
            // An automatic bound takes in zero.
            let (from_zero, to_zero) = extension.map_or((false, false), |more| more.automatic);
            let lo = if from_zero { lo.min(0.0) } else { lo };
            let hi = if to_zero { hi.max(0.0) } else { hi };
            if look.bar.is_none() {
                let (fraction, axis) = bar_extent(bar, n, (lo, hi));
                let negative = n < 0.0;
                let own = |color: &StyleColor| resolve_color(color, theme);
                let below = extension.filter(|_| negative);
                look.bar = Some(BarLook {
                    fraction,
                    color: below
                        .and_then(|more| more.negative.as_ref())
                        .and_then(own)
                        .or_else(|| own(&bar.color)),
                    gradient: bar.gradient,
                    show_value: bar.show_value,
                    axis,
                    axis_color: extension
                        .and_then(|more| more.axis_color.as_ref())
                        .and_then(own),
                    negative: negative && axis.is_some(),
                    border: below
                        .and_then(|more| more.negative_border.as_ref())
                        .or_else(|| extension.and_then(|more| more.border.as_ref()))
                        .and_then(own),
                    right_to_left: extension.is_some_and(|more| more.right_to_left),
                });
            }
            Applied::Held
        }
        "iconSet" => {
            let (Some(set), Some(n), Some(stats)) = (rule.icon_set.as_ref(), number, stats) else {
                return Some(Applied::NotHeld);
            };
            let mut index = 0;
            for (i, t) in set.thresholds.iter().enumerate().skip(1) {
                let Some(limit) = threshold_value(t, stats, || formula_threshold(i)) else {
                    return Some(Applied::NotHeld);
                };
                if n > limit || (t.gte && n == limit) {
                    index = i;
                }
            }
            if set.reverse {
                index = set.thresholds.len().saturating_sub(1) - index;
            }
            if look.icon.is_none() {
                let (name, index) = set.icons.get(index).map_or((&set.name, index), |(name, at)| (name, usize::from(*at)));
                look.icon = Some(IconLook {
                    set: name.clone(),
                    index,
                    show_value: set.show_value,
                });
            }
            Applied::Held
        }
        "top10" => {
            let (Some(n), Some(stats)) = (number, stats) else {
                return Some(Applied::NotHeld);
            };
            let count = stats.numbers.len();
            let rank = rule.rank.unwrap_or(10) as usize;
            let take = if rule.percent {
                (count * rank / 100).max(1)
            } else {
                rank.max(1)
            }
            .min(count);
            if take == 0 {
                return Some(Applied::NotHeld);
            }
            let in_rank = if rule.bottom {
                n <= stats.numbers[take - 1]
            } else {
                n >= stats.numbers[count - take]
            };
            held(in_rank && dress(look, appearance))
        }
        "aboveAverage" => {
            let Some(n) = number else {
                return Some(Applied::NotHeld);
            };
            let Some(Ok(bound)) = average else {
                return Some(Applied::Refused);
            };
            let passes = match (rule.above_average, rule.equal_average) {
                (true, false) => n > bound,
                (true, true) => n >= bound,
                (false, false) => n < bound,
                (false, true) => n <= bound,
            };
            held(passes && dress(look, appearance))
        }
        "duplicateValues" | "uniqueValues" => {
            let (Some(value), Some(stats)) = (value, stats) else {
                return Some(Applied::NotHeld);
            };
            let Some(key) = value_key(value) else {
                return Some(Applied::NotHeld);
            };
            let count = stats.counts.get(&key).copied().unwrap_or(0);
            let duplicate = if rule.kind == "duplicateValues" {
                count > 1
            } else {
                count == 1
            };
            held(duplicate && dress(look, appearance))
        }
        _ => return None,
    })
}

/// The number a threshold stands for over the rule's statistics; `formula` gives the number of a
/// threshold written as a formula (or a `num` that is not a number).
pub fn threshold_value(
    threshold: &Threshold,
    stats: &RuleStats,
    formula: impl Fn() -> Option<f64>,
) -> Option<f64> {
    let (lo, hi) = (*stats.numbers.first()?, *stats.numbers.last()?);
    let given = || {
        threshold
            .value
            .as_deref()
            .and_then(|v| v.trim().parse::<f64>().ok())
    };
    match threshold.kind.as_str() {
        "min" | "autoMin" => Some(lo),
        "max" | "autoMax" => Some(hi),
        "num" => given().or_else(formula),
        "percent" if too_far_apart(lo, hi) => Some((lo / 2.0 + (hi / 2.0 - lo / 2.0) * given()? / 100.0) * 2.0),
        "percent" => Some(lo + (hi - lo) * given()? / 100.0),
        "percentile" => Some(percentile(&stats.numbers, given()? / 100.0)),
        "formula" => formula(),
        _ => None,
    }
}

/// Sets what the differential format gives and the look leaves unset; true.
pub fn dress(look: &mut CellLook, appearance: &Appearance) -> bool {
    fn set<T: Clone>(slot: &mut Option<T>, value: &Option<T>) {
        if slot.is_none() {
            slot.clone_from(value);
        }
    }
    set(&mut look.fill, &appearance.fill);
    set(&mut look.font_color, &appearance.font_color);
    set(&mut look.bold, &appearance.bold);
    set(&mut look.italic, &appearance.italic);
    set(&mut look.underline, &appearance.underline);
    set(&mut look.strike, &appearance.strike);
    set(&mut look.number_format, &appearance.number_format);
    set(&mut look.border, &appearance.border);
    true
}

/// Whether a formula's value holds: TRUE, or a number that is not 0.
pub fn truth(value: &CalcValue) -> bool {
    match value.core_ref() {
        CoreRef::Logical(b) => b,
        CoreRef::Number(n) => n != 0.0,
        _ => false,
    }
}

/// A value's number, when it is one.
pub fn number_of(value: &CalcValue) -> Option<f64> {
    match value.core_ref() {
        CoreRef::Number(n) => Some(n),
        _ => None,
    }
}

/// The key under which Excel takes two values as duplicates: a number by its value, a text
/// regardless of case, a logical, an error; `None` for a blank.
pub fn value_key(value: &CalcValue) -> Option<String> {
    match value.core_ref() {
        CoreRef::Number(n) => Some(format!("n{n:?}")),
        CoreRef::Text(t) => Some(format!("t{}", t.to_string_lossy().to_lowercase())),
        CoreRef::Logical(b) => Some(format!("b{b}")),
        CoreRef::Error(e) => Some(format!("e{e:?}")),
        _ => None,
    }
}

/// PERCENTILE.INC of ascending `numbers` at `k` (0 to 1).
pub fn percentile(numbers: &[f64], k: f64) -> f64 {
    let k = k.clamp(0.0, 1.0);
    let position = k * (numbers.len() - 1) as f64;
    let below = position.floor() as usize;
    let above = (below + 1).min(numbers.len() - 1);
    numbers[below] + (numbers[above] - numbers[below]) * (position - below as f64)
}

/// The colour a scale gives `n`: its position over the whole scale (from the first threshold to
/// the last), then its place between the thresholds around it, each channel moved from the lower
/// colour toward the upper by that share and truncated toward the lower. Fitted to Excel
/// 16.0.20430's colours for all twenty cells of the fixture's two scales (cf-excel.txt, E and F),
/// where rounding misses eleven and truncating the share within the segment misses two.
pub fn interpolate(
    points: &[f64],
    colors: &[Option<(u8, u8, u8)>],
    n: f64,
) -> Option<(u8, u8, u8)> {
    let last = points.len().checked_sub(1)?;
    let (lo, hi) = (points[0], points[last]);
    if too_far_apart(lo, hi) {
        let halves: Vec<f64> = points.iter().map(|point| point / 2.0).collect();
        return interpolate(&halves, colors, n / 2.0);
    }
    if n <= lo {
        return colors[0];
    }
    if n >= hi {
        return colors[last];
    }
    let position = (n - lo) / (hi - lo);
    let marks: Vec<f64> = points.iter().map(|x| (x - lo) / (hi - lo)).collect();
    let i = (0..last).find(|i| position >= marks[*i] && position <= marks[i + 1])?;
    let (a, b) = (colors[i]?, colors[i + 1]?);
    let span = marks[i + 1] - marks[i];
    let t = if span > 0.0 {
        (position - marks[i]) / span
    } else {
        0.0
    };
    let mix = |x: u8, y: u8| (f64::from(x) + ((f64::from(y) - f64::from(x)) * t).trunc()) as u8;
    Some((mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2)))
}

/// `#rrggbb`.
pub fn hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A colour as an RGB triple, when it is an rgb or theme colour.
pub fn rgb_triple(color: &StyleColor, theme: &[String]) -> Option<(u8, u8, u8)> {
    match resolve_color(color, theme)? {
        LookColor::Rgb(text) => {
            let n = u32::from_str_radix(text.trim_start_matches('#'), 16).ok()?;
            Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
        }
        LookColor::Indexed(_) => None,
    }
}

/// A style colour as a look's colour; `theme` is the workbook's twelve theme colours as `RRGGBB`
/// in the colour scheme's order (empty without a theme part).
pub fn resolve_color(color: &StyleColor, theme: &[String]) -> Option<LookColor> {
    if let Some(rgb) = color.rgb.as_deref() {
        let rgb = rgb.trim();
        let digits = rgb.get(rgb.len().checked_sub(6)?..)?;
        if digits.chars().all(|c| c.is_ascii_hexdigit()) {
            let tint = color
                .tint
                .as_deref()
                .and_then(|t| t.trim().parse::<f64>().ok());
            let n = u32::from_str_radix(digits, 16).ok()?;
            let triple = ((n >> 16) as u8, (n >> 8) as u8, n as u8);
            return Some(LookColor::Rgb(hex(match tint {
                Some(t) if t != 0.0 => tinted(triple, t),
                _ => triple,
            })));
        }
    }
    if let Some(index) = color
        .theme
        .as_deref()
        .and_then(|t| t.trim().parse::<usize>().ok())
    {
        // Theme colour indexes count lt1 and dk1 (and lt2 and dk2) the other way round from the
        // scheme's order.
        let slot = match index {
            0 => 1,
            1 => 0,
            2 => 3,
            3 => 2,
            other => other,
        };
        let base = theme.get(slot)?;
        let n = u32::from_str_radix(base, 16).ok()?;
        let triple = ((n >> 16) as u8, (n >> 8) as u8, n as u8);
        let tint = color
            .tint
            .as_deref()
            .and_then(|t| t.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        return Some(LookColor::Rgb(hex(if tint == 0.0 {
            triple
        } else {
            tinted(triple, tint)
        })));
    }
    if let Some(index) = color
        .indexed
        .as_deref()
        .and_then(|t| t.trim().parse::<u32>().ok())
    {
        return Some(LookColor::Indexed(index));
    }
    None
}

/// A colour with a tint applied as Windows' HLS arithmetic does (HLSMAX 240, ColorRGBToHLS and
/// ColorHLSToRGB): the luminance moved toward black (`tint` < 0) or white, and cut to a whole step.
pub fn tinted(rgb: (u8, u8, u8), tint: f64) -> (u8, u8, u8) {
    // A tint is stored cut to 1/32767, which leaves the luminance up to 240/32767 short of the whole step it stands
    // for: 0.79998 of accent 6 is a step of 80 %, not the one below.
    const SHORT: f64 = 0.01;
    tinted_luminance(rgb, |l, max| {
        let lf = l as f64;
        if tint < 0.0 {
            (lf * (1.0 + tint) + SHORT) as i64
        } else {
            (lf * (1.0 - tint) + (max as f64 - max as f64 * (1.0 - tint)) + SHORT) as i64
        }
    })
}

/// Applies the whole-percent shade of a built-in pivot style, which truncates HLS
/// luminance before converting back to RGB.
pub fn pivot_style_tint(rgb: (u8, u8, u8), percent: i8) -> (u8, u8, u8) {
    if percent == 0 {
        return rgb;
    }
    tinted_luminance(rgb, |l, max| {
        let scale = i64::from(percent);
        if scale < 0 {
            l * (100 + scale) / 100
        } else {
            l + (max - l) * scale / 100
        }
    })
}

fn tinted_luminance((r, g, b): (u8, u8, u8), adjust: impl FnOnce(i64, i64) -> i64) -> (u8, u8, u8) {
    const HLSMAX: i64 = 240;
    const RGBMAX: i64 = 255;
    let (r, g, b) = (i64::from(r), i64::from(g), i64::from(b));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = ((max + min) * HLSMAX + RGBMAX) / (2 * RGBMAX);
    let (h, s) = if max == min {
        (HLSMAX * 2 / 3, 0)
    } else {
        let s = if l <= HLSMAX / 2 {
            ((max - min) * HLSMAX + (max + min) / 2) / (max + min)
        } else {
            ((max - min) * HLSMAX + (2 * RGBMAX - max - min) / 2) / (2 * RGBMAX - max - min)
        };
        let part = |c: i64| ((max - c) * (HLSMAX / 6) + (max - min) / 2) / (max - min);
        let (rd, gd, bd) = (part(r), part(g), part(b));
        let mut h = if r == max {
            bd - gd
        } else if g == max {
            HLSMAX / 3 + rd - bd
        } else {
            2 * HLSMAX / 3 + gd - rd
        };
        if h < 0 {
            h += HLSMAX;
        }
        if h > HLSMAX {
            h -= HLSMAX;
        }
        (h, s)
    };
    let l = adjust(l, HLSMAX).clamp(0, HLSMAX);
    if s == 0 {
        let v = ((l * RGBMAX + HLSMAX / 2) / HLSMAX) as u8;
        return (v, v, v);
    }
    let m2 = if l <= HLSMAX / 2 {
        (l * (HLSMAX + s) + HLSMAX / 2) / HLSMAX
    } else {
        l + s - (l * s + HLSMAX / 2) / HLSMAX
    };
    let m1 = 2 * l - m2;
    let hue = |mut h: i64| {
        if h < 0 {
            h += HLSMAX;
        }
        if h > HLSMAX {
            h -= HLSMAX;
        }
        if h < HLSMAX / 6 {
            m1 + ((m2 - m1) * h + HLSMAX / 12) / (HLSMAX / 6)
        } else if h < HLSMAX / 2 {
            m2
        } else if h < HLSMAX * 2 / 3 {
            m1 + ((m2 - m1) * (HLSMAX * 2 / 3 - h) + HLSMAX / 12) / (HLSMAX / 6)
        } else {
            m1
        }
    };
    let channel = |c: i64| ((c * RGBMAX + HLSMAX / 2) / HLSMAX).clamp(0, 255) as u8;
    (
        channel(hue(h + HLSMAX / 3)),
        channel(hue(h)),
        channel(hue(h - HLSMAX / 3)),
    )
}

/// The address of a cell as a relative A1 reference (`B3`).
pub fn a1(row: u32, column: u32) -> String {
    let mut column = column;
    let mut letters = Vec::new();
    while column > 0 {
        letters.push(b'A' + ((column - 1) % 26) as u8);
        column = (column - 1) / 26;
    }
    letters.reverse();
    format!("{}{}", String::from_utf8_lossy(&letters), row)
}

/// The formula a `cellIs` rule tests at the block's origin (`origin` as the cell's A1 address),
/// its operator applied to the origin cell and the rule's formulas, so that the comparison is the
/// evaluator's, as Excel's comparison operators compare.
pub fn condition_formula(rule: &ConditionalRule, origin: &str) -> Option<String> {
    let cell = origin;
    let f = |i: usize| rule.formulas.get(i).map(|f| format!("({f})"));
    Some(match rule.operator.as_deref()? {
        "lessThan" => format!("{cell}<{}", f(0)?),
        "lessThanOrEqual" => format!("{cell}<={}", f(0)?),
        "equal" => format!("{cell}={}", f(0)?),
        "notEqual" => format!("{cell}<>{}", f(0)?),
        "greaterThanOrEqual" => format!("{cell}>={}", f(0)?),
        "greaterThan" => format!("{cell}>{}", f(0)?),
        "between" => format!("AND({cell}>={},{cell}<={})", f(0)?, f(1)?),
        "notBetween" => format!("OR({cell}<{},{cell}>{})", f(0)?, f(1)?),
        _ => return None,
    })
}

/// The formula whose value is the bound of an `aboveAverage` rule over `ranges` (absolute A1
/// ranges joined by commas), with its standard-deviation offset. Cells with errors don't count, and a cell in two of the
/// ranges counts twice (Excel 16.0.20625, 25 December 2026, dc-971p.40). The functions are spelled as in a file.
pub fn average_formula(rule: &ConditionalRule, ranges: &str) -> String {
    let mut bound = format!("_xlfn.AGGREGATE(1,6,{ranges})");
    if let Some(deviation) = rule.std_dev {
        bound.push_str(&format!(
            "{}({deviation}*_xlfn.AGGREGATE(8,6,{ranges}))",
            if rule.above_average { "+" } else { "-" }
        ));
    }
    bound
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Measured in Excel 16.0.20625 on a sheet tab with accent 1 = 156082 (dc-e0v7r.2).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_e0v7r_2__a_tint_is_the_color_excel_draws() {
        for (percent, drawn) in [
            (-90, "020A0D"), (-75, "05171F"), (-50, "0B3040"), (-35, "0E3F54"), (-25, "104861"), (-15, "12526D"),
            (-10, "135673"), (-5, "145B7A"), (5, "176C91"), (10, "1A779F"), (15, "1D84AF"), (25, "229ACE"),
            (35, "36ACDE"), (40, "44B3E1"), (50, "64BEE6"), (60, "83CCEB"), (75, "B0DEF2"), (80, "C0E6F5"),
            (90, "E0F2FA"),
        ] {
            let tint = f64::from(percent * 32767 / 100) / 32767.0;
            let color = hex(tinted((0x15, 0x60, 0x82), tint));
            assert!(color.trim_start_matches('#').eq_ignore_ascii_case(drawn), "{percent} %: {color}, Excel {drawn}");
        }
        // The grays, which Excel rounds (its built-in PivotTable styles, dc-j9amg).
        for (base, tint, drawn) in [
            (255, -0.05, 0xF2), (255, -0.15, 0xD9), (255, -0.25, 0xBF), (255, -0.35, 0xA6), (255, -0.45, 0x8C),
            (255, -0.5, 0x80), (0, 0.25, 0x40), (0, 0.5, 0x80),
        ] {
            assert_eq!(hex(tinted((base, base, base), tint)), hex((drawn, drawn, drawn)), "{base} {tint}");
        }
        // Steps whose stored tint falls just short of a whole luminance (captured pivot styles; the 2013 palette).
        assert_eq!(hex(tinted((0x4E, 0xA7, 0x2E), 0.7999816888943144)), hex((0xDA, 0xF2, 0xD0)));
        assert_eq!(hex(tinted((0x70, 0xAD, 0x47), 0.7999816888943144)), hex((0xE2, 0xEF, 0xDA)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_tint_follows_windows_hls_arithmetic() {
        // Excel 16.0.20430: accent1 156082 at tint 0.59999389629810485 shows as 83CCEB.
        assert_eq!(
            hex(tinted((0x15, 0x60, 0x82), 0.59999389629810485)),
            "#83cceb"
        );
        // M6 measured the same Light16 border before and after changing Accent 1.
        assert_eq!(hex(pivot_style_tint((0x15, 0x60, 0x82), 40)), "#44b3e1");
        assert_eq!(hex(pivot_style_tint((0xc0, 0, 0), 40)), "#ff4040");
        assert_eq!(hex(tinted((0, 0, 0), 0.5)), hex(tinted((0, 0, 0), 0.5)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_scale_interpolates_each_channel_and_rounds() {
        let colors = [
            Some((0xf8, 0x69, 0x6b)),
            Some((0xff, 0xeb, 0x84)),
            Some((0x63, 0xbe, 0x7b)),
        ];
        let points = [1.0, 5.5, 10.0];
        assert_eq!(
            interpolate(&points, &colors, 1.0).map(hex).as_deref(),
            Some("#f8696b")
        );
        assert_eq!(
            interpolate(&points, &colors, 9.0).map(hex).as_deref(),
            Some("#86c97e")
        );
        assert_eq!(
            interpolate(&points, &colors, 10.0).map(hex).as_deref(),
            Some("#63be7b")
        );
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0], 0.5), 2.5);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn addresses_are_a1() {
        assert_eq!(a1(3, 2), "B3");
        assert_eq!(a1(1, 27), "AA1");
    }
}
