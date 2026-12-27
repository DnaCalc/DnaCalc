//! `OLEObjects.Add` with a `ClassType`: a control that an add-in puts on a sheet while the program runs, such as the one in
//! which PyXLL shows web pages. The sheet gets a drawing object for its place, which a save leaves out; the program shows
//! the control's window there ([`calc_object_model::sheet_controls`]).
use super::report::report;
use super::*;
use crate::{Points, ShapeChange, WorkbookCommand};
use InvokeKind::{Get, Method};
use calc_object_model::ReportItem;
use calc_object_model::sheet_controls::SheetControlHost;

/// A control on a sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedControl {
    /// Its number with the [`SheetControlHost`].
    pub control: u64,
    pub workbook: u64,
    pub sheet: SheetId,
    /// The number of its drawing object.
    pub shape: u32,
}

#[derive(Default)]
pub(super) struct SheetControls {
    host: RefCell<Option<Rc<dyn SheetControlHost>>>,
    placed: RefCell<Vec<PlacedControl>>,
}

impl HostRuntime {
    /// Who makes the controls that add-ins put on sheets. Without it `OLEObjects.Add` is refused.
    pub fn set_sheet_control_host(&self, host: Option<Rc<dyn SheetControlHost>>) {
        self.controls.host.replace(host);
    }

    pub fn placed_controls(&self) -> Vec<PlacedControl> {
        self.controls.placed.borrow().clone()
    }

    /// The object of `control` is gone, or its workbook: the control ends.
    pub fn end_control(&self, control: u64) {
        self.controls.placed.borrow_mut().retain(|placed| placed.control != control);
        let host = self.controls.host.borrow().clone();
        if let Some(host) = host {
            host.end(control);
        }
    }
}

/// `CommandButton` of `Forms.CommandButton.1`: what Excel numbers the names of controls by.
fn short(class: &str) -> &str {
    let mut parts = class.split('.');
    let first = parts.next().unwrap_or(class);
    parts.next().filter(|part| !part.is_empty()).unwrap_or(first)
}

impl WorkbookAutomation {
    pub(super) fn register_sheet_controls(handlers: &mut Handlers<Self>) {
        handlers.on("OLEObjects", "Add", Method, Self::ole_objects_add);
        // The same by the drawing objects, with the same arguments. The answer is the control's shape.
        handlers.on("Shapes", "AddOLEObject", Method, |m, t, c| {
            if m.actor() != Actor::Macro {
                return Err(not_modelled("Shapes.AddOLEObject"));
            }
            let made = m.add_active_x(t, c)?;
            let AutoValue::Object(made) = &made else { return Ok(made) };
            Ok(AutoValue::Object(m.ole_shape(made)?))
        });
        handlers.on("OLEObject", "Object", Get, |m, t, c| {
            no_args(c)?;
            let (host, placed) = m.placed_control(t)?;
            host.object(placed.control)
        });
        handlers.on("OLEObject", "progID", Get, |m, t, c| {
            no_args(c)?;
            let class = match m.ole_object(t, |_, shape| shape.control.clone())? {
                None => m.kept_class(t)?,
                placed => placed,
            };
            class.map(|class| AutoValue::text(&class)).ok_or_else(|| not_modelled("OLEObject.progID"))
        });
    }

    fn placed_control(&self, target: &ObjectRef) -> Result<(Rc<dyn SheetControlHost>, PlacedControl), AutoError> {
        let (workbook, sheet, item) = Self::report_key(target)?;
        let controls = &self.runtime().controls;
        let placed = match item {
            ReportItem::PlacedControl(shape) => {
                let placed = controls.placed.borrow();
                placed.iter().find(|one| (one.workbook, one.sheet, one.shape) == (workbook, sheet, shape)).copied()
            }
            _ => None,
        };
        let host = controls.host.borrow().clone();
        host.zip(placed).ok_or_else(|| not_modelled("OLEObject.Object of a control of the file"))
    }

    /// `OLEObjects.Add(ClassType, Filename, Link, DisplayAsIcon, IconFileName, IconIndex, IconLabel, Left, Top, Width, Height)`.
    fn ole_objects_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        if self.actor() == Actor::Macro {
            return self.add_active_x(target, call);
        }
        let host = self.runtime().controls.host.borrow().clone();
        // A macro of a workbook could load any control of this computer so.
        let (Some(host), AutoValue::Text(class), Actor::Face) = (host, call.arg(0), self.actor()) else {
            return Err(not_modelled("OLEObjects.Add"));
        };
        let given = |at: usize| !matches!(call.arg(at), AutoValue::Missing | AutoValue::Empty);
        if given(1) {
            return Err(not_modelled("OLEObjects.Add with a file"));
        }
        let place = place_of(call)?;
        let class = class.to_string_lossy();
        // First the control, which can fail for any reason of its own.
        let control = host.create(&class)?;
        let [left, top, width, height] = place.map(Points::new);
        let mut shape = None;
        let added = self.command(call, |session| {
            self.guard_drawing_objects(session, sheet)?;
            shape = Some(Self::next_shape(session, target)?.0);
            let name = free_name(session, sheet, short(&class));
            let change = ShapeChange::AddControl { class: class.clone(), name, left, top, width, height };
            Ok(WorkbookCommand::Shape { sheet, revision: session.host().revision().get(), change })
        });
        let (Ok(_), Some(shape)) = (&added, shape) else {
            host.end(control);
            return added.and(Err(AutoError::excel(1004, "Cannot insert object.")));
        };
        self.runtime().controls.placed.borrow_mut().push(PlacedControl { control, workbook, sheet, shape });
        Ok(report(workbook, sheet, "OLEObject", ReportItem::PlacedControl(shape)))
    }

    /// The same by a macro: a control of the Forms library, which the workbook keeps. The macro's host makes the running
    /// one (calc-vba projection.rs).
    fn add_active_x(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        if (1..7).any(|at| !matches!(call.arg(at), AutoValue::Missing | AutoValue::Empty | AutoValue::Bool(false))) {
            return Err(not_modelled("OLEObjects.Add with a file or an icon"));
        }
        let class = match call.arg(0) {
            // With its version only.
            AutoValue::Text(class) => Some(class.to_string_lossy()).filter(|class| class.ends_with(".1")).and_then(|class| super::active_x::forms_class(&class)),
            _ => None,
        };
        let Some((class_id, short)) = class else {
            return Err(match call.arg(0) {
                AutoValue::Missing | AutoValue::Empty => AutoError::excel(1004, "Add method of OLEObjects class failed"),
                AutoValue::Text(class) if class.to_string_lossy().to_ascii_lowercase().starts_with("forms.") && !KNOWN_ONLY.iter()
                    .any(|known| class.to_string_lossy().split('.').nth(1).is_some_and(|name| name.eq_ignore_ascii_case(known))) =>
                    AutoError::excel(1004, "Cannot insert object."),
                _ => not_modelled("OLEObjects.Add of this class"),
            });
        };
        let [left, top, width, height] = self.control_place(call, short)?.map(Points::new);
        let mut id = 0;
        self.command(call, |session| {
            self.guard_drawing_objects(session, sheet).map_err(|_| AutoError::excel(1004, "Cannot insert object."))?;
            id = session.host().next_active_x_id(sheet);
            let name = free_name(session, sheet, short);
            let change = ShapeChange::AddActiveX { id, name, left, top, width, height };
            Ok(WorkbookCommand::Shape { sheet, revision: session.host().revision().get(), change })
        })?;
        self.with_write(|session| {
            let anchor = session.host().shapes(sheet).iter().find(|shape| shape.id == id).map(|shape| shape.anchor);
            session.add_active_x(sheet, calc_doc::SheetActiveXControl {
                id,
                class_id: Some(format!("{{{class_id}}}")),
                data: Some(Vec::new()),
                data_part: Some(crate::state::new_active_x_part(sheet, id)),
                prints: true,
                anchor,
                ..Default::default()
            });
            Ok(AutoValue::Empty)
        })?;
        self.runtime().note_new_control(workbook);
        Ok(report(workbook, sheet, "OLEObject", ReportItem::PlacedControl(id)))
    }
}

/// Classes of the Forms library that DNA Calc puts on no sheet yet.
const KNOWN_ONLY: [&str; 3] = ["Frame", "TabStrip", "MultiPage"];

/// The size in pixels that Excel 16.0.20729 gives a new control of a class (fixtures/new-controls).
fn usual_size(short: &str) -> [f64; 2] {
    match short {
        "CheckBox" | "OptionButton" => [144.0, 28.0],
        "ComboBox" | "Label" | "TextBox" => [96.0, 24.0],
        "CommandButton" => [96.0, 32.0],
        "ScrollBar" => [17.0, 85.0],
        "SpinButton" => [17.0, 34.0],
        "ToggleButton" => [48.0, 53.0],
        _ => [96.0, 96.0],
    }
}

impl WorkbookAutomation {
    /// Where a new control stands: at the active cell unless the call says it, on whole pixels, in its class's own size
    /// where the call gives none above zero.
    fn control_place(&self, call: &Call<'_>, short: &str) -> Result<[f64; 4], AutoError> {
        let given = |at: usize| match call.arg(at) {
            AutoValue::Missing | AutoValue::Empty => Ok(None),
            value => super::report_draw::number(value).map(Some),
        };
        let pixels = |points: f64| (points * 4.0 / 3.0 + 1e-9).floor();
        let mut place = [0.0; 4];
        for (side, (member, usual)) in [("Left", usual_size(short)[0]), ("Top", usual_size(short)[1])].into_iter().enumerate() {
            let start = match given(7 + side)? {
                Some(start) => start,
                None => match self.invoke_named(&self.application(), "ActiveCell", Get, &[])? {
                    AutoValue::Object(cell) => super::report_draw::number(&self.invoke_named(&cell, member, Get, &[])?)?,
                    _ => 0.0,
                },
            };
            let size = given(9 + side)?.unwrap_or(0.0);
            let first = pixels(start.min(start + size)).max(0.0);
            let size = if size > 0.0 { (pixels(start + size) - first).max(1.0) } else { usual };
            (place[side], place[2 + side]) = (first * 0.75, size * 0.75);
        }
        Ok(place)
    }
}

/// Left, top, width and height in points of a call to `OLEObjects.Add` by an add-in.
fn place_of(call: &Call<'_>) -> Result<[f64; 4], AutoError> {
    let mut place = [0.0, 0.0, 72.0, 72.0];
    for (side, at) in place.iter_mut().zip(7..) {
        if !matches!(call.arg(at), AutoValue::Missing | AutoValue::Empty) {
            *side = super::report_draw::number(call.arg(at))?;
        }
    }
    Ok(place)
}

/// `CheckBox1`, or the next number that no object of the sheet has.
fn free_name(session: &HostSession, sheet: SheetId, short: &str) -> String {
    let shapes = session.host().shapes(sheet);
    let free = |name: &String| !shapes.iter().any(|shape| shape.name.eq_ignore_ascii_case(name));
    (1..).map(|number| format!("{short}{number}")).find(free).unwrap_or_default()
}

fn not_modelled(what: &str) -> AutoError {
    AutoError::not_modelled(what, "dc-m2mm5")
}
