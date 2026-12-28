//! Font properties of worksheet ranges.
use super::*;
use calc_doc_model::{Font, StyleColor};

const AUTOMATIC_COLOR: i32 = -4105;
const NO_COLOR: i32 = -4142;
pub(in crate::automation) const UNDERLINES: &[(i32, &str)] = &[
    (-4142, "none"),
    (2, "single"),
    (-4119, "double"),
    (4, "singleAccounting"),
    (5, "doubleAccounting"),
];

impl WorkbookAutomation {
    pub(super) fn register_range_font(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "Font", InvokeKind::Get, Self::range_font);
        for member in [
            "Bold",
            "Italic",
            "Strikethrough",
            "Underline",
            "Size",
            "Name",
            "Color",
            "ColorIndex",
            "ThemeColor",
            "TintAndShade",
            "Superscript",
            "Subscript",
            "FontStyle",
            "OutlineFont",
            "Shadow",
            "ThemeFont",
        ] {
            handlers.on("Font", member, InvokeKind::Get, Self::get_font_property);
            handlers.on("Font", member, InvokeKind::Put, Self::put_font_property);
        }
    }

    fn range_font(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        self.with_range(target, |access, _, range, _| {
            let reference = self.retain_range(access, range)?;
            Ok(AutoValue::Object(object(
                "Font",
                ObjectKey::RangeFormat(reference),
            )))
        })
    }

    fn get_font_property(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(value) = self.sought_color(target, call)? {
            return Ok(value);
        }
        if super::conditions::is_condition_part(target) {
            return self.condition_font_get(target, call);
        }
        if Self::of_drawing(target) {
            return self.drawing_font_get(target, call);
        }
        if let ObjectKey::Style { index, .. } = target.key {
            return self.style_font_get(target, call, index);
        }
        if let ObjectKey::ShownFormat(_) = target.key {
            return self.shown_format(target, call);
        }
        if let Some(read) = self.part_font_get(target, call)? {
            return Ok(read);
        }
        let member = call.member.name.as_str();
        match member {
            "Bold" | "Italic" => self.read_format(target, call, AutoValue::Bool, |host, style| {
                let font = cell_font(host, style)?;
                Ok(font.is_some_and(|f| if member == "Bold" { f.bold } else { f.italic }))
            }),
            "Strikethrough" => self.read_format(target, call, AutoValue::Bool, |host, style| {
                Ok(cell_font(host, style)?.is_some_and(|f| f.strike))
            }),
            "Underline" => self.read_format(target, call, AutoValue::I4, |host, style| {
                let keyword = cell_font(host, style)?.and_then(|f| f.underline.as_deref());
                format_enum_value(UNDERLINES, keyword, call)
            }),
            "Name" => self.read_format(
                target,
                call,
                |name: String| AutoValue::text(&name),
                |host, style| {
                    cell_font(host, style)?
                        .and_then(|f| f.name.clone())
                        .or_else(|| host.default_font_name().map(str::to_owned))
                        .ok_or_else(|| {
                            AutoError::not_modelled(
                                "Font.Name from an unavailable font name",
                                OWNER,
                            )
                        })
                },
            ),
            "Size" => self.read_format(target, call, AutoValue::R8, |host, style| {
                let size = cell_font(host, style)?
                    .and_then(|f| f.size.as_deref())
                    .unwrap_or("11");
                size.parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .ok_or_else(|| {
                        AutoError::not_modelled(format!("Font.Size stored as {size}"), OWNER)
                    })
            }),
            "Color" | "ColorIndex" | "ThemeColor" => {
                self.read_format(target, call, |value| super::color_number(member, value), |host, style| {
                    let color = cell_font(host, style)?.and_then(|f| f.color.as_ref());
                    match member {
                        "Color" => font_color(host, color),
                        "ColorIndex" => font_color_index(host, color),
                        _ => font_theme_color(color),
                    }
                })
            }
            "TintAndShade" => self.read_format(target, call, AutoValue::R8, |host, style| {
                read_style_tint(cell_font(host, style)?.and_then(|f| f.color.as_ref()))
            }),
            "Superscript" | "Subscript" | "OutlineFont" | "Shadow" => {
                self.read_format(target, call, AutoValue::Bool, |host, style| Ok(font_flag(cell_font(host, style)?, member)))
            }
            "FontStyle" => self.read_format(target, call, AutoValue::text, |host, style| Ok(font_style(cell_font(host, style)?))),
            "ThemeFont" => self.read_format(target, call, AutoValue::I4, |host, style| Ok(theme_font(cell_font(host, style)?))),
            _ => unreachable!("registered font property"),
        }
    }

    fn put_font_property(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(value) = self.sought_color(target, call)? {
            return Ok(value);
        }
        if super::conditions::is_condition_part(target) {
            return self.condition_font_put(target, call);
        }
        if Self::of_drawing(target) {
            return self.drawing_font_put(target, call);
        }
        if let ObjectKey::Style { index, .. } = target.key {
            return self.style_font_put(target, call, index);
        }
        if let ObjectKey::ShownFormat(_) = target.key {
            return Err(format_error());
        }
        if let ObjectKey::Characters { reference, start, length } = &target.key {
            return self.part_font_put(&object("Range", ObjectKey::Range(reference.clone())), call, *start, *length);
        }
        self.put_format(target, call, || parse_font_patch(call))
    }

    /// A property of the font of `Characters`, or of cells with a text whose parts have looks of their own.
    /// `None` where the cells' formats tell it.
    fn part_font_get(&self, target: &ObjectRef, call: &Call<'_>) -> Result<Option<AutoValue>, AutoError> {
        let part = match target.key {
            ObjectKey::Characters { start, length, .. } => Some((start - 1, length)),
            _ => None,
        };
        let mut found = None;
        self.with_range(target, |access, _, range, _| {
            format_arity(call, 0)?;
            let Access::Session(session, _) = access else { return Ok(AutoValue::Empty) };
            let host = session.host();
            let area = range.areas()[0];
            let single = range.areas().len() == 1 && area.cell_count() == 1;
            let fonts = if let Some((from, length)) = part {
                let to = length.map_or(u32::MAX, |length| from.saturating_add(length));
                crate::rich_text::fonts(host, area.first(), from, to)
            } else {
                let mut fonts = Vec::new();
                for &at in host.model().definitions().text_sources().keys() {
                    if range.areas().iter().any(|area| area.contains(at)) && !host.text_runs(at).is_empty() {
                        fonts.extend(crate::rich_text::fonts(host, at, 0, u32::MAX));
                    }
                }
                if fonts.is_empty() {
                    return Ok(AutoValue::Empty);
                }
                if !single {
                    for at in format_samples(host, range.areas()).map_err(|reason| AutoError::not_modelled(reason, OWNER))? {
                        fonts.extend(cell_font(host, host.cell_style(at))?.cloned());
                    }
                }
                fonts
            };
            let mut first: Option<AutoValue> = None;
            for font in &fonts {
                let value = read_font_member(host, Some(font), call)?;
                if first.as_ref().is_some_and(|first| format!("{first:?}") != format!("{value:?}")) {
                    first = Some(AutoValue::Null);
                    break;
                }
                first = Some(value);
            }
            found = first;
            Ok(AutoValue::Empty)
        })?;
        Ok(found)
    }

    fn part_font_put(&self, target: &ObjectRef, call: &Call<'_>, start: u32, length: Option<u32>) -> Reply {
        format_arity(call, 1)?;
        let from = start - 1;
        let to = length.map_or(u32::MAX, |length| from.saturating_add(length));
        self.mutate_format_areas(target, call, OWNER, |session, range| {
            let patch = parse_font_patch(call)?;
            patch.validate().map_err(|_| format_error())?;
            let host = session.host();
            let at = range.areas()[0].first();
            if crate::rich_text::text(host, at).is_none() {
                // A number, and a text that a formula gives, have one look: the whole cell gets it (Excel 16.0.20729).
                let area = [GridArea::cell(at)];
                let edits = crate::format::prepare_groups(host, [(&area[..], &patch)]).map_err(|reason| AutoError::not_modelled(reason, OWNER))?;
                return Ok(SessionCommand::Edit { edits });
            }
            let edits = crate::rich_text::format_part(host, at, from, to, &patch).map_err(|reason| AutoError::not_modelled(reason, OWNER))?;
            Ok(SessionCommand::Edit { edits })
        })
    }
}

pub(super) fn parse_font_patch(call: &Call<'_>) -> Result<FormatPatch, AutoError> {
    let mut patch = FormatPatch::default();
    match call.member.name.as_str() {
        "Bold" => patch.bold = Some(geometry::boolean(call.arg(0)).map_err(|_| format_error())?),
        "Italic" => {
            patch.italic = Some(geometry::boolean(call.arg(0)).map_err(|_| format_error())?)
        }
        "Strikethrough" => {
            patch.strike = Some(geometry::boolean(call.arg(0)).map_err(|_| format_error())?)
        }
        "Underline" => {
            // True is a single line, 1 is none and 3 the double one (Excel 16.0.20729).
            let old: &[(i32, i32)] = match call.arg(0) {
                AutoValue::Bool(_) => &[(1, 2), (0, NO_COLOR)],
                _ => &[(1, NO_COLOR), (3, -4119)],
            };
            let keyword = format_enum_keyword(UNDERLINES, old, call)?;
            patch.underline_style = Some(keyword);
        }
        "Size" => {
            let size = super::number_format_arg(call)?;
            patch.font_size = Some(size.to_string());
        }
        "Name" => {
            let AutoValue::Text(text) = call.arg(0) else {
                return Err(format_error());
            };
            patch.font_name =
                Some(String::from_utf16(text.utf16_code_units()).map_err(|_| format_error())?);
        }
        "Color" => {
            // -1 is the automatic color; of any other number the three lowest bytes count (Excel 16.0.20729).
            patch.font_color = Some(match super::color_arg(call)? {
                -1 => String::new(),
                rgb => format!("{:06X}", reverse_rgb(rgb as u32 & 0x00FF_FFFF)),
            });
        }
        "ColorIndex" => match integral_format_arg(call)? {
            // 0 is the automatic one, and no color and -1 leave the font as it is (Excel 16.0.20729, dc-jiaqa).
            AUTOMATIC_COLOR | 0 => patch.font_color = Some(String::new()),
            NO_COLOR | -1 => {}
            index @ 1..=56 => patch.font_color_indexed = Some(index as u8 + 7),
            _ => return Err(index_error()),
        },
        "ThemeColor" => {
            patch.font_color_theme = Some(theme_color_arg(call)?);
        }
        "TintAndShade" => patch.font_tint = Some(tint_arg(call)?),
        "Superscript" => patch.superscript = Some(geometry::boolean(call.arg(0)).map_err(|_| format_error())?),
        "Subscript" => patch.subscript = Some(geometry::boolean(call.arg(0)).map_err(|_| format_error())?),
        // Windows shows neither, and the recorder writes both as False.
        "OutlineFont" | "Shadow" => {
            if geometry::boolean(call.arg(0)).map_err(|_| format_error())? {
                return Err(AutoError::not_modelled(format!("{} = True", call.label()), OWNER));
            }
        }
        "FontStyle" => {
            let text = call.arg(0).as_text().ok_or_else(format_error)?.to_lowercase();
            // In English, as the property's own Help has it; "Regular" is what is neither.
            patch.bold = Some(text.contains("bold"));
            patch.italic = Some(text.contains("italic") || text.contains("oblique"));
        }
        "ThemeFont" => {
            patch.font_scheme = Some(match integral_format_arg(call)? {
                0 => "none",
                1 => "major",
                2 => "minor",
                _ => return Err(format_error()),
            });
        }
        _ => unreachable!("registered font property"),
    }
    Ok(patch)
}

pub(in crate::automation) fn font_flag(font: Option<&Font>, member: &str) -> bool {
    font.is_some_and(|font| match member {
        "Superscript" => font.vert_align.as_deref() == Some("superscript"),
        "Subscript" => font.vert_align.as_deref() == Some("subscript"),
        "OutlineFont" => font.outline,
        _ => font.shadow,
    })
}

pub(in crate::automation) fn font_style(font: Option<&Font>) -> &'static str {
    match font.map_or((false, false), |font| (font.bold, font.italic)) {
        (false, false) => "Regular",
        (true, false) => "Bold",
        (false, true) => "Italic",
        (true, true) => "Bold Italic",
    }
}

/// XlThemeFont.
fn theme_font(font: Option<&Font>) -> i32 {
    match font.and_then(|font| font.scheme.as_deref()) {
        Some("major") => 1,
        Some("minor") => 2,
        _ => 0,
    }
}

pub(super) fn read_font_member(host: &HostState, font: Option<&Font>, call: &Call<'_>) -> Reply {
    match call.member.name.as_str() {
        "Bold" => Ok(AutoValue::Bool(font.is_some_and(|f| f.bold))),
        "Italic" => Ok(AutoValue::Bool(font.is_some_and(|f| f.italic))),
        "Strikethrough" => Ok(AutoValue::Bool(font.is_some_and(|f| f.strike))),
        "Underline" => {
            let keyword = font.and_then(|f| f.underline.as_deref());
            Ok(AutoValue::I4(format_enum_value(UNDERLINES, keyword, call)?))
        }
        "Name" => {
            let name = font
                .and_then(|f| f.name.clone())
                .or_else(|| host.default_font_name().map(str::to_owned))
                .ok_or_else(|| {
                    AutoError::not_modelled("Font.Name from an unavailable font name", OWNER)
                })?;
            Ok(AutoValue::text(&name))
        }
        "Size" => {
            let size = font.and_then(|f| f.size.as_deref()).unwrap_or("11");
            let v = size
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.0)
                .ok_or_else(|| {
                    AutoError::not_modelled(format!("Font.Size stored as {size}"), OWNER)
                })?;
            Ok(AutoValue::R8(v))
        }
        "Color" => Ok(super::color_number("Color", font_color(
            host,
            font.and_then(|f| f.color.as_ref()),
        )?)),
        "ColorIndex" => Ok(AutoValue::I4(font_color_index(
            host,
            font.and_then(|f| f.color.as_ref()),
        )?)),
        "Superscript" | "Subscript" | "OutlineFont" | "Shadow" => Ok(AutoValue::Bool(font_flag(font, &call.member.name))),
        "FontStyle" => Ok(AutoValue::text(font_style(font))),
        "ThemeFont" => Ok(AutoValue::I4(theme_font(font))),
        "ThemeColor" => Ok(AutoValue::I4(font_theme_color(
            font.and_then(|f| f.color.as_ref()),
        )?)),
        "TintAndShade" => Ok(AutoValue::R8(read_style_tint(
            font.and_then(|f| f.color.as_ref()),
        )?)),
        _ => unreachable!("registered font property"),
    }
}

/// Of a color that is no theme color Excel gives error 5 for letters, but 0 for a fill (Excel 16.0.20729).
fn font_theme_color(color: Option<&StyleColor>) -> Result<i32, AutoError> {
    read_theme_color(color).ok_or_else(|| AutoError::excel(5, "Invalid procedure call or argument"))
}

pub(in crate::automation) fn cell_font(host: &HostState, style: u32) -> Result<Option<&Font>, AutoError> {
    let styles = host.styles();
    let format = styles.cell_formats.get(style as usize);
    if format.is_none() && style != 0 {
        return Err(AutoError::not_modelled(
            format!("Cell format {style} is unavailable"),
            OWNER,
        ));
    }
    let id = format.and_then(|xf| {
        xf.font_id.or_else(|| {
            let parent = styles.cell_style_formats.get(xf.xf_id? as usize)?;
            parent.font_id
        })
    });
    match id {
        Some(id) => styles.fonts.get(id as usize).map(Some).ok_or_else(|| {
            AutoError::not_modelled(format!("Font record {id} is unavailable"), OWNER)
        }),
        None => Ok(styles.fonts.first()),
    }
}

// VBA's RGB packs the red component in the low byte. Styles store RRGGBB.
pub(in crate::automation) fn reverse_rgb(rgb: u32) -> u32 {
    (rgb & 0xFF) << 16 | rgb & 0xFF00 | rgb >> 16 & 0xFF
}

fn font_color(host: &HostState, color: Option<&StyleColor>) -> Result<i32, AutoError> {
    let Some(color) = color.filter(|color| !color.auto) else {
        return Ok(0);
    };
    host.resolved_style_color(color)
        .and_then(|rgb| u32::from_str_radix(rgb.strip_prefix('#')?, 16).ok())
        .map(|rgb| reverse_rgb(rgb) as i32)
        .ok_or_else(|| AutoError::not_modelled("Font.Color from an unresolved style color", OWNER))
}

pub(in crate::automation) fn font_color_index(host: &HostState, color: Option<&StyleColor>) -> Result<i32, AutoError> {
    let Some(color) = color.filter(|color| !color.auto) else {
        return Ok(AUTOMATIC_COLOR);
    };
    match color
        .indexed
        .as_deref()
        .and_then(|index| index.parse::<i32>().ok())
    {
        Some(index @ 8..=63) => return Ok(index - 7),
        Some(64) => return Ok(AUTOMATIC_COLOR),
        _ => {}
    }
    let resolved = host.resolved_style_color(color);
    if let Some(rgb) = resolved {
        for index in 8..=63 {
            if host
                .indexed_color(index)
                .is_some_and(|entry| entry.eq_ignore_ascii_case(&rgb))
            {
                return Ok(index as i32 - 7);
            }
        }
    }
    super::interior::color_index(host, Some(color))
}
