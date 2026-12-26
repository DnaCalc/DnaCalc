//! Small members that recorded macros and add-ins use every day and that need no part of the model of their own (dc-3zb90).
use super::chart_parts::one;
use super::report_draw::number;
use super::*;
use InvokeKind::{Get, Method};

/// The row headings and the column headings of a new window, and what stands above them, in pixels at 96 dpi.
const HEADINGS: (f64, f64) = (26.0, 20.0);

impl WorkbookAutomation {
    pub(super) fn register_everyday(handlers: &mut Handlers<Self>) {
        // Tracer arrows and circles are not drawn here, so there are none to clear.
        for member in ["ClearArrows", "ClearCircles"] {
            handlers.on("Worksheet", member, Method, |m, t, c| {
                no_args(c)?;
                m.with_target(t, |_, _| Ok(AutoValue::Empty))
            });
        }
        // A point of the sheet on the screen, as the window stands for this program: scrolled to its first cell shown.
        for member in ["PointsToScreenPixelsX", "PointsToScreenPixelsY"] {
            handlers.on("Window", member, Method, |m, t, c| {
                let points = number(one(c)?)?;
                let across = c.member.name.ends_with('X');
                let read = |name: &str| m.invoke_named(t, name, Get, &[]).and_then(|value| number(&value));
                let (corner, first, headings) = if across { ("Left", "ScrollColumn", HEADINGS.0) } else { ("Top", "ScrollRow", HEADINGS.1) };
                let (from, zoom, start) = (read(corner)?, read("Zoom")? / 100.0, read(first)? as u32);
                let AutoValue::Object(sheet) = m.invoke_named(t, "ActiveSheet", Get, &[])? else { return Err(geometry::type_mismatch()) };
                let ObjectKey::Worksheet { sheet: id, .. } = sheet.key else { return Err(geometry::type_mismatch()) };
                let mut hidden = 0.0;
                m.with_target(&sheet, |access, _| {
                    let corner = Self::session_of(access, c)?.host().cell_corner(id, if across { 1 } else { start }, if across { start } else { 1 });
                    hidden = if across { corner.0 } else { corner.1 };
                    Ok(AutoValue::Empty)
                })?;
                Ok(AutoValue::I4((from / 0.75 + headings + (points - hidden) * zoom / 0.75).round() as i32))
            });
        }
        // Brings a rectangle, in points, to the top left of the window, or to its bottom right with Start:=False.
        handlers.on("Window", "ScrollIntoView", Method, |m, t, c| {
            if !(4..=5).contains(&c.args.len()) {
                return Err(geometry::bad_count());
            }
            let [left, top] = [number(c.arg(0))?, number(c.arg(1))?];
            let [_, _] = [number(c.arg(2))?, number(c.arg(3))?];
            if matches!(c.arg(4), AutoValue::Bool(false)) {
                return Err(AutoError::not_modelled("Window.ScrollIntoView with Start:=False", "dc-3zb90"));
            }
            let AutoValue::Object(sheet) = m.invoke_named(t, "ActiveSheet", Get, &[])? else { return Err(geometry::type_mismatch()) };
            let ObjectKey::Worksheet { sheet: id, .. } = sheet.key else { return Err(geometry::type_mismatch()) };
            let mut to = (1, 1);
            m.with_target(&sheet, |access, _| {
                let point = Self::session_of(access, c)?.host().point_at(id, left.max(0.0), top.max(0.0));
                to = (point.row as i32 + 1, point.column as i32 + 1);
                Ok(AutoValue::Empty)
            })?;
            m.invoke_named(t, "ScrollRow", InvokeKind::Put, &[AutoValue::I4(to.0)])?;
            m.invoke_named(t, "ScrollColumn", InvokeKind::Put, &[AutoValue::I4(to.1)])
        });
        // The visible names with what they stand for, in two columns from the first cell on.
        handlers.on("Range", "ListNames", Method, |m, t, c| {
            no_args(c)?;
            let object = |of: &ObjectRef, member: &str, kind, args: &[AutoValue]| match m.invoke_named(of, member, kind, args)? {
                AutoValue::Object(object) => Ok(object),
                _ => Err(busy()),
            };
            let sheet = object(t, "Worksheet", Get, &[])?;
            let names = object(&object(&sheet, "Parent", Get, &[])?, "Names", Get, &[])?;
            let count = geometry::integer(&m.invoke_named(&names, "Count", Get, &[])?)? as i32;
            let mut rows = Vec::new();
            for at in 1..=count {
                let name = object(&names, "Item", Method, &[AutoValue::I4(at)])?;
                if matches!(m.invoke_named(&name, "Visible", Get, &[])?, AutoValue::Bool(true)) {
                    let text = |member: &str| Ok::<_, AutoError>(m.invoke_named(&name, member, Get, &[])?.as_text().unwrap_or_default());
                    rows.push((text("Name")?, text("RefersTo")?));
                }
            }
            rows.sort_by_key(|(name, _)| name.to_lowercase());
            let first = object(t, "Cells", Get, &[AutoValue::I4(1), AutoValue::I4(1)]).or_else(|_| object(t, "Item", Get, &[AutoValue::I4(1), AutoValue::I4(1)]))?;
            for (at, (name, refers)) in rows.into_iter().enumerate() {
                for (column, words) in [name, format!("'{refers}")].into_iter().enumerate() {
                    let cell = object(&first, "Offset", Get, &[AutoValue::I4(at as i32), AutoValue::I4(column as i32)])?;
                    m.invoke_named(&cell, "Value", InvokeKind::Put, &[AutoValue::text(&words)])?;
                }
            }
            Ok(AutoValue::Bool(true))
        });
        // How far the frozen part reaches, in points.
        for member in ["SplitHorizontal", "SplitVertical"] {
            handlers.on("Window", member, Get, |m, t, c| {
                no_args(c)?;
                let across = c.member.name == "SplitHorizontal";
                let AutoValue::Object(sheet) = m.invoke_named(t, "ActiveSheet", Get, &[])? else { return Err(geometry::type_mismatch()) };
                let ObjectKey::Worksheet { sheet: id, .. } = sheet.key else { return Err(geometry::type_mismatch()) };
                let bands = number(&m.invoke_named(t, if across { "SplitColumn" } else { "SplitRow" }, Get, &[])?)? as u32;
                m.with_target(&sheet, |access, _| {
                    let corner = Self::session_of(access, c)?.host().cell_corner(id, if across { 1 } else { bands + 1 }, if across { bands + 1 } else { 1 });
                    Ok(AutoValue::R8(if across { corner.0 } else { corner.1 } + 0.0))
                })
            });
        }
        for member in ["DefaultTableStyle", "DefaultPivotTableStyle"] {
            handlers.on("Workbook", member, Get, |m, t, c| {
                no_args(c)?;
                m.with_target(t, |access, _| {
                    let styles = Self::session_of(access, c)?.host().styles();
                    let held = styles.table_styles.as_ref();
                    let (held, own) = if c.member.name == "DefaultTableStyle" {
                        (held.and_then(|held| held.default_table_style.as_deref()), "TableStyleMedium2")
                    } else {
                        (held.and_then(|held| held.default_pivot_style.as_deref()), "PivotStyleLight16")
                    };
                    Ok(AutoValue::text(held.unwrap_or(own)))
                })
            });
        }
    }
}
