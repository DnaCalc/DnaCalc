//! `Workbook.Theme`: the theme's colors and typefaces, read, changed and loaded from a file. (dc-3zb90)
use super::formatting::font::reverse_rgb;
use super::*;
use crate::{SessionCommand, StyleChange, WorkbookCommand};
use calc_doc_model::ThemeLooks;
use calc_object_model::{BookPart, ThemePlace};

const OWNER: &str = "dc-3zb90";

fn part(class: &'static str, workbook: u64, place: ThemePlace) -> AutoValue {
    AutoValue::Object(object(class, ObjectKey::BookPart { workbook, part: BookPart::Theme(place) }))
}

fn no_colors(verb: &str) -> AutoError {
    AutoError::excel(1004, format!("Unable to {verb} the Colors property of the Workbook class"))
}

fn palette_index(index: &AutoValue, verb: &str) -> Result<usize, AutoError> {
    let index = geometry::integer(index)?;
    if (1..=56).contains(&index) { Ok(index as usize - 1) } else { Err(no_colors(verb)) }
}

fn place(target: &ObjectRef) -> Result<(u64, ThemePlace), AutoError> {
    match target.key {
        ObjectKey::BookPart { workbook, part: BookPart::Theme(place) } => Ok((workbook, place)),
        _ => Err(geometry::type_mismatch()),
    }
}

fn out_of_range() -> AutoError {
    AutoError::excel(-2_147_024_809, "The specified value is out of range.")
}

/// What a part of the theme belongs to; `None` for the theme, which is the workbook's.
pub(super) fn parent_of(place: &ThemePlace) -> Option<(&'static str, ThemePlace)> {
    match *place {
        ThemePlace::Theme => None,
        ThemePlace::Colors | ThemePlace::Fonts => Some(("OfficeTheme", ThemePlace::Theme)),
        ThemePlace::Color(_) => Some(("ThemeColorScheme", ThemePlace::Colors)),
        ThemePlace::Faces(_) => Some(("ThemeFontScheme", ThemePlace::Fonts)),
        ThemePlace::Face(heading, _) => Some(("ThemeFonts", ThemePlace::Faces(heading))),
    }
}

impl WorkbookAutomation {
    pub(super) fn register_themes(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        Self::register_palette(handlers);
        handlers.on("Workbook", "Theme", Get, |m, t, c| {
            no_args(c)?;
            let ObjectKey::Workbook(workbook) = t.key else { return Err(geometry::type_mismatch()) };
            m.with_target(t, |_, _| Ok(part("OfficeTheme", workbook, ThemePlace::Theme)))
        });
        for (class, member) in [
            ("OfficeTheme", "ThemeColorScheme"), ("OfficeTheme", "ThemeFontScheme"),
            ("ThemeFontScheme", "MajorFont"), ("ThemeFontScheme", "MinorFont"),
        ] {
            handlers.on(class, member, Get, |m, t, c| {
                no_args(c)?;
                let (workbook, _) = place(t)?;
                let (class, place) = match c.member.name.as_str() {
                    "ThemeColorScheme" => ("ThemeColorScheme", ThemePlace::Colors),
                    "ThemeFontScheme" => ("ThemeFontScheme", ThemePlace::Fonts),
                    member => ("ThemeFonts", ThemePlace::Faces(member == "MajorFont")),
                };
                m.with_target(t, |_, _| Ok(part(class, workbook, place)))
            });
        }
        handlers.on("ThemeColorScheme", "Count", Get, |m, t, _| m.with_target(t, |_, _| Ok(AutoValue::I4(12))));
        handlers.on("ThemeFonts", "Count", Get, |m, t, _| m.with_target(t, |_, _| Ok(AutoValue::I4(3))));
        handlers.on("ThemeColorScheme", "Colors", Method, |m, t, c| {
            let index = geometry::integer(c.arg(0))?;
            let at = u8::try_from(index).ok().filter(|at| (1..=12).contains(at)).ok_or_else(out_of_range)?;
            let (workbook, _) = place(t)?;
            m.with_target(t, |_, _| Ok(part("ThemeColor", workbook, ThemePlace::Color(at))))
        });
        handlers.on("ThemeFonts", "Item", Method, |m, t, c| {
            let index = geometry::integer(c.arg(0))?;
            let at = u8::try_from(index).ok().filter(|at| (1..=3).contains(at)).ok_or_else(out_of_range)?;
            let (workbook, ThemePlace::Faces(heading)) = place(t)? else { return Err(geometry::type_mismatch()) };
            m.with_target(t, |_, _| Ok(part("ThemeFont", workbook, ThemePlace::Face(heading, at))))
        });
        handlers.on("ThemeColor", "ThemeColorSchemeIndex", Get, |m, t, _| {
            let (_, ThemePlace::Color(at)) = place(t)? else { return Err(geometry::type_mismatch()) };
            m.with_target(t, |_, _| Ok(AutoValue::I4(i32::from(at))))
        });
        handlers.on("ThemeColor", "RGB", Get, |m, t, _| {
            let (_, ThemePlace::Color(at)) = place(t)? else { return Err(geometry::type_mismatch()) };
            let rgb = u32::from_str_radix(&m.theme_of(t)?.colors[usize::from(at) - 1], 16).map_err(|_| out_of_range())?;
            Ok(AutoValue::I4(reverse_rgb(rgb) as i32))
        });
        handlers.on("ThemeColor", "RGB", Put, |m, t, c| {
            let (_, ThemePlace::Color(at)) = place(t)? else { return Err(geometry::type_mismatch()) };
            let rgb = u32::try_from(geometry::integer(c.arg(0))?).ok().filter(|rgb| *rgb <= 0x00FF_FFFF).ok_or_else(out_of_range)?;
            let mut theme = m.theme_of(t)?;
            theme.colors[usize::from(at) - 1] = format!("{:06X}", reverse_rgb(rgb));
            m.put_theme(theme)
        });
        handlers.on("ThemeFont", "Name", Get, |m, t, _| {
            let heading = latin(t)?;
            Ok(AutoValue::text(&m.theme_of(t)?.fonts[usize::from(!heading)]))
        });
        handlers.on("ThemeFont", "Name", Put, |m, t, c| {
            let heading = latin(t)?;
            let name = c.arg(0).as_text().filter(|name| !name.trim().is_empty()).ok_or_else(out_of_range)?;
            let mut theme = m.theme_of(t)?;
            theme.fonts[usize::from(!heading)] = name;
            m.put_theme(theme)
        });
        // The colors and typefaces of the file. DNA Calc keeps the effects of the workbook's own theme.
        handlers.on("Workbook", "ApplyTheme", Method, |m, t, c| {
            let [path] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let path = path.as_text().ok_or_else(geometry::type_mismatch)?;
            let failed = || AutoError::excel(1004, "Method 'ApplyTheme' of object '_Workbook' failed");
            let held = m.theme_of(t)?;
            let bytes = m.read_file(&path).ok_or_else(failed)?.map_err(|_| failed())?;
            let mut theme = calc_doc::theme_file(&bytes).filter(|theme| theme.colors.iter().all(|color| !color.is_empty())).ok_or_else(failed)?;
            for (font, held) in theme.fonts.iter_mut().zip(held.fonts) {
                if font.is_empty() {
                    *font = held;
                }
            }
            m.put_theme(theme)
        });
        for class in ["ThemeColorScheme", "ThemeFontScheme"] {
            handlers.on(class, "Load", Method, |m, t, c| {
                let path = c.arg(0).as_text().unwrap_or_default();
                let mut theme = m.theme_of(t)?;
                let missing = || AutoError::excel(-2_147_024_894, "The system cannot find the file specified.");
                let bytes = m.read_file(&path).ok_or_else(missing)??;
                let held = calc_doc::theme_file(&bytes).ok_or_else(out_of_range)?;
                if place(t)?.1 == ThemePlace::Colors {
                    if held.colors.iter().any(String::is_empty) {
                        return Err(out_of_range());
                    }
                    theme.colors = held.colors;
                } else {
                    if held.fonts.iter().any(String::is_empty) {
                        return Err(out_of_range());
                    }
                    theme.fonts = held.fonts;
                }
                m.put_theme(theme)
            });
        }
    }

    /// `Workbook.Colors`: the 56 colors that `ColorIndex` names, one of them or all in an array.
    fn register_palette(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        handlers.on("Workbook", "Colors", Get, |m, t, c| {
            let palette = m.palette_of(t)?;
            match c.args.as_slice() {
                [] | [AutoValue::Missing] => {
                    let values = palette.iter().map(|rgb| AutoValue::R8(f64::from(*rgb))).collect();
                    Ok(AutoValue::Array(Box::new(calc_object_model::AutoArray::vector(1, values))))
                }
                [index] => Ok(AutoValue::I4(palette[palette_index(index, "get")?] as i32)),
                _ => Err(geometry::bad_count()),
            }
        });
        handlers.on("Workbook", "Colors", Put, |m, t, c| {
            let mut palette = m.palette_of(t)?;
            let color = |value: &AutoValue| {
                u32::try_from(geometry::integer(value)?).ok().filter(|rgb| *rgb <= 0x00FF_FFFF).ok_or_else(|| no_colors("set"))
            };
            match c.args.as_slice() {
                [index, value] if !matches!(index, AutoValue::Missing) => palette[palette_index(index, "set")?] = color(value)?,
                [AutoValue::Array(all)] | [_, AutoValue::Array(all)] => {
                    for (held, value) in palette.iter_mut().zip(&all.values) {
                        *held = color(value)?;
                    }
                }
                _ => return Err(no_colors("set")),
            }
            m.put_palette(t, Some(palette.iter().map(|rgb| format!("{:06X}", reverse_rgb(*rgb))).collect()))
        });
        handlers.on("Workbook", "ResetColors", Method, |m, t, c| {
            no_args(c)?;
            m.put_palette(t, None)
        });
    }

    /// The palette as `RGB` gives colors.
    fn palette_of(&self, target: &ObjectRef) -> Result<Vec<u32>, AutoError> {
        let mut found = Vec::new();
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled("The palette inside a worksheet invocation", OWNER));
            };
            found = (8..64).map(|index| {
                let rgb = session.host().indexed_color(index).unwrap_or_default();
                // The file may have a value for the opacity before the color.
                let digits = rgb.trim_start_matches('#');
                reverse_rgb(u32::from_str_radix(digits.get(digits.len().saturating_sub(6)..).unwrap_or_default(), 16).unwrap_or(0))
            }).collect();
            Ok(AutoValue::Empty)
        })?;
        Ok(found)
    }

    fn put_palette(&self, target: &ObjectRef, colors: Option<Vec<String>>) -> Reply {
        self.with_target(target, |_, _| Ok(AutoValue::Empty))?;
        self.change_looks(StyleChange::Palette(colors))
    }

    fn theme_of(&self, target: &ObjectRef) -> Result<ThemeLooks, AutoError> {
        let mut found = None;
        self.with_target(target, |access, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled("The theme inside a worksheet invocation", OWNER));
            };
            found = Some(session.host().theme_looks());
            Ok(AutoValue::Empty)
        })?;
        found.ok_or_else(geometry::type_mismatch)
    }

    fn put_theme(&self, theme: ThemeLooks) -> Reply {
        self.change_looks(StyleChange::Theme(theme))
    }

    fn change_looks(&self, change: StyleChange) -> Reply {
        self.with_write(|session| {
            let change = change.clone();
            let receipt = session.execute(SessionCommand::Command(WorkbookCommand::StyleTable { change }));
            if let Some(error) = receipt.error {
                return Err(AutoError::not_modelled(format!("A change of the theme: {error:?}"), OWNER));
            }
            self.context_changed(session);
            Ok(AutoValue::Empty)
        })
    }
}

/// Whether the typeface is one of headings. Those for East Asian and complex scripts are not read.
fn latin(target: &ObjectRef) -> Result<bool, AutoError> {
    match place(target)?.1 {
        ThemePlace::Face(heading, 1) => Ok(heading),
        ThemePlace::Face(..) => Err(AutoError::not_modelled("A theme's typeface for other scripts", OWNER)),
        _ => Err(geometry::type_mismatch()),
    }
}
