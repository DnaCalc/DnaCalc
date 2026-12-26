//! Custom task panes (`ICTPFactory`, `_CustomTaskPane`): what an add-in asks of a pane. The program shows it and holds
//! the add-in's control ([`TaskPanes`]).
use super::*;
use crate::interfaces::ICustomTaskPaneConsumer;
use windows::core::{IUnknown, Interface};

/// `MsoCTPDockPosition`.
const DOCK_LEFT: i32 = 0;
const DOCK_TOP: i32 = 1;
const DOCK_RIGHT: i32 = 2;
const DOCK_BOTTOM: i32 = 3;

/// Where a pane is. `dock` is `MsoCTPDockPosition` and `restrict` `MsoCTPDockPositionRestrict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanePlace {
    pub visible: bool,
    pub dock: i32,
    pub restrict: i32,
    pub width: i32,
    pub height: i32,
}

/// The program's side of the panes. It must not call the add-in or the object model back from within a call.
pub trait TaskPanes {
    /// Make the ActiveX control with this programmatic id (or class id) for the pane `pane`, out of sight. `Err` is an
    /// HRESULT.
    fn create(
        &self,
        pane: u64,
        control: &str,
        title: &str,
        place: PanePlace,
    ) -> std::result::Result<IUnknown, i32>;
    fn change(&self, pane: u64, place: PanePlace);
    fn delete(&self, pane: u64);
}

pub(super) struct PaneData {
    title: ExcelText,
    control: IUnknown,
    place: Cell<PanePlace>,
    /// The add-in whose factory made it.
    owner: u64,
}

/// The caller holds `held` references on `control`. A control that gave back more than it took, as PyXLL's does when its
/// window goes, gets the missing ones again: without them it would end while the caller still holds it.
fn keep_owned(control: &IUnknown, held: u32) {
    let count = unsafe {
        (control.vtable().AddRef)(control.as_raw());
        (control.vtable().Release)(control.as_raw())
    };
    for _ in count..held {
        std::mem::forget(control.clone());
    }
}

impl Office {
    pub(super) fn pane_handlers(handlers: &mut Handlers<Self>) {
        handlers.on("ICTPFactory", "CreateCTP", InvokeKind::Method, Self::create_pane);
        let pane = Role::Pane.interface();
        handlers.on(pane, "Application", InvokeKind::Get, Self::common_application);
        handlers.on(pane, "Window", InvokeKind::Get, Self::ribbon_context);
        handlers.on(pane, "Title", InvokeKind::Get, Self::pane_title);
        handlers.on(pane, "ContentControl", InvokeKind::Get, Self::pane_control);
        handlers.on(pane, "Delete", InvokeKind::Method, Self::pane_delete);
        for name in ["Visible", "Width", "Height", "DockPosition", "DockPositionRestrict"] {
            handlers.on(pane, name, InvokeKind::Get, Self::pane_get);
            handlers.on(pane, name, InvokeKind::Put, Self::pane_put);
        }
    }

    pub(crate) fn set_task_panes(&self, panes: Rc<dyn TaskPanes>) {
        self.panes.replace(Some(panes));
    }

    fn task_panes(&self) -> Result<Rc<dyn TaskPanes>> {
        self.panes.borrow().clone().ok_or(AutoError::Status(E_NOTIMPL.0))
    }

    /// Give an add-in that has just connected the factory of its panes. Excel-DNA reads it as soon as `Connect` is set.
    pub(super) fn offer_panes(&self, node: &Node, data: &Addin) -> Result<()> {
        let Ok(consumer) = Self::offered::<ICustomTaskPaneConsumer>(data)? else { return Ok(()) };
        if self.panes.borrow().is_none() {
            return Ok(());
        }
        let factory = self.make(node.target.clone(), Role::PaneFactory)?;
        let factory = self.state()?.wrap(&factory.target)?;
        unsafe { consumer.CTPFactoryAvailable(factory.as_raw()) }.ok().map_err(status)
    }

    fn create_pane(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let factory = self.node(target)?;
        let ObjectKey::Host(owner) = factory.parent.key else { return failure(E_UNEXPECTED) };
        let (AutoValue::Text(control), AutoValue::Text(title)) = (call.arg(0), call.arg(1)) else {
            return values::mismatch();
        };
        let panes = self.task_panes()?;
        // Excel's own start: docked right, not shown.
        let place = PanePlace { visible: false, dock: DOCK_RIGHT, restrict: 0, width: 300, height: 300 };
        let pane = self.make(self.state()?.application(), Role::Pane)?;
        let key = Self::key(&pane);
        let made = panes.create(key, &control.to_string_lossy(), &title.to_string_lossy(), place);
        let control = match made {
            Ok(control) => control,
            Err(code) => {
                self.nodes.borrow_mut().remove(&key);
                return Err(AutoError::Status(code));
            }
        };
        let data = PaneData { title: title.clone(), control, place: Cell::new(place), owner };
        pane.pane.replace(Some(Rc::new(data)));
        Ok(AutoValue::Object(pane.target.clone()))
    }

    fn pane(&self, target: &ObjectRef) -> Result<Rc<PaneData>> {
        self.node(target)?.pane.borrow().clone().ok_or(AutoError::Disconnected)
    }

    fn pane_title(&self, target: &ObjectRef, _: &Call<'_>) -> Result<AutoValue> {
        Ok(AutoValue::Text(self.pane(target)?.title.clone()))
    }

    fn pane_control(&self, target: &ObjectRef, _: &Call<'_>) -> Result<AutoValue> {
        let control = self.pane(target)?.control.cast::<IDispatch>().map_err(status)?;
        self.state()?.foreign_result(control)
    }

    fn pane_get(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let place = self.pane(target)?.place.get();
        Ok(match call.member.name.as_str() {
            "Visible" => AutoValue::Bool(place.visible),
            "Width" if matches!(place.dock, DOCK_TOP | DOCK_BOTTOM) => AutoValue::I4(0),
            "Height" if matches!(place.dock, DOCK_LEFT | DOCK_RIGHT) => AutoValue::I4(0),
            "Width" => AutoValue::I4(place.width),
            "Height" => AutoValue::I4(place.height),
            "DockPosition" => AutoValue::I4(place.dock),
            _ => AutoValue::I4(place.restrict),
        })
    }

    fn pane_put(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let value = values::number(call.arg(0))?;
        let number = value as i32;
        let mut place = self.pane(target)?.place.get();
        let known = |last: i32| if (0..=last).contains(&number) { Ok(number) } else { failure(E_INVALIDARG) };
        match call.member.name.as_str() {
            "Visible" => place.visible = value != 0.0,
            // A pane at the side has no height of its own, and one at the top or bottom no width.
            "Width" if matches!(place.dock, DOCK_TOP | DOCK_BOTTOM) => return failure(E_FAIL),
            "Height" if matches!(place.dock, DOCK_LEFT | DOCK_RIGHT) => return failure(E_FAIL),
            "Width" => place.width = number.max(0),
            "Height" => place.height = number.max(0),
            "DockPosition" => place.dock = known(4)?,
            _ => place.restrict = known(3)?,
        }
        self.move_pane(target, place, true)?;
        Ok(AutoValue::Empty)
    }

    /// The pane is at `place` now: tell the program, when the add-in put it there, and then the add-in's handlers.
    fn move_pane(&self, target: &ObjectRef, place: PanePlace, tell: bool) -> Result<()> {
        let before = self.pane(target)?.place.replace(place);
        if before == place {
            return Ok(());
        }
        if let ObjectKey::Host(key) = target.key
            && tell
        {
            self.task_panes()?.change(key, place);
        }
        let state = self.state()?;
        let raise = |event| {
            // What a handler answers is nobody's to hear.
            let _ = state.raise(target, "_CustomTaskPaneEvents", event, &[AutoValue::Object(target.clone())]);
        };
        if before.visible != place.visible {
            raise("VisibleStateChange");
        }
        if before.dock != place.dock {
            raise("DockPositionStateChange");
        }
        Ok(())
    }

    /// The person moved, sized or closed the pane `key`.
    pub(crate) fn pane_moved(&self, key: u64, change: impl FnOnce(&mut PanePlace)) -> Result<()> {
        let target = ObjectRef::new(id(Role::Pane.interface()), ObjectKey::Host(key));
        let mut place = self.pane(&target)?.place.get();
        change(&mut place);
        self.move_pane(&target, place, false)
    }

    fn pane_delete(&self, target: &ObjectRef, _: &Call<'_>) -> Result<AutoValue> {
        self.end_pane(&*self.node(target)?);
        Ok(AutoValue::Empty)
    }

    fn end_pane(&self, node: &Node) {
        let key = Self::key(node);
        node.deleted.set(true);
        self.nodes.borrow_mut().remove(&key);
        if let Some(data) = node.pane.take() {
            self.end_window(key, &data);
        }
    }

    /// The program lets go of the control first, while the references here keep it alive.
    fn end_window(&self, key: u64, data: &PaneData) {
        let spare = data.control.clone();
        if let Some(panes) = self.panes.borrow().clone() {
            panes.delete(key);
        }
        keep_owned(&spare, 2);
    }

    /// The program ends: the windows of all panes go while the add-ins still run, since what an XLL has in one ends with
    /// it. The panes themselves stay for the closing code of COM add-ins.
    pub(crate) fn end_pane_windows(&self) {
        let nodes: Vec<_> = self.nodes.borrow().values().cloned().collect();
        for node in nodes {
            let data = node.pane.borrow().clone();
            if let Some(data) = data {
                self.end_window(Self::key(&node), &data);
            }
        }
    }

    /// The add-in `owner` is gone, and its panes with it.
    pub(super) fn end_panes_of(&self, owner: &Node) {
        let owner = Self::key(owner);
        let nodes: Vec<_> = self.nodes.borrow().values().cloned().collect();
        for node in nodes {
            if node.pane.borrow().as_ref().is_some_and(|pane| pane.owner == owner) {
                self.end_pane(&node);
            } else if node.target.interface == id(Role::PaneFactory.interface())
                && matches!(node.parent.key, ObjectKey::Host(parent) if parent == owner)
            {
                node.deleted.set(true);
                self.nodes.borrow_mut().remove(&Self::key(&node));
            }
        }
    }
}
