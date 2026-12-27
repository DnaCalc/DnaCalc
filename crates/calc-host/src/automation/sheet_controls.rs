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
        let host = self.runtime().controls.host.borrow().clone();
        // A macro of a workbook could load any control of this computer so.
        let (Some(host), AutoValue::Text(class), Actor::Face) = (host, call.arg(0), self.actor()) else {
            return Err(not_modelled("OLEObjects.Add"));
        };
        let given = |at: usize| !matches!(call.arg(at), AutoValue::Missing | AutoValue::Empty);
        if given(1) {
            return Err(not_modelled("OLEObjects.Add with a file"));
        }
        let mut place = [0.0, 0.0, 72.0, 72.0];
        for (side, at) in place.iter_mut().zip(7..) {
            if given(at) {
                *side = super::report_draw::number(call.arg(at))?;
            }
        }
        let class = class.to_string_lossy();
        // First the control, which can fail for any reason of its own.
        let control = host.create(&class)?;
        let [left, top, width, height] = place.map(Points::new);
        let mut shape = None;
        let added = self.command(call, |session| {
            self.guard_drawing_objects(session, sheet)?;
            shape = Some(Self::next_shape(session, target)?.0);
            let shapes = session.host().shapes(sheet);
            let free = |name: &String| !shapes.iter().any(|shape| shape.name.eq_ignore_ascii_case(name));
            let name = (1..).map(|number| format!("{}{number}", short(&class))).find(free).unwrap_or_default();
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
}

fn not_modelled(what: &str) -> AutoError {
    AutoError::not_modelled(what, "dc-m2mm5")
}
