//! `Application.FindFormat` and `Application.ReplaceFormat` (dc-3zb90): the format that `Range.Find` and `Range.Replace`
//! look for and give. What a program asks is kept as the members it set. A cell has the format when each of them reads the
//! same of the cell, and gets it when each of them is set there, so this knows no format of its own.
use super::chart_parts::one;
use super::ownership::class_name;
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_object_model::SoughtPart;

const FORMATS: &str = "dc-3zb90";
/// Members that say the same thing in another way: the last one that was set counts.
const COLOURS: [&str; 3] = ["Color", "ColorIndex", "ThemeColor"];

fn sought(replace: bool, class: &str, part: SoughtPart) -> Reply {
    Ok(AutoValue::Object(object(class, ObjectKey::SoughtFormat(replace, part))))
}

/// Whether a member of a cell reads as it was asked for.
fn reads_as(held: &AutoValue, asked: &AutoValue) -> bool {
    let number = |value: &AutoValue| match value {
        AutoValue::Bool(on) => Some(if *on { -1.0 } else { 0.0 }),
        other => super::report_draw::number(other).ok(),
    };
    match (held, asked) {
        (AutoValue::Null | AutoValue::Empty, _) => false,
        (AutoValue::Text(_), _) | (_, AutoValue::Text(_)) => match (held.as_text(), asked.as_text()) {
            (Some(held), Some(asked)) => held.eq_ignore_ascii_case(&asked),
            _ => false,
        },
        _ => number(held).is_some_and(|held| number(asked).is_some_and(|asked| (held - asked).abs() < 1e-6)),
    }
}

impl WorkbookAutomation {
    pub(super) fn register_sought_formats(handlers: &mut Handlers<Self>) {
        handlers.on("Application", "FindFormat", Get, |_, _, c| no_args(c).and_then(|()| sought(false, "CellFormat", SoughtPart::Itself)));
        handlers.on("Application", "ReplaceFormat", Get, |_, _, c| no_args(c).and_then(|()| sought(true, "CellFormat", SoughtPart::Itself)));
    }

    /// The members of the two formats and of what is in them. `Font`, `Interior` and `Borders` serve cells as well.
    pub(super) fn sought_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::SoughtFormat(replace, part) = target.key else { return None };
        Some(self.sought_reply(target, call, replace, part))
    }

    fn sought_reply(&self, target: &ObjectRef, call: &Call<'_>, replace: bool, part: SoughtPart) -> Reply {
        let formats = &self.runtime().app.sought_formats;
        let member = call.member.name.as_str();
        match (class_name(target), member, call.member.invoke) {
            (_, "Application", _) => self.owned_application(target, call),
            (_, "Creator", _) => self.owned_creator(target, call),
            (_, "Parent", _) => match part {
                SoughtPart::Itself => self.owned_application(target, call),
                SoughtPart::Border(_) => sought(replace, "Borders", SoughtPart::Borders),
                _ => sought(replace, "CellFormat", SoughtPart::Itself),
            },
            ("CellFormat", "Font", Get) => no_args(call).and_then(|()| sought(replace, "Font", SoughtPart::Font)),
            ("CellFormat", "Interior", Get) => no_args(call).and_then(|()| sought(replace, "Interior", SoughtPart::Interior)),
            // `Borders(xlEdgeTop)` arrives as an argument of the property.
            ("CellFormat", "Borders", Get) if call.args.is_empty() => sought(replace, "Borders", SoughtPart::Borders),
            ("CellFormat" | "Borders", "Borders" | "Item" | "_Default", Get) => {
                let edge = geometry::integer(one(call)?)?;
                if !(5..=12).contains(&edge) {
                    return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
                }
                sought(replace, "Border", SoughtPart::Border(edge as i32))
            }
            ("CellFormat", "Clear", Method) => {
                no_args(call)?;
                formats.borrow_mut()[usize::from(replace)].clear();
                Ok(AutoValue::Empty)
            }
            (_, _, Get) => {
                no_args(call)?;
                let held = formats.borrow();
                let find = |member: &str| held[usize::from(replace)].iter().rev().find(|(at, name, _)| *at == part && name == member);
                let asked = find(member);
                // What follows from another member (Excel 16.0.20729). A new format has a colour, not Null, for the inside.
                match (part, member) {
                    (SoughtPart::Interior, "Color") if asked.is_none() && COLOURS.iter().all(|own| find(own).is_none()) => return Ok(AutoValue::R8(0.0)),
                    (SoughtPart::Interior | SoughtPart::Font, "ColorIndex") if asked.is_none() => {
                        if let Some((_, _, colour)) = find("Color") {
                            return Ok(AutoValue::I4(super::chart_format::palette_index(&super::chart_elements::color_text(colour)?)?));
                        }
                    }
                    (SoughtPart::Font, "Bold" | "Italic") if asked.is_none() => {
                        if let Some((_, _, AutoValue::Text(style))) = find("FontStyle") {
                            return Ok(AutoValue::Bool(style.to_string_lossy().contains(member)));
                        }
                    }
                    _ => {}
                }
                Ok(asked.map_or(AutoValue::Null, |(_, _, value)| value.clone()))
            }
            (_, _, Put) => {
                let value = one(call)?.clone();
                let mut held = formats.borrow_mut();
                let held = &mut held[usize::from(replace)];
                held.retain(|(at, name, _)| {
                    *at != part || name != member && !(COLOURS.contains(&member) && (COLOURS.contains(&name.as_str()) || name == "TintAndShade"))
                });
                // A null asks for nothing.
                if !matches!(value, AutoValue::Null) {
                    held.push((part, member.to_owned(), value));
                }
                Ok(AutoValue::Empty)
            }
            _ => Err(AutoError::not_modelled(format!("{} of a format to find", call.label()), FORMATS)),
        }
    }

    /// The object of the cells that a part of the format stands for.
    fn sought_part_of(&self, cells: &ObjectRef, part: SoughtPart) -> Result<ObjectRef, AutoError> {
        let get = |of: &ObjectRef, member: &str, args: &[AutoValue]| match self.invoke_named(of, member, Get, args)? {
            AutoValue::Object(found) => Ok(found),
            _ => Err(geometry::type_mismatch()),
        };
        match part {
            SoughtPart::Itself => Ok(cells.clone()),
            SoughtPart::Font => get(cells, "Font", &[]),
            SoughtPart::Interior => get(cells, "Interior", &[]),
            SoughtPart::Borders => get(cells, "Borders", &[]),
            SoughtPart::Border(edge) => get(&get(cells, "Borders", &[])?, "Item", &[AutoValue::I4(edge)]),
        }
    }

    fn cells_beside(&self, target: &ObjectRef, area: GridArea) -> Result<ObjectRef, AutoError> {
        match self.with_target(target, |access, _| self.acquire(access, &ReferenceLike::area(area), RangeAxis::Cells))? {
            AutoValue::Object(cells) => Ok(cells),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// Whether the cell has what `FindFormat` asks for.
    pub(super) fn has_sought_format(&self, target: &ObjectRef, at: CellKey) -> Result<bool, AutoError> {
        let asked = self.runtime().app.sought_formats.borrow()[0].clone();
        if asked.is_empty() {
            return Ok(true);
        }
        let cell = self.cells_beside(target, GridArea::cell(at))?;
        for (part, member, value) in &asked {
            if !reads_as(&self.invoke_named(&self.sought_part_of(&cell, *part)?, member, Get, &[])?, value) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Gives the cells what `ReplaceFormat` asks for.
    pub(super) fn give_sought_format(&self, target: &ObjectRef, areas: &[GridArea]) -> Result<(), AutoError> {
        let asked = self.runtime().app.sought_formats.borrow()[1].clone();
        for area in areas {
            let cells = self.cells_beside(target, *area)?;
            for (part, member, value) in &asked {
                self.invoke_named(&self.sought_part_of(&cells, *part)?, member, Put, std::slice::from_ref(value))?;
            }
        }
        Ok(())
    }
}
