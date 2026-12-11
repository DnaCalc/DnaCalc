//! Where the focus is, and the events moving it raises, as Excel 20625 raises them (frm1
//! windows-answers f5-events, "f5 person" and "f5 code"):
//!
//! - leaving a control the person (or code, while it had the focus) changed asks its BeforeUpdate,
//!   whose `Cancel = True` keeps the focus there; then AfterUpdate, then Exit, whose Cancel also
//!   keeps it;
//! - leaving a Frame raises the Frame's Exit, not its inner control's; that control stays the
//!   Frame's active one, and leaves (Exit) when the focus next comes into the Frame elsewhere;
//! - entering raises Enter on each Frame on the way in, then on the control;
//! - Show enters the first control in tab order before Activate; Unload, after QueryClose, raises
//!   Exit on each container's active control.

use super::Form;
use super::controls::{Control, fault};
use super::design::ControlKind;
use super::returns::{Answer, ReturnValue};
use calcvba_host_api::{TypedContext, TypedFault};
use std::rc::Rc;

/// Kinds that never take the focus.
fn passive(kind: ControlKind) -> bool {
    matches!(kind, ControlKind::Label | ControlKind::Image)
}

/// Kinds whose change waits for the focus to leave before BeforeUpdate and AfterUpdate.
pub(crate) fn updates_on_leaving(kind: ControlKind) -> bool {
    matches!(kind, ControlKind::TextBox | ControlKind::ComboBox | ControlKind::SpinButton | ControlKind::ScrollBar)
}

fn container(kind: ControlKind) -> bool {
    matches!(kind, ControlKind::Frame | ControlKind::MultiPage)
}

impl Form {
    fn index_of(&self, controls: &[Rc<Control>], name: &str) -> Option<usize> {
        controls.iter().position(|control| control.name().eq_ignore_ascii_case(name))
    }

    /// Containers from the form's top level down to `index`, then `index` itself.
    fn path(controls: &[Rc<Control>], index: usize) -> Vec<usize> {
        let mut path = vec![index];
        let mut at = index;
        while let Some(parent) = controls[at].state.borrow().parent {
            if parent >= controls.len() || path.contains(&parent) {
                break;
            }
            path.push(parent);
            at = parent;
        }
        path.reverse();
        path
    }

    fn can_focus(control: &Control) -> bool {
        let state = control.state.borrow();
        !passive(state.kind) && state.visible && state.enabled
    }

    /// Whether `index` is on its MultiPage's selected page (or on no page).
    fn shown(controls: &[Rc<Control>], index: usize) -> bool {
        let state = controls[index].state.borrow();
        match (state.parent, state.page) {
            (Some(parent), Some(page)) if parent < controls.len() => controls[parent].number.get() == page as i32,
            _ => true,
        }
    }

    /// The control the focus lands on when it goes to `index`: a container passes it to its
    /// active control, or to its first in tab order.
    fn landing(&self, controls: &[Rc<Control>], index: usize) -> Option<usize> {
        if !Self::shown(controls, index) {
            return None;
        }
        if !container(controls[index].kind()) {
            return Self::can_focus(&controls[index]).then_some(index);
        }
        let remembered = self.active.borrow().get(&Some(index)).cloned();
        if let Some(found) = remembered.and_then(|name| self.index_of(controls, &name))
            && let Some(landing) = self.landing(controls, found)
        {
            return Some(landing);
        }
        self.first_in(controls, Some(index), false)
    }

    /// The first control in tab order inside `parent` (`None`: the form) that takes the focus.
    pub(crate) fn first_in(&self, controls: &[Rc<Control>], parent: Option<usize>, tab_stops: bool) -> Option<usize> {
        let mut children: Vec<usize> = (0..controls.len())
            .filter(|&at| controls[at].state.borrow().parent == parent)
            .collect();
        children.sort_by_key(|&at| controls[at].state.borrow().tab_index);
        children.into_iter().find_map(|at| {
            let state = controls[at].state.borrow();
            if tab_stops && !state.tab_stop && !container(state.kind) {
                return None;
            }
            drop(state);
            self.landing(controls, at)
        })
    }

    /// Run `<control>_<event>(Cancel)` and whether the handler cancelled.
    pub(crate) fn cancelled(&self, control: &str, event: &str, context: &mut TypedContext) -> Result<bool, TypedFault> {
        let answer = ReturnValue::new(Answer::Boolean, 0);
        self.control_event_with(control, event, vec![answer.variant()], context)?;
        Ok(answer.get() != 0)
    }

    /// The person or code changed `control`'s value.
    pub(crate) fn note_change(&self, control: &Control) {
        let name = control.name();
        let focused = self.focus.borrow().as_ref().is_some_and(|focus| focus.eq_ignore_ascii_case(&name));
        if focused && updates_on_leaving(control.kind()) {
            self.pending_update.borrow_mut().insert(name.to_ascii_lowercase());
        }
    }

    /// BeforeUpdate and AfterUpdate for a change waiting on `control`; false when BeforeUpdate
    /// cancelled (the change keeps waiting).
    pub(crate) fn update(&self, control: &Control, context: &mut TypedContext) -> Result<bool, TypedFault> {
        let name = control.name();
        if !self.pending_update.borrow().contains(&name.to_ascii_lowercase()) {
            return Ok(true);
        }
        self.updated(control, context)
    }

    /// BeforeUpdate and AfterUpdate now (a check control or a list the person changed).
    pub(crate) fn updated(&self, control: &Control, context: &mut TypedContext) -> Result<bool, TypedFault> {
        let name = control.name();
        // The ControlSource takes the value first: BeforeUpdate already sees the cell changed.
        self.update_bound(control, context)?;
        if self.cancelled(&name, "BeforeUpdate", context)? {
            return Ok(false);
        }
        self.pending_update.borrow_mut().remove(&name.to_ascii_lowercase());
        control.fire("AfterUpdate", context)?;
        Ok(true)
    }

    /// Move the focus to `name` with Excel's events; false when a handler kept it where it was.
    pub(crate) fn move_focus(&self, name: &str, context: &mut TypedContext) -> Result<bool, TypedFault> {
        self.move_focus_with(name, true, context)
    }

    /// [`Self::move_focus`]; without `update` the control left keeps its change unwritten
    /// (Escape).
    pub(crate) fn move_focus_with(&self, name: &str, update: bool, context: &mut TypedContext) -> Result<bool, TypedFault> {
        let controls = self.controls();
        let Some(index) = self.index_of(&controls, name) else {
            return Ok(false);
        };
        self.focus_serial.set(self.focus_serial.get().wrapping_add(1));
        self.mark_dirty();
        let Some(target) = self.landing(&controls, index) else {
            return Err(fault(2110));
        };
        let current = self.focus.borrow().clone().and_then(|focus| self.index_of(&controls, &focus));
        if current == Some(target) {
            return Ok(true);
        }
        let to = Self::path(&controls, target);
        let from = current.map(|current| Self::path(&controls, current)).unwrap_or_default();
        let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
        let mut deferred = None;
        if let (Some(&leaving), Some(&last)) = (from.get(common), from.last()) {
            if leaving == last {
                if update && !self.update(&controls[last], context)? {
                    self.mark_dirty();
                    return Ok(false);
                }
            } else if self.pending_update.borrow().contains(&controls[last].name().to_ascii_lowercase()) {
                deferred = Some(last);
            }
            if self.cancelled(&controls[leaving].name(), "Exit", context)? {
                self.mark_dirty();
                return Ok(false);
            }
        }
        for (step, &at) in to.iter().enumerate().skip(common) {
            controls[at].fire("Enter", context)?;
            if step + 1 < to.len() {
                let previous = self.active.borrow().get(&Some(at)).cloned();
                if let Some(previous) = previous.and_then(|previous| self.index_of(&controls, &previous))
                    && previous != to[step + 1]
                    && !container(controls[previous].kind())
                {
                    self.cancelled(&controls[previous].name(), "Exit", context)?;
                }
            }
        }
        {
            let mut active = self.active.borrow_mut();
            for &at in &to {
                active.insert(controls[at].state.borrow().parent, controls[at].name());
            }
        }
        *self.focus.borrow_mut() = Some(controls[target].name());
        self.mark_dirty();
        if let Some(last) = deferred {
            self.update(&controls[last], context)?;
        }
        Ok(true)
    }

    /// Show: the first control in tab order takes the focus, unless code already gave it.
    pub(crate) fn enter_first(&self, context: &mut TypedContext) -> Result<(), TypedFault> {
        if self.focus.borrow().is_some() {
            return Ok(());
        }
        let controls = self.controls();
        if let Some(first) = self.first_in(&controls, None, true) {
            self.move_focus(&controls[first].name(), context)?;
        }
        Ok(())
    }

    /// Unload: each container's active control leaves.
    pub(crate) fn exit_all(&self, context: &mut TypedContext) -> Result<(), TypedFault> {
        let controls = self.controls();
        let active: Vec<String> = self.active.borrow().values().cloned().collect();
        for name in active {
            if let Some(at) = self.index_of(&controls, &name)
                && !container(controls[at].kind())
            {
                self.cancelled(&name, "Exit", context)?;
            }
        }
        self.active.borrow_mut().clear();
        self.pending_update.borrow_mut().clear();
        *self.focus.borrow_mut() = None;
        Ok(())
    }
}
