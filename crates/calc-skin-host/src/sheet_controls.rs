//! The ActiveX controls on the sheets while the file's macros are on: their pictures as they are now, and the
//! person's input to them. The controls themselves run in the workbook's VBA project
//! ([`calc_host_vba::calcforms::SheetDrawing`]).

use super::{Refusal, Sheet, Stamp, State, invalid};
use base64::Engine as _;
use calc_host::value::SheetId;
use calc_host::{CellEdit, ControlUse, SkinIntent};
use calc_host_vba::WorkbookEvents;
use calc_host_vba::calcforms::SheetDrawing;
use calc_skin::{ControlInput, ControlMouse, LiveControl, ObjectUse, OpenList};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

/// The controls as they were last drawn.
#[derive(Default)]
pub(crate) struct SheetControls {
    project: Weak<WorkbookEvents>,
    drawings: BTreeMap<SheetId, SheetDrawing>,
    /// Counts the changes of `drawings`.
    pub(crate) revision: u64,
    drawn_at: Option<Stamp>,
    /// Code ran since: it may have changed a control and nothing else.
    pub(crate) due: bool,
    /// The text that a control's Ctrl+C took last, for the page's clipboard, and its number.
    copied: Option<(u64, String)>,
}

fn thousandths(points: f32) -> i64 {
    (f64::from(points) * 1000.0).round() as i64
}

fn address(svg: &str) -> String {
    format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg))
}

impl SheetControls {
    /// Whether the file's macros run, and its controls with them.
    pub(crate) fn runs(&self) -> bool {
        self.project.strong_count() > 0
    }

    /// Where code put the control `name` of `sheet`, in points. `None` for one that stands where the file has it.
    pub(crate) fn moved(&self, sheet: SheetId, name: &str) -> Option<[f32; 4]> {
        let own = self.drawings.get(&sheet)?.controls.iter().find(|control| control.name.eq_ignore_ascii_case(name))?;
        own.moved.then_some(own.place)
    }

    /// The control `name` of `sheet`, and whether it is shown. `None` for one that does not run.
    pub(crate) fn live(&self, sheet: SheetId, name: &str) -> Option<(LiveControl, bool)> {
        let sheet = self.drawings.get(&sheet)?;
        let own = sheet.controls.iter().find(|control| control.name.eq_ignore_ascii_case(name))?;
        let focused = own.name.eq_ignore_ascii_case(&sheet.focus);
        let [left, top, width, height] = own.place;
        let control = LiveControl {
            picture: address(&own.picture),
            size: [thousandths(width), thousandths(height)],
            list: sheet.list.as_ref().filter(|_| focused).map(|([x, y, w, h], picture)| OpenList {
                picture: address(picture),
                left: thousandths(x - left),
                top: thousandths(y - top),
                width: thousandths(*w),
                height: thousandths(*h),
            }),
            focused,
            pointer: sheet.pointer,
            pointer_picture: sheet.pointer_picture.clone(),
            repeat: sheet.repeat.filter(|_| focused),
            copied: self.copied.clone().filter(|_| focused),
        };
        Some((control, own.visible))
    }
}

impl State {
    /// The person uses a Forms control, or clicks a drawing that has a macro. The macro runs after the control's change.
    pub(crate) fn use_object(&mut self, sheet: Sheet, id: u32, how: ObjectUse) -> Result<Vec<calc_skin::ViewRequest>, Refusal> {
        let (sheet, edits, button, assigned, active_x) = {
            let session = self.session();
            let host = session.host();
            let sheet = crate::query::checked_sheet(host, sheet)?;
            let used = match how {
                ObjectUse::Press => ControlUse::Press,
                ObjectUse::Choose(item) => ControlUse::Choose(item),
                ObjectUse::Step(by) => ControlUse::Step(by),
                ObjectUse::Page(by) => ControlUse::Page(by),
                ObjectUse::Value(value) => ControlUse::Value(value),
            };
            let mut edits = host.use_form_control(sheet, id, used);
            // A cell of another workbook is written there.
            if let Some(edits) = &mut edits {
                session.write_to_linked(edits, calc_host::Editor::Person);
            }
            let control = host.model().definitions().controls(sheet).iter().find(|control| control.id == id);
            let shape = calc_host_vba::shown_shape(host.shapes(sheet), &|shape| shape.id == id);
            let assigned = match control {
                Some(control) => control.macro_name.clone(),
                None => shape.and_then(|shape| shape.macro_name.clone()),
            };
            let active_x = shape.filter(|shape| control.is_none() && shape.kept.as_deref() == Some("ActiveX control")).map(|shape| shape.name.clone());
            if edits.is_none() && assigned.is_none() && active_x.is_none() {
                return Err(invalid("This object is no longer on the sheet."));
            }
            for edit in edits.iter().flatten() {
                if let CellEdit::Set { at, .. } = edit {
                    crate::batch::rules(&session, *at)?;
                }
            }
            (sheet, edits.unwrap_or_default(), control.is_none_or(|control| control.kind == "Button"), assigned, active_x)
        };
        if !edits.is_empty() {
            super::dispatch(self, SkinIntent::Edit { edits })?;
        }
        if let Some(name) = active_x {
            return self.press_active_x(sheet, &name);
        }
        let Some(assigned) = assigned else { return Ok(Vec::new()) };
        if self.runtime.ask_object_command(self.workbook, &assigned) {
            return Ok(Vec::new());
        }
        let Some(project) = self.macros.project.clone() else {
            // Its value has changed all the same.
            return if button { Err(invalid(calc_skin::MACRO_IS_OFF)) } else { Ok(Vec::new()) };
        };
        let before = self.stamp();
        let pressed = project.press_object(&mut self.session.borrow_mut(), sheet, id);
        self.record_macro_changes(before, "Macro");
        pressed.map_err(|reason| Refusal::Excel { reason })
    }

    /// A press on an ActiveX control that the page had no running control for: the file's macros were off. When they run
    /// now, it is a click in the middle of the control.
    fn press_active_x(&mut self, sheet: SheetId, name: &str) -> Result<Vec<calc_skin::ViewRequest>, Refusal> {
        self.draw_sheet_controls();
        if self.macros.project.is_none() {
            return Err(invalid(calc_skin::MACRO_IS_OFF));
        }
        let own = self.controls.drawings.get(&sheet)
            .and_then(|drawing| drawing.controls.iter().find(|own| own.name.eq_ignore_ascii_case(name)));
        let Some([_, _, width, height]) = own.filter(|own| own.visible).map(|own| own.place) else { return Ok(Vec::new()) };
        for action in [ControlMouse::Down, ControlMouse::Up] {
            let (x, y) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
            self.sheet_control_input(Sheet::of(sheet), name, ControlInput::Mouse { action, x, y, button: 1, shift: 0 })?;
        }
        Ok(Vec::new())
    }

    /// Draw the controls again where the workbook or their code changed since. While a macro runs or holds the
    /// screen they stay as they were.
    pub(crate) fn draw_sheet_controls(&mut self) {
        let Some(project) = self.macros.project.clone().filter(|project| project.control_sheets().next().is_some()) else {
            if !self.controls.drawings.is_empty() {
                self.controls = SheetControls { revision: self.controls.revision + 1, ..SheetControls::default() };
            }
            self.controls.due = false;
            return;
        };
        let stamp = self.stamp();
        if self.runtime.macro_waits() || !self.session().screen_updating() || (!self.controls.due && self.controls.drawn_at == Some(stamp)) {
            return;
        }
        let same = self.controls.project.ptr_eq(&Rc::downgrade(&project));
        let mut drawings = BTreeMap::new();
        for sheet in project.control_sheets() {
            let known = self.controls.drawings.get(&sheet).filter(|_| same);
            let drawn = project.draw_sheet_controls(&mut self.session.borrow_mut(), sheet, known);
            if let Some((drawing, copied)) = drawn {
                drawings.insert(sheet, drawing);
                if let Some(text) = copied {
                    let number = self.controls.copied.as_ref().map_or(0, |(number, _)| *number) + 1;
                    self.controls.copied = Some((number, text));
                    self.controls.revision += 1;
                }
            } else if let Some(known) = known {
                drawings.insert(sheet, known.clone());
            }
        }
        if drawings != self.controls.drawings {
            self.controls.drawings = drawings;
            self.controls.revision += 1;
        }
        self.controls.project = Rc::downgrade(&project);
        self.controls.due = false;
        self.controls.drawn_at = Some(self.stamp());
    }

    /// The person uses `control` on `sheet`. Its code may change the workbook, or wait for the page.
    pub(crate) fn sheet_control_input(&mut self, sheet: Sheet, control: &str, input: ControlInput) -> Result<(), Refusal> {
        self.draw_sheet_controls();
        let sheet = sheet.id();
        let place = self.controls.drawings.get(&sheet)
            .and_then(|drawing| drawing.controls.iter().find(|own| own.name.eq_ignore_ascii_case(control)))
            .map(|own| own.place);
        let (Some([left, top, ..]), Some(project)) = (place, self.macros.project.clone()) else {
            return Err(invalid("This control works when the file's macros are on."));
        };
        let turn = match input {
            ControlInput::Mouse { action, x, y, button, shift } => {
                let action = match action {
                    ControlMouse::Down => "mousedown",
                    ControlMouse::DoubleClick => "dblclick",
                    ControlMouse::Move => "mousemove",
                    ControlMouse::Repeat => "repeat",
                    ControlMouse::Up => "mouseup",
                };
                let (x, y) = ((f64::from(left) + x).floor(), (f64::from(top) + y).floor());
                format!("mouse\t{action}\t{x}\t{y}\t{button}\t{shift}")
            }
            ControlInput::Key { down, code, shift } => format!("key\t{}\t{code}\t{shift}", if down { "keydown" } else { "keyup" }),
            ControlInput::Text(text) => format!("char\t{text}"),
            ControlInput::Clipboard(text) => format!("clipboard\t{text}"),
            ControlInput::Leave => "leave".into(),
        };
        let before = self.stamp();
        let served = project.sheet_controls_input(&mut self.session.borrow_mut(), sheet, &turn);
        if let Err(reason) = served {
            self.session_mut().record_scheduled_macro_failure(reason);
        }
        self.record_macro_changes(before, control);
        Ok(())
    }
}
