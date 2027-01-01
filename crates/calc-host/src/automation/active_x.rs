//! What the sheet's file says of an ActiveX control beside the control's own state: the cell that keeps its value, the
//! cells of its list, whether it prints. A running control has the first two itself; here they are kept for the file, and
//! read where no control runs. (dc-3zb90)
use super::pivot_macros::boolean_arg;
use super::report::text_arg;
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_doc::{ActiveXPlace, SheetActiveXControl};

/// The classes of the controls that Excel's own tools put on a sheet.
const CLASSES: [(&str, &str); 12] = [
    ("8BD21D40-EC42-11CE-9E0D-00AA006002F3", "CheckBox"),
    ("8BD21D30-EC42-11CE-9E0D-00AA006002F3", "ComboBox"),
    ("D7053240-CE69-11CD-A777-00DD01143C57", "CommandButton"),
    ("6E182020-F460-11CE-9BCD-00AA00608E01", "Frame"),
    ("4C599241-6926-101B-9992-00000B65C6F9", "Image"),
    ("978C9E23-D4B0-11CE-BF2D-00AA003F40D0", "Label"),
    ("8BD21D20-EC42-11CE-9E0D-00AA006002F3", "ListBox"),
    ("8BD21D50-EC42-11CE-9E0D-00AA006002F3", "OptionButton"),
    ("DFD181E0-5E2F-11CE-A449-00AA004A803D", "ScrollBar"),
    ("79176FB0-B7F2-11CE-97EF-00AA006D2776", "SpinButton"),
    ("8BD21D10-EC42-11CE-9E0D-00AA006002F3", "TextBox"),
    ("8BD21D60-EC42-11CE-9E0D-00AA006002F3", "ToggleButton"),
];

/// The class ID and the short name of a class of the Forms library that a sheet can hold: `Forms.CheckBox.1`.
pub(super) fn forms_class(text: &str) -> Option<(&'static str, &'static str)> {
    let mut parts = text.split('.');
    let (library, name, version) = (parts.next()?, parts.next()?, parts.next());
    let known = library.eq_ignore_ascii_case("Forms") && matches!(version, None | Some("1")) && parts.next().is_none();
    CLASSES.into_iter().filter(|(_, own)| known && *own != "Frame").find(|(_, own)| own.eq_ignore_ascii_case(name))
}

/// What an `OLEObject` is in the file.
enum Kept {
    Control(Box<SheetActiveXControl>),
    /// An embedded object, with its class.
    Embedded(Option<String>),
}

/// Whether a control of the class `id` is linked to a cell, and whether it takes a list from cells. A class that Excel's
/// tools do not offer is given both.
fn cells_of_class(id: &str) -> (bool, bool) {
    let id = id.trim_matches(['{', '}']);
    match CLASSES.iter().find(|(own, _)| own.eq_ignore_ascii_case(id)).map(|(_, name)| *name) {
        Some("CommandButton" | "Frame" | "Image" | "Label") => (false, false),
        Some("ComboBox" | "ListBox") | None => (true, true),
        Some(_) => (true, false),
    }
}

/// Excel's answer for the cells of a control that has none.
fn without_cells(control: &SheetActiveXControl, member: &str) -> Result<(), AutoError> {
    let (linked, listed) = cells_of_class(control.class_id.as_deref().unwrap_or_default());
    match member {
        "LinkedCell" if !linked => Err(AutoError::excel(440, "Automation error")),
        "ListFillRange" if !listed => Err(AutoError::excel(440, "Automation error")),
        _ => Ok(()),
    }
}

fn unable(member: &str, kind: InvokeKind) -> AutoError {
    let verb = if kind == Get { "get" } else { "set" };
    AutoError::excel(1004, &format!("Unable to {verb} the {member} property of the OLEObject class"))
}

impl WorkbookAutomation {
    pub(super) fn register_active_x(handlers: &mut Handlers<Self>) {
        for member in ["LinkedCell", "ListFillRange", "PrintObject", "AutoLoad", "OLEType", "Enabled"] {
            handlers.on("OLEObject", member, Get, Self::kept_get);
        }
        for member in ["LinkedCell", "ListFillRange", "PrintObject", "AutoLoad"] {
            handlers.on("OLEObject", member, Put, Self::kept_put);
        }
        handlers.on("OLEObject", "Activate", Method, |m, t, c| {
            no_args(c)?;
            m.invoke_named(&m.ole_shape(t)?, "Select", Method, &[])
        });
        for member in ["PrintObject", "AutoLoad"] {
            handlers.on("OLEObjects", member, Get, |_, _, _| Err(AutoError::excel(1004, "Application-defined or object-defined error")));
            handlers.on("OLEObjects", member, Put, |m, t, c| {
                for object in m.members_of(t)? {
                    m.invoke_named(&object, &c.member.name, Put, &c.args)?;
                }
                Ok(AutoValue::Empty)
            });
        }
    }

    fn kept_control(&self, target: &ObjectRef) -> Result<Kept, AutoError> {
        let (id, class) = self.ole_object(target, |_, shape| (shape.id, shape.description.clone()))?;
        self.read_host(target, |session, sheet, _| {
            let controls = session.host().active_x_controls(sheet);
            let control = controls.into_iter().find(|control| control.id == id);
            Ok(control.map_or_else(|| Kept::Embedded(class.clone()), |control| Kept::Control(Box::new(control))))
        })
    }

    /// `Forms.CheckBox.1` of a control of the file, or the class of an embedded object.
    pub(super) fn kept_class(&self, target: &ObjectRef) -> Result<Option<String>, AutoError> {
        Ok(match self.kept_control(target)? {
            Kept::Embedded(class) => class,
            Kept::Control(control) => {
                let id = control.class_id.unwrap_or_default();
                let id = id.trim_matches(['{', '}']);
                CLASSES.iter().find(|(own, _)| own.eq_ignore_ascii_case(id)).map(|(_, name)| format!("Forms.{name}.1"))
            }
        })
    }

    fn kept_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let member = call.member.name.as_str();
        let control = match self.kept_control(target)? {
            Kept::Control(control) => control,
            // xlOLEEmbed
            Kept::Embedded(_) if member == "OLEType" => return Ok(AutoValue::I4(1)),
            Kept::Embedded(_) if member == "Enabled" => return Ok(AutoValue::Bool(true)),
            Kept::Embedded(_) if matches!(member, "LinkedCell" | "ListFillRange") => return Err(unable(member, Get)),
            Kept::Embedded(_) => return Err(AutoError::not_modelled(&format!("OLEObject.{member} of an embedded object"), "dc-3zb90")),
        };
        without_cells(&control, member)?;
        self.read_host(target, |session, sheet, _| {
            let host = session.host();
            let place = host.active_x_place(sheet, control.id);
            Ok(match member {
                "LinkedCell" => AutoValue::text(&host.active_x_cells(sheet, &control)[0]),
                "ListFillRange" => AutoValue::text(&host.active_x_cells(sheet, &control)[1]),
                "PrintObject" => AutoValue::Bool(place.and_then(|place| place.prints).unwrap_or(control.prints)),
                "AutoLoad" => AutoValue::Bool(place.and_then(|place| place.auto_load).unwrap_or(control.auto_load)),
                // xlOLEControl
                "OLEType" => AutoValue::I4(2),
                _ => return Err(AutoError::not_modelled("OLEObject.Enabled of a control that doesn't run", "dc-3zb90")),
            })
        })
    }

    fn kept_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let member = call.member.name.as_str();
        let Kept::Control(control) = self.kept_control(target)? else {
            if matches!(member, "LinkedCell" | "ListFillRange") {
                return Err(unable(member, Put));
            }
            return Err(AutoError::not_modelled(&format!("OLEObject.{member} of an embedded object"), "dc-3zb90"));
        };
        let (_, sheet, _) = Self::report_key(target)?;
        without_cells(&control, member)?;
        let (text, flag) = match member {
            "LinkedCell" | "ListFillRange" => (self.kept_address(target, &text_arg(call.arg(0))?)?, false),
            _ => (String::new(), boolean_arg(call)?),
        };
        self.with_write(|session| {
            self.guard_drawing_objects(session, sheet)?;
            let host = session.host();
            let mut place = host.active_x_place(sheet, control.id).cloned().unwrap_or_default();
            // Both are kept as of the same edits.
            let [cell, list] = host.active_x_cells(sheet, &control);
            let edits = host.axis_edit_count();
            place = ActiveXPlace {
                linked_cell: place.linked_cell.map(|_| cell),
                list_fill_range: place.list_fill_range.map(|_| list),
                edits,
                ..place
            };
            match member {
                "LinkedCell" => place.linked_cell = Some(text.clone()),
                "ListFillRange" => place.list_fill_range = Some(text.clone()),
                "PrintObject" => place.prints = Some(flag),
                _ => place.auto_load = Some(flag),
            }
            session.set_active_x_place(sheet, control.id, place);
            session.set_saved(false);
            Ok(AutoValue::Empty)
        })
    }

    /// An address as Excel keeps it for a control: `=h2` is H2, `'Data'!A1` is Data!A1. What names no cells, or cells in
    /// several areas, leaves the control without any, and no error says so.
    fn kept_address(&self, target: &ObjectRef, text: &str) -> Result<String, AutoError> {
        let text = text.strip_prefix('=').unwrap_or(text);
        if text.is_empty() || text.starts_with(' ') {
            return Ok(String::new());
        }
        let areas = self.cells_named(target, text).and_then(|cells| match cells {
            AutoValue::Object(cells) => self.invoke_named(&cells, "Areas", Get, &[]),
            _ => Err(geometry::type_mismatch()),
        });
        let count = areas.and_then(|areas| match areas {
            AutoValue::Object(areas) => self.invoke_named(&areas, "Count", Get, &[]),
            _ => Err(geometry::type_mismatch()),
        });
        if !matches!(count, Ok(AutoValue::I4(1))) {
            return Ok(String::new());
        }
        let (sheet, address) = text.rsplit_once('!').map_or((None, text), |(sheet, address)| (Some(sheet), address));
        let corner = |corner: &str| {
            let own = corner.trim_start_matches('$');
            let rest = own.trim_start_matches(|letter: char| letter.is_ascii_alphabetic());
            let digits = rest.trim_start_matches('$');
            own.len() - rest.len() <= 3 && (digits.is_empty() || digits.bytes().all(|byte| byte.is_ascii_digit()))
        };
        // A name keeps its letters as they are. It has no colon, and one corner without a row is a name.
        let cells = address.contains(':') || address.ends_with(|last: char| last.is_ascii_digit());
        let address = if cells && address.split(':').all(corner) { address.to_ascii_uppercase() } else { address.to_owned() };
        Ok(match sheet {
            Some(sheet) => {
                let plain = sheet.strip_prefix('\'').and_then(|sheet| sheet.strip_suffix('\''));
                let plain = plain.map_or_else(|| sheet.to_owned(), |sheet| sheet.replace("''", "'"));
                format!("{}!{address}", super::application::quoted_sheet(&plain))
            }
            None => address,
        })
    }

    /// The cells of an address, which is on the object's own sheet unless it names another.
    fn cells_named(&self, target: &ObjectRef, text: &str) -> Reply {
        let owner = if text.contains('!') {
            self.application()
        } else {
            let AutoValue::Object(sheet) = self.invoke_named(target, "Parent", Get, &[])? else { return Err(geometry::type_mismatch()) };
            sheet
        };
        self.invoke_named(&owner, "Range", Get, &[AutoValue::text(text)])
    }
}
