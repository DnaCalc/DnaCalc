//! `Interior.Gradient`: the gradient that fills cells, its angle or rectangle and its color stops. (dc-3zb90)
use super::interior::{cell_fill, color_bgr};
use super::*;
use calc_doc_model::{GradientFill, GradientStop, StyleColor};

/// `xlPatternLinearGradient` and `xlPatternRectangularGradient`.
pub(super) const LINEAR: i32 = 4000;
pub(super) const RECTANGULAR: i32 = 4001;
const RECTANGLE: [&str; 4] = ["RectangleLeft", "RectangleRight", "RectangleTop", "RectangleBottom"];

/// The gradient that `Interior.Pattern` begins with: from the background to the first accent.
pub(super) fn new_gradient(pattern: i32) -> GradientFill {
    let stop = |position: &str, theme: &str| GradientStop {
        position: Some(position.into()),
        color: Some(StyleColor { theme: Some(theme.into()), ..StyleColor::default() }),
    };
    GradientFill {
        kind: (pattern == RECTANGULAR).then(|| "path".into()),
        stops: vec![stop("0", "0"), stop("1", "4")],
        ..GradientFill::default()
    }
}

pub(super) fn pattern_of(gradient: &GradientFill) -> i32 {
    if gradient.kind.as_deref() == Some("path") { RECTANGULAR } else { LINEAR }
}

fn number(text: Option<&String>) -> f64 {
    text.and_then(|text| text.trim().parse().ok()).unwrap_or(0.)
}

/// A number as the file has it. Zero is what an attribute that is left out means.
fn written(value: f64) -> Option<String> {
    (value != 0.).then(|| value.to_string())
}

/// The place of a stop or a side, from 0 to 1.
fn asked(call: &Call<'_>) -> Result<f64, AutoError> {
    let value = crate::automation::report_draw::number(call.arg(0)).map_err(|_| format_error())?;
    if (0. ..=1.).contains(&value) { Ok(value) } else { Err(format_error()) }
}

impl WorkbookAutomation {
    pub(super) fn register_gradients(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put};
        handlers.on("Interior", "Gradient", Get, |m, t, c| {
            format_arity(c, 0)?;
            let Some(gradient) = m.gradient_of(t, c)? else { return Ok(AutoValue::Empty) };
            let class = if pattern_of(&gradient) == LINEAR { "LinearGradient" } else { "RectangularGradient" };
            m.gradient_part(t, class, 0)
        });
        for class in ["LinearGradient", "RectangularGradient"] {
            handlers.on(class, "ColorStops", Get, |m, t, c| {
                format_arity(c, 0)?;
                m.gradient_part(t, "ColorStops", 0)
            });
        }
        handlers.on("LinearGradient", "Degree", Get, |m, t, c| Ok(AutoValue::R8(number(m.gradient(t, c)?.degree.as_ref()))));
        handlers.on("LinearGradient", "Degree", Put, |m, t, c| {
            // Excel keeps every angle, also 361 or -45.
            let degree = crate::automation::report_draw::number(c.arg(0)).map_err(|_| format_error())?;
            m.change_cell_gradient(t, c, |gradient| {
                gradient.degree = written(degree);
                Ok(())
            })
        });
        for member in RECTANGLE {
            handlers.on("RectangularGradient", member, Get, |m, t, c| {
                let side = RECTANGLE.iter().position(|side| *side == c.member.name).ok_or_else(format_error)?;
                Ok(AutoValue::R8(number(m.gradient(t, c)?.rectangle[side].as_ref())))
            });
            handlers.on("RectangularGradient", member, Put, |m, t, c| {
                let side = RECTANGLE.iter().position(|side| *side == c.member.name).ok_or_else(format_error)?;
                let at = asked(c)?;
                m.change_cell_gradient(t, c, |gradient| {
                    gradient.rectangle[side] = written(at);
                    Ok(())
                })
            });
        }
        handlers.on("ColorStops", "Count", Get, |m, t, c| Ok(AutoValue::I4(m.gradient(t, c)?.stops.len() as i32)));
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("ColorStops", member, kind, |m, t, c| {
                let index = geometry::integer(c.arg(0))?;
                if index < 1 || index as usize > m.gradient(t, c)?.stops.len() {
                    return Err(AutoError::excel(9, "Subscript out of range"));
                }
                m.gradient_part(t, "ColorStop", index as i32)
            });
        }
        handlers.on("ColorStops", "Clear", Method, |m, t, c| {
            m.change_cell_gradient(t, c, |gradient| {
                gradient.stops.clear();
                Ok(())
            })
        });
        handlers.on("ColorStops", "Add", Method, |m, t, c| {
            let position = asked(c)?;
            // The stops stand in the order of their places.
            let index = m.gradient(t, c)?.stops.iter().filter(|stop| number(stop.position.as_ref()) <= position).count();
            m.change_cell_gradient(t, c, |gradient| {
                let color = Some(StyleColor { theme: Some("0".into()), ..StyleColor::default() });
                gradient.stops.insert(index.min(gradient.stops.len()), GradientStop { position: Some(position.to_string()), color });
                Ok(())
            })?;
            m.gradient_part(t, "ColorStop", index as i32 + 1)
        });
        handlers.on("ColorStop", "Delete", Method, |m, t, c| {
            let index = stop_index(t)?;
            m.change_cell_gradient(t, c, |gradient| {
                if index >= gradient.stops.len() {
                    return Err(format_error());
                }
                gradient.stops.remove(index);
                Ok(())
            })
        });
        for member in ["Position", "Color", "ThemeColor", "TintAndShade"] {
            handlers.on("ColorStop", member, Get, Self::color_stop_get);
            handlers.on("ColorStop", member, Put, Self::color_stop_put);
        }
    }

    fn color_stop_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let stop = self.gradient(target, call)?.stops.into_iter().nth(stop_index(target)?).ok_or_else(format_error)?;
        let color = stop.color.as_ref();
        Ok(match call.member.name.as_str() {
            "Position" => AutoValue::R8(number(stop.position.as_ref())),
            "TintAndShade" => AutoValue::R8(read_style_tint(color)?),
            "ThemeColor" => AutoValue::I4(read_theme_color(color).unwrap_or(0)),
            _ => {
                return self.with_target(target, |access, _| match access {
                    Access::Session(session, _) => color_bgr(session.host(), color, 0x00FF_FFFF).map(|value| super::color_number("Color", value)),
                    _ => Err(AutoError::not_modelled("ColorStop.Color inside a worksheet invocation", OWNER)),
                });
            }
        })
    }

    fn color_stop_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let index = stop_index(target)?;
        // The same readings and errors as the colors of `Interior` have.
        if call.member.name == "TintAndShade" && tint_value(call).is_err() {
            return Err(AutoError::excel(5, "Invalid procedure call or argument"));
        }
        let patch = if call.member.name == "Position" { None } else { Some(super::interior::parse_interior_patch(call)?) };
        let position = if patch.is_none() { Some(asked(call)?) } else { None };
        self.change_cell_gradient(target, call, |gradient| {
            let stop = gradient.stops.get_mut(index).ok_or_else(format_error)?;
            if let Some(position) = position {
                stop.position = Some(position.to_string());
            }
            if let Some(patch) = &patch {
                if let Some(color) = &patch.color {
                    stop.color = color.style().map_err(|_| format_error())?;
                }
                if let Some(tint) = patch.tint {
                    crate::format::apply_color_tint(stop.color.as_mut(), tint).map_err(|_| format_error())?;
                }
            }
            // The stops stand in the order of their places. (A stop that moves past another is another number from then on.)
            gradient.stops.sort_by(|a, b| number(a.position.as_ref()).total_cmp(&number(b.position.as_ref())));
            Ok(())
        })
    }

    /// The gradient, a part of it or one of its stops, over the same cells.
    fn gradient_part(&self, target: &ObjectRef, class: &'static str, edge: i32) -> Reply {
        if let ObjectKey::Style { workbook, index } | ObjectKey::StyleEdge { workbook, index, .. } = target.key {
            return Ok(AutoValue::Object(object(class, ObjectKey::StyleEdge { workbook, index, edge })));
        }
        self.with_range(target, |access, _, range, _| {
            let reference = self.retain_range(access, range)?;
            Ok(AutoValue::Object(object(class, ObjectKey::RangeEdge { reference, edge })))
        })
    }

    /// The gradient of the cells, where all have the same.
    pub(super) fn gradient_of(&self, target: &ObjectRef, call: &Call<'_>) -> Result<Option<GradientFill>, AutoError> {
        if let ObjectKey::Style { index, .. } | ObjectKey::StyleEdge { index, .. } = target.key {
            let mut found = None;
            self.with_write(|session| {
                let styles = session.host().styles();
                let format = styles.cell_styles.get(self.resolve_style_pos(styles, index)?).and_then(|style| styles.cell_style_formats.get(style.xf_id as usize));
                found = format.and_then(|format| styles.fills.get(format.fill_id? as usize)?.gradient.clone());
                Ok(AutoValue::Empty)
            })?;
            return Ok(found);
        }
        if !matches!(target.key, ObjectKey::RangeFormat(_) | ObjectKey::RangeEdge { .. }) {
            return Err(AutoError::not_modelled(format!("{} away from the cells of a range", call.label()), OWNER));
        }
        let mut found = None;
        self.with_range(target, |access, _, range, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(format!("{} inside a worksheet invocation", call.label()), OWNER));
            };
            let host = session.host();
            let mut cells = format_samples(host, range.areas()).map_err(|r| AutoError::not_modelled(r, OWNER))?.into_iter();
            let mut gradient = |at| Ok::<_, AutoError>(cell_fill(host, host.cell_style(at))?.and_then(|fill| fill.gradient.clone()));
            found = cells.next().map(&mut gradient).transpose()?.flatten();
            for at in cells {
                if found.is_some() && gradient(at)? != found {
                    found = None;
                }
            }
            Ok(AutoValue::Empty)
        })?;
        Ok(found)
    }

    fn gradient(&self, target: &ObjectRef, call: &Call<'_>) -> Result<GradientFill, AutoError> {
        self.gradient_of(target, call)?.ok_or_else(format_error)
    }

    fn change_cell_gradient(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        change: impl Fn(&mut GradientFill) -> Result<(), AutoError>,
    ) -> Reply {
        let mut gradient = self.gradient(target, call)?;
        change(&mut gradient)?;
        if let ObjectKey::StyleEdge { index, .. } = target.key {
            let patch = crate::InteriorPatch { gradient: Some(gradient), ..Default::default() };
            return self.change_style(call, index, |index| crate::StyleChange::Interior { index, patch: patch.clone() });
        }
        self.mutate_format_areas(target, call, OWNER, |_, range| {
            Ok(SessionCommand::Command(WorkbookCommand::FormatCells {
                areas: range.areas().to_vec(),
                patch: FormatPatch {
                    interior: Some(crate::InteriorPatch { gradient: Some(gradient.clone()), ..Default::default() }),
                    ..Default::default()
                },
            }))
        })
    }
}

fn stop_index(target: &ObjectRef) -> Result<usize, AutoError> {
    match target.key {
        ObjectKey::RangeEdge { edge, .. } | ObjectKey::StyleEdge { edge, .. } if edge > 0 => Ok(edge as usize - 1),
        _ => Err(format_error()),
    }
}
