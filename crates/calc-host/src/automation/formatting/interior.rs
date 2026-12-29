//! `Range.Interior`: the fill of worksheet ranges, written through Format Cells' Fill tab.
use calc_value::SameBits as _;
use super::font::reverse_rgb;
use super::*;
use crate::{FillColor, InteriorPatch};
use calc_doc_model::{Fill, StyleColor};

const AUTOMATIC_COLOR: i32 = -4105;
const NO_COLOR: i32 = -4142;
const WHITE: i32 = 0x00FF_FFFF;
/// The numbers of Excel 4 for a pattern, and today's (Excel 16.0.20729, 28 December 2026, dc-3zb90).
const OLD_PATTERNS: &[(i32, i32)] =
    &[(0, -4142), (2, -4125), (3, -4126), (4, -4124), (5, -4128), (6, -4166), (7, -4121), (8, -4162)];
// Excel's XlPattern values paired with their OOXML pattern types.
pub(in crate::automation) const PATTERNS: &[(i32, &str)] = &[
    (NO_COLOR, "none"),
    (1, "solid"),
    (-4125, "mediumGray"),
    (-4126, "darkGray"),
    (-4124, "lightGray"),
    (-4128, "darkHorizontal"),
    (-4166, "darkVertical"),
    (-4121, "darkDown"),
    (-4162, "darkUp"),
    (9, "darkGrid"),
    (10, "darkTrellis"),
    (11, "lightHorizontal"),
    (12, "lightVertical"),
    (13, "lightDown"),
    (14, "lightUp"),
    (15, "lightGrid"),
    (16, "lightTrellis"),
    (17, "gray125"),
    (18, "gray0625"),
];

impl WorkbookAutomation {
    pub(super) fn register_range_interior(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "Interior", InvokeKind::Get, Self::range_interior);
        handlers.on(
            "Interior",
            "PatternTintAndShade",
            InvokeKind::Put,
            Self::range_interior_put,
        );
        Self::register_gradients(handlers);
        // Only the bars of a chart change with the sign of their value.
        for kind in [InvokeKind::Get, InvokeKind::Put] {
            handlers.on("Interior", "InvertIfNegative", kind, |m, t, c| {
                m.with_range(t, |_, _, _, _| Ok(if c.member.invoke == InvokeKind::Get { AutoValue::Bool(false) } else { AutoValue::Empty }))
            });
        }
        handlers.on("Interior", "PatternTintAndShade", InvokeKind::Get, Self::range_interior_get);
        // Series.Interior (chart_format.rs) registers Color; its handlers hand range interiors back here.
        for member in ["ColorIndex", "Pattern", "PatternColor", "PatternColorIndex", "PatternThemeColor", "ThemeColor", "TintAndShade"] {
            handlers.on(
                "Interior",
                member,
                InvokeKind::Get,
                Self::range_interior_get,
            );
            handlers.on(
                "Interior",
                member,
                InvokeKind::Put,
                Self::range_interior_put,
            );
        }
    }

    fn range_interior(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        self.with_range(target, |access, _, range, _| {
            let reference = self.retain_range(access, range)?;
            Ok(AutoValue::Object(object(
                "Interior",
                ObjectKey::RangeFormat(reference),
            )))
        })
    }

    /// Interior members of a range; the series interior shares the class name and keeps its own handlers.
    pub(in crate::automation) fn range_interior_get(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
    ) -> Reply {
        if let Some(value) = self.sought_color(target, call)? {
            return Ok(value);
        }
        if super::conditions::is_condition_part(target) {
            return self.condition_interior_get(target, call);
        }
        if let ObjectKey::Style { index, .. } = target.key {
            return self.style_interior_get(target, call, index);
        }
        if let ObjectKey::ShownFormat(_) = target.key {
            return self.shown_format(target, call);
        }
        let member = call.member.name.as_str();
        if member == "TintAndShade" {
            return self.read_format(target, call, AutoValue::R8, |host, style| {
                read_interior_tint(cell_fill(host, style)?)
            });
        }
        if member == "PatternTintAndShade" {
            return self.read_format(target, call, AutoValue::R8, |host, style| {
                read_pattern_tint(cell_fill(host, style)?)
            });
        }
        let read = self.read_format(target, call, |value| super::color_number(member, value), |host, style| {
            read_interior_member(host, cell_fill(host, style)?, member)
        })?;
        // Gradients that differ are no common pattern (Excel 16.0.20729).
        let gradient = matches!(read, AutoValue::I4(super::gradient::LINEAR | super::gradient::RECTANGULAR)) && member == "Pattern";
        Ok(if gradient && self.gradient_of(target, call)?.is_none() { AutoValue::Null } else { read })
    }

    pub(in crate::automation) fn range_interior_put(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
    ) -> Reply {
        if let Some(value) = self.sought_color(target, call)? {
            return Ok(value);
        }
        if super::conditions::is_condition_part(target) {
            return self.condition_interior_put(target, call);
        }
        if let ObjectKey::Style { index, .. } = target.key {
            return self.style_interior_put(target, call, index);
        }
        if let ObjectKey::ShownFormat(_) = target.key {
            return Err(format_error());
        }
        self.put_format(target, call, || {
            Ok(FormatPatch {
                interior: Some(parse_interior_patch(call)?),
                ..Default::default()
            })
        })
    }
}

/// The pattern that an `XlPattern` number names in a file.
pub(super) fn pattern_name(value: i32) -> Result<&'static str, AutoError> {
    PATTERNS.iter().find(|(held, _)| *held == value).map(|(_, name)| *name).ok_or_else(format_error)
}

pub(super) fn read_interior_member(
    host: &HostState,
    fill: Option<&Fill>,
    member: &str,
) -> Result<i32, AutoError> {
    if let Some(gradient) = fill.and_then(|fill| fill.gradient.as_ref()) {
        // The colors of a gradient are those of its stops (Excel 16.0.20729).
        return Ok(match member {
            "Pattern" => super::gradient::pattern_of(gradient),
            "ColorIndex" | "PatternColorIndex" => AUTOMATIC_COLOR,
            _ => 0,
        });
    }
    let kind = fill
        .and_then(|f| f.pattern_type.as_deref())
        .unwrap_or("none");
    let (cell, pattern) = match kind {
        "none" => (None, None),
        "solid" => fill.map_or((None, None), |f| (f.fg_color.as_ref(), f.bg_color.as_ref())),
        _ => fill.map_or((None, None), |f| (f.bg_color.as_ref(), f.fg_color.as_ref())),
    };
    match member {
        // An empty fill has no colors to name; a color that is no theme color is number 0 (Excel 16.0.20729).
        "ThemeColor" | "PatternThemeColor" if kind == "none" => Ok(NO_COLOR),
        "ThemeColor" => Ok(read_theme_color(cell).unwrap_or(0)),
        "PatternThemeColor" => Ok(read_theme_color(pattern).unwrap_or(0)),
        "Pattern" => PATTERNS
            .iter()
            .find(|(_, name)| *name == kind)
            .map(|(value, _)| *value)
            .ok_or_else(|| {
                AutoError::not_modelled(format!("Interior.Pattern stored as {kind}"), OWNER)
            }),
        "Color" if kind == "none" => Ok(WHITE),
        "Color" => color_bgr(host, cell, WHITE),
        "ColorIndex" if kind == "none" => Ok(NO_COLOR),
        "ColorIndex" => color_index(host, cell),
        "PatternColor" => color_bgr(host, pattern, 0),
        "PatternColorIndex" if kind == "none" => Ok(NO_COLOR),
        "PatternColorIndex" => color_index(host, pattern),
        _ => unreachable!("registered interior property"),
    }
}

pub(super) fn read_interior_tint(fill: Option<&Fill>) -> Result<f64, AutoError> {
    let color = fill.and_then(|fill| match fill.pattern_type.as_deref() {
        Some("solid") => fill.fg_color.as_ref(),
        Some("none") | None => None,
        _ => fill.bg_color.as_ref(),
    });
    read_style_tint(color)
}

pub(super) fn read_pattern_tint(fill: Option<&Fill>) -> Result<f64, AutoError> {
    read_style_tint(fill.and_then(|fill| match fill.pattern_type.as_deref() {
        Some("solid") => fill.bg_color.as_ref(),
        Some("none") | None => None,
        _ => fill.fg_color.as_ref(),
    }))
}

pub(super) fn parse_interior_patch(call: &Call<'_>) -> Result<InteriorPatch, AutoError> {
    let mut patch = InteriorPatch::default();
    match call.member.name.as_str() {
        // `Interior.Color = xlNone`
        "Color" if color_or_true(call)? == NO_COLOR => patch.pattern = Some("none".into()),
        "Color" => patch.color = Some(FillColor::Rgb(rgb_text(color_or_true(call)?))),
        "PatternColor" => patch.pattern_color = Some(FillColor::Rgb(rgb_text(integral_format_arg(call)?))),
        "PatternThemeColor" => patch.pattern_color = Some(FillColor::Theme(theme_color_arg(call)?)),
        "ThemeColor" => patch.color = Some(FillColor::Theme(theme_color_arg(call)?)),
        "TintAndShade" => patch.tint = Some(tint_arg(call)?),
        "PatternTintAndShade" => {
            patch.pattern_tint = Some(FiniteNumber::new(tint_value(call)?).ok_or_else(format_error)?);
        }
        // ww36 cmh1 cases 2–7: automatic sets the pattern colour, and none clears the fill.
        "PatternColorIndex" => match integral_format_arg(call)? {
            NO_COLOR | 0 => patch.pattern = Some("none".into()),
            AUTOMATIC_COLOR => patch.pattern_color = Some(FillColor::Automatic),
            index @ 1..=56 => patch.pattern_color = Some(FillColor::Indexed(index as u8 + 7)),
            _ => return Err(index_error()),
        },
        "Pattern" => match listed_format_arg(OLD_PATTERNS, call)? {
            // ww23/ww24: xlAutomatic reads back xlSolid and keeps the cell colour.
            AUTOMATIC_COLOR => patch.pattern = Some("solid".into()),
            gradient @ (super::gradient::LINEAR | super::gradient::RECTANGULAR) => {
                patch.gradient = Some(super::gradient::new_gradient(gradient));
            }
            value => {
                let name = PATTERNS
                    .iter()
                    .find(|(v, _)| *v == value)
                    .ok_or_else(index_error)?
                    .1;
                patch.pattern = Some(name.into());
            }
        },
        "ColorIndex" => match if matches!(call.arg(0), AutoValue::Bool(true)) { -1 } else { integral_format_arg(call)? } {
            // Automatic is a solid fill of the window's color; 0 clears the fill (Excel 16.0.20729, dc-jiaqa).
            NO_COLOR | 0 => patch.pattern = Some("none".into()),
            AUTOMATIC_COLOR | -1 => patch.color = Some(FillColor::Automatic),
            index @ 1..=56 => patch.color = Some(FillColor::Indexed(index as u8 + 7)),
            _ => return Err(index_error()),
        },
        _ => unreachable!("registered interior property"),
    }
    Ok(patch)
}

/// The color of a fill, which takes True as 1. Those of fonts, borders and tabs refuse it (Excel 16.0.20729).
fn color_or_true(call: &Call<'_>) -> Result<i32, AutoError> {
    if matches!(call.arg(0), AutoValue::Bool(true)) { Ok(1) } else { integral_format_arg(call) }
}

fn rgb_text(number: i32) -> String {
    // A number below 0 is white (Excel 16.0.20729).
    let rgb = if number < 0 { WHITE } else { number & WHITE };
    format!("{:06X}", reverse_rgb(rgb as u32))
}

pub(in crate::automation) fn cell_fill(host: &HostState, style: u32) -> Result<Option<&Fill>, AutoError> {
    let styles = host.styles();
    let format = styles.cell_formats.get(style as usize);
    if format.is_none() && style != 0 {
        return Err(AutoError::not_modelled(
            format!("Cell format {style} is unavailable"),
            OWNER,
        ));
    }
    let id = format.and_then(|xf| {
        xf.fill_id
            .or_else(|| styles.cell_style_formats.get(xf.xf_id? as usize)?.fill_id)
    });
    match id {
        Some(id) => styles.fills.get(id as usize).map(Some).ok_or_else(|| {
            AutoError::not_modelled(format!("Fill record {id} is unavailable"), OWNER)
        }),
        None => Ok(styles.fills.first()),
    }
}

pub(in crate::automation) fn color_bgr(
    host: &HostState,
    color: Option<&StyleColor>,
    automatic: i32,
) -> Result<i32, AutoError> {
    let Some(color) = color.filter(|color| !color.auto) else {
        return Ok(automatic);
    };
    host.resolved_style_color(color)
        .and_then(|rgb| u32::from_str_radix(rgb.strip_prefix('#')?, 16).ok())
        .map(|rgb| reverse_rgb(rgb) as i32)
        .ok_or_else(|| AutoError::not_modelled("Color from an unresolved style color", OWNER))
}

/// A color's hue, saturation and brightness, each from 0 to 1.
fn hue_saturation_brightness(rgb: u32) -> [f64; 3] {
    let [red, green, blue] = [rgb >> 16 & 0xFF, rgb >> 8 & 0xFF, rgb & 0xFF].map(|channel| f64::from(channel) / 255.0);
    let (most, least) = (red.max(green).max(blue), red.min(green).min(blue));
    let spread = most - least;
    if spread == 0.0 {
        return [0.0, 0.0, most];
    }
    let hue = if most == red { (green - blue) / spread } else if most == green { 2.0 + (blue - red) / spread } else { 4.0 + (red - green) / spread };
    [(hue / 6.0).rem_euclid(1.0), spread / most, most]
}

pub(in crate::automation) fn color_index(host: &HostState, color: Option<&StyleColor>) -> Result<i32, AutoError> {
    let Some(color) = color.filter(|color| !color.auto) else {
        return Ok(AUTOMATIC_COLOR);
    };
    match color
        .indexed
        .as_deref()
        .and_then(|index| index.parse::<i32>().ok())
    {
        Some(index @ 8..=63) => return Ok(index - 7),
        // The text color and the color of the window.
        Some(64 | 65) => return Ok(AUTOMATIC_COLOR),
        _ => {}
    }
    if let Some(rgb) = host.resolved_style_color(color) {
        // Too dark to show a hue: RGB(0, 1, 0) is black (Excel 16.0.20729).
        if u32::from_str_radix(rgb.trim_start_matches('#'), 16).is_ok_and(|rgb| rgb & 0xF8_F8F8 == 0) {
            return Ok(1);
        }
        for index in 8..=63 {
            if host
                .indexed_color(index)
                .is_some_and(|entry| entry.eq_ignore_ascii_case(&rgb))
            {
                return Ok(index as i32 - 7);
            }
        }
    }
    // Outside the palette Excel reads the nearest of the colors that its Fill Color button offers, so none of the chart
    // colors 17 to 32. Nearest goes by hue, saturation and brightness: weighted 4, 1 and 4 all answers fit (0x123456 is 52,
    // RGB(200, 30, 40) is 53, theme colors 14, 40, 42 and 49, the colors of new bars and scales 36, 38, 42, 46 and 50;
    // Excel 16.0.20625 and 16.0.20729), which no distance between red, green and blue does. What it answers is the first index with that color,
    // so 20 where 34 is nearest.
    let rgb = host
        .resolved_style_color(color)
        .and_then(|rgb| u32::from_str_radix(rgb.strip_prefix('#')?, 16).ok());
    let Some(rgb) = rgb else {
        return Err(AutoError::not_modelled(
            "ColorIndex for an unresolved style color",
            OWNER,
        ));
    };
    let want = hue_saturation_brightness(rgb);
    (8..=63)
        .filter(|index| !(24..=39).contains(index))
        .filter_map(|index| {
            let text = host.indexed_color(index)?;
            let have = hue_saturation_brightness(u32::from_str_radix(text.strip_prefix('#')?, 16).ok()?);
            let hue = (want[0] - have[0]).abs();
            // A color that is nearly gray is as near to white and the grays as if it had their hue (Excel 16.0.20729).
            let hue = if have[1] == 0.0 && want[1] < 0.07 { 0.0 } else { hue.min(1.0 - hue) };
            Some((4.0 * hue * hue + (want[1] - have[1]).whole_power(2) + 4.0 * (want[2] - have[2]).whole_power(2), index))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, nearest)| {
            let color = host.indexed_color(nearest);
            (8..nearest).find(|&index| host.indexed_color(index) == color).unwrap_or(nearest) as i32 - 7
        })
        .ok_or_else(|| {
            AutoError::not_modelled("ColorIndex for a workbook without a palette", OWNER)
        })
}
