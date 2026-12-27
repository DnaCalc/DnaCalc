//! What is done with all charts or all embedded objects of a sheet at once, with several shapes, and with one embedded
//! object or ActiveX control as a drawing (dc-3zb90).
use super::object_sets::mixed;
use super::report::report;
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_object_model::{Handler, ReportItem};

/// What several shapes answer together, and what is set on each of them.
const SHARED: [(&str, bool); 4] = [("ShapeStyle", true), ("BackgroundStyle", true), ("ConnectionSiteCount", false), ("HasTextFrame", false)];

fn same(one: &AutoValue, other: &AutoValue) -> bool {
    format!("{one:?}") == format!("{other:?}")
}

fn no_args(call: &Call<'_>) -> Result<(), AutoError> {
    if call.args.is_empty() { Ok(()) } else { Err(geometry::bad_count()) }
}

impl WorkbookAutomation {
    pub(super) fn register_collections(handlers: &mut Handlers<Self>) {
        let descriptor = calc_object_model::Descriptor::get();
        let mut on = |interface: &str, member: &str, kind: InvokeKind, handler: Handler<Self>| {
            if descriptor.id(interface).is_some_and(|id| descriptor.member(descriptor.default_interface(id), member, kind).is_some()) {
                handlers.on(interface, member, kind, handler);
            }
        };
        for (member, set) in SHARED {
            on("ShapeRange", member, Get, |m, t, c| {
                no_args(c)?;
                let mut held: Option<AutoValue> = None;
                for shape in m.ranged(t)? {
                    let own = m.invoke_named(&shape, &c.member.name, Get, &[])?;
                    if held.as_ref().is_some_and(|first| !same(first, &own)) {
                        return mixed(&own);
                    }
                    held = Some(own);
                }
                held.ok_or_else(|| AutoError::excel(424, "Object required"))
            });
            if set {
                on("ShapeRange", member, Put, |m, t, c| m.each_shape(t, c, Put));
            }
        }
        // The first of several is the one whose look is taken.
        on("ShapeRange", "PickUp", Method, |m, t, c| {
            let index = calc_object_model::AutoValue::I4(1);
            let AutoValue::Object(first) = m.invoke_named(t, "Item", Method, &[index])? else { return Err(geometry::type_mismatch()) };
            m.invoke_named(&first, "PickUp", Method, &c.args)
        });
        on("ShapeRange", "Apply", Method, |m, t, c| m.each_shape(t, c, Method));
        for part in ["Glow", "SoftEdge", "Reflection"] {
            on("ShapeRange", part, Get, |m, t, c| {
                no_args(c)?;
                m.part_of_shapes(t, &c.member.name)
            });
        }

        // One embedded object or control is a shape too.
        for member in ["Delete", "Copy", "Cut", "Duplicate", "Select"] {
            on("OLEObject", member, Method, |m, t, c| m.invoke_named(&m.ole_shape(t)?, &c.member.name, Method, &c.args));
        }
        for member in ["BringToFront", "SendToBack"] {
            on("OLEObject", member, Method, |m, t, c| {
                no_args(c)?;
                let back = i32::from(c.member.name == "SendToBack");
                m.invoke_named(&m.ole_shape(t)?, "ZOrder", Method, &[AutoValue::I4(back)])
            });
        }
        on("OLEObject", "ZOrder", Get, |m, t, c| {
            no_args(c)?;
            m.invoke_named(&m.ole_shape(t)?, "ZOrderPosition", Get, &[])
        });
        for member in ["Left", "Top", "Width", "Height", "Visible", "Placement", "Locked", "Name"] {
            on("OLEObject", member, Put, |m, t, c| {
                if c.member.name == "Placement" && !matches!(c.args.first().map(geometry::integer).transpose()?, Some(1..=3)) {
                    return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
                }
                m.invoke_named(&m.ole_shape(t)?, &c.member.name, Put, &c.args)
            });
        }

        // All of them at once.
        for member in ["Left", "Top", "Width", "Height", "Visible", "Placement", "Locked"] {
            on("OLEObjects", member, Put, |m, t, c| {
                for object in m.members_of(t)? {
                    m.invoke_named(&object, &c.member.name, Put, &c.args)?;
                }
                Ok(AutoValue::Empty)
            });
        }
        for member in ["Delete", "BringToFront", "SendToBack"] {
            on("OLEObjects", member, Method, |m, t, c| {
                no_args(c)?;
                let mut objects = m.members_of(t)?;
                // They keep their order among each other.
                if c.member.name == "SendToBack" {
                    objects.reverse();
                }
                for object in objects {
                    m.invoke_named(&object, &c.member.name, Method, &[])?;
                }
                Ok(AutoValue::Bool(true))
            });
        }
        for collection in ["ChartObjects", "OLEObjects"] {
            on(collection, "ShapeRange", Get, |m, t, c| {
                no_args(c)?;
                m.shapes_of_set(t)
            });
            on(collection, "Select", Method, |m, t, c| {
                let AutoValue::Object(shapes) = m.shapes_of_set(t)? else { return Err(geometry::type_mismatch()) };
                m.invoke_named(&shapes, "Select", Method, &c.args)?;
                Ok(AutoValue::Bool(true))
            });
        }
    }

    fn each_shape(&self, target: &ObjectRef, call: &Call<'_>, kind: InvokeKind) -> Reply {
        for shape in self.ranged(target)? {
            self.invoke_named(&shape, &call.member.name, kind, &call.args)?;
        }
        Ok(AutoValue::Empty)
    }

    /// The objects of `ChartObjects` or `OLEObjects`, as they are when the call starts.
    pub(super) fn members_of(&self, target: &ObjectRef) -> Result<Vec<ObjectRef>, AutoError> {
        let AutoValue::I4(count) = self.invoke_named(target, "Count", Get, &[])? else { return Err(geometry::type_mismatch()) };
        (1..=count).map(|at| match self.invoke_named(target, "Item", Method, &[AutoValue::I4(at)])? {
            AutoValue::Object(object) => Ok(object),
            _ => Err(geometry::type_mismatch()),
        }).collect()
    }

    fn shapes_of_set(&self, target: &ObjectRef) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let mut items = Vec::new();
        for object in self.members_of(target)? {
            let AutoValue::Object(shape) = self.invoke_named(&object, "ShapeRange", Get, &[])? else { return Err(geometry::type_mismatch()) };
            if let ReportItem::ShapeRange(own) = Self::report_key(&shape)?.2 {
                items.extend(own);
            }
        }
        if items.is_empty() {
            return Err(AutoError::excel(1004, "The item with the specified name wasn't found."));
        }
        Ok(report(workbook, sheet, "ShapeRange", ReportItem::ShapeRange(items)))
    }
}
