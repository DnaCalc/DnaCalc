//! A MultiPage's `Pages` and a TabStrip's `Tabs`, and each page or tab in them (MSForms `Pages`,
//! `Page`, `Tabs`, `Tab`). The pages live on their control's design; the selected one is the
//! control's Value.

use super::controls::{Control, fault, long_of, refused, text_of};
use calc_object_model::descriptor::Descriptor;
use calcvba_host_api::object::{DynamicMemberCall, DynamicMemberKind, EarlyMemberCall, HostObjectServices};
use calcvba_host_api::{HostObject, InterfaceId, TypedContext, TypedFault};
use calcvba_runtime::{ObjectRef, Variant};
use std::rc::{Rc, Weak};

use crate::descriptor::interface_iid_bytes;

fn interface(name: &str) -> InterfaceId {
    let descriptor = Descriptor::get();
    let id = descriptor.id_in("MSForms", name).expect("MSForms page type");
    interface_iid_bytes(descriptor.default_interface(id))
}

fn host<T: HostObjectServices + 'static>(own: &Rc<T>, interface: InterfaceId) -> Variant {
    let identity = Rc::as_ptr(own).cast();
    // SAFETY: the retained payload and the services keep this identity live.
    let object = unsafe { HostObject::new_with_services(interface, vec![], own.clone(), identity, own.clone()) };
    Variant::from_object_ref(object.object_ref())
}

/// `MultiPage1.Pages` or `TabStrip1.Tabs`.
pub(crate) struct PageList {
    own: Weak<Self>,
    control: Weak<Control>,
}

/// One page or tab.
pub(crate) struct PageItem {
    own: Weak<Self>,
    control: Weak<Control>,
    index: usize,
}

fn tabs(control: &Control) -> bool {
    control.kind() == super::design::ControlKind::TabStrip
}

impl PageList {
    pub(crate) fn variant(control: &Control) -> Variant {
        let list = Rc::new_cyclic(|own| Self { own: own.clone(), control: control.own.clone() });
        host(&list, interface(if tabs(control) { "Tabs" } else { "Pages" }))
    }

    /// The page or tab `key` names: its index, or its Name.
    pub(crate) fn item(control: &Control, key: &Variant) -> Result<Variant, TypedFault> {
        let pages = control.state.borrow().pages.clone();
        let found = match key.as_bstr() {
            Some(name) => {
                let name = name.to_string();
                pages.iter().position(|page| page.name.eq_ignore_ascii_case(&name))
            }
            None => {
                let index = long_of(key)?;
                (index >= 0 && (index as usize) < pages.len()).then_some(index as usize)
            }
        };
        found.map(|index| PageItem::variant(control, index)).ok_or_else(|| fault(-2_147_024_809))
    }

    fn invoke(&self, name: Option<&str>, kind: DynamicMemberKind, args: &[Variant]) -> Result<Variant, TypedFault> {
        use DynamicMemberKind::{Get, Method};
        let control = self.control.upgrade().ok_or_else(|| fault(91))?;
        let folded = name.unwrap_or("item").to_ascii_lowercase();
        match (folded.as_str(), kind, args) {
            ("count", Get | Method, []) => Ok(Variant::from_i32(control.state.borrow().pages.len() as i32)),
            ("item" | "", Get | Method, [key]) => Self::item(&control, key),
            _ => Err(refused(&format!(
                "{}.{} is unavailable",
                if tabs(&control) { "Tabs" } else { "Pages" },
                name.unwrap_or("[default]")
            ))),
        }
    }

    pub(crate) fn invoke_hal(
        &self,
        name: Option<&str>,
        kind: DynamicMemberKind,
        args: &[calcvba_com::DynamicCallArg],
    ) -> Result<Variant, TypedFault> {
        let (values, _) = crate::projection::unpack_dynamic_args(args);
        self.invoke(name, kind, &values)
    }
}

impl PageItem {
    pub(crate) fn variant(control: &Control, index: usize) -> Variant {
        let item = Rc::new_cyclic(|own| Self { own: own.clone(), control: control.own.clone(), index });
        host(&item, interface(if tabs(control) { "Tab" } else { "Page" }))
    }

    fn invoke(&self, name: Option<&str>, kind: DynamicMemberKind, args: &[Variant]) -> Result<Variant, TypedFault> {
        use DynamicMemberKind::{Get, Let, Method};
        let control = self.control.upgrade().ok_or_else(|| fault(91))?;
        let folded = name.unwrap_or("caption").to_ascii_lowercase();
        let count = control.state.borrow().pages.len();
        if self.index >= count {
            return Err(fault(-2_147_024_809));
        }
        let mark = || {
            if let Some(form) = control.form.upgrade() {
                form.mark_dirty();
            }
        };
        let page = control.state.borrow().pages[self.index].clone();
        match (folded.as_str(), kind, args) {
            ("caption", Get | Method, []) => Ok(Variant::from_string(page.caption.as_str())),
            ("name", Get | Method, []) => Ok(Variant::from_string(page.name.as_str())),
            ("controltiptext", Get | Method, []) => Ok(Variant::from_string(page.tip.as_str())),
            ("index", Get | Method, []) => Ok(Variant::from_i32(self.index as i32)),
            ("visible" | "enabled", Get | Method, []) => Ok(Variant::from_bool(true)),
            ("tag", Get | Method, []) => Ok(Variant::from_string("")),
            ("caption" | "name" | "controltiptext", Let, [value]) => {
                let text = text_of(value)?;
                let mut state = control.state.borrow_mut();
                let page = &mut state.pages[self.index];
                match folded.as_str() {
                    "caption" => page.caption = text,
                    "name" => page.name = text,
                    _ => page.tip = text,
                }
                drop(state);
                mark();
                Ok(Variant::empty())
            }
            _ => Err(refused(&format!(
                "{}.{} is unavailable",
                if tabs(&control) { "Tab" } else { "Page" },
                name.unwrap_or("[default]")
            ))),
        }
    }

    pub(crate) fn invoke_hal(
        &self,
        name: Option<&str>,
        kind: DynamicMemberKind,
        args: &[calcvba_com::DynamicCallArg],
    ) -> Result<Variant, TypedFault> {
        let (values, _) = crate::projection::unpack_dynamic_args(args);
        self.invoke(name, kind, &values)
    }
}

/// The page list behind `reference`, for the interpreter's calls.
pub(crate) fn lookup_pages(reference: &ObjectRef) -> Option<Rc<PageList>> {
    let object = HostObject::from_object_ref(reference)?;
    object.payload()?.downcast_ref::<PageList>()?.own.upgrade()
}

/// The page or tab behind `reference`.
pub(crate) fn lookup_page(reference: &ObjectRef) -> Option<Rc<PageItem>> {
    let object = HostObject::from_object_ref(reference)?;
    object.payload()?.downcast_ref::<PageItem>()?.own.upgrade()
}

macro_rules! services {
    ($type:ty) => {
        impl HostObjectServices for $type {
            fn resolve_interface(&self, interface: InterfaceId) -> Result<HostObject, i32> {
                let own = self.own.upgrade().ok_or(91)?;
                let identity = Rc::as_ptr(&own).cast();
                // SAFETY: the retained payload and the services keep this identity live.
                Ok(unsafe { HostObject::new_with_services(interface, vec![], own.clone(), identity, own) })
            }

            fn invoke_early(
                &self,
                call: &EarlyMemberCall<'_>,
                args: &mut [Variant],
                _context: &mut TypedContext,
            ) -> Result<Variant, TypedFault> {
                let name = (call.member_id != 0 || !call.name.is_empty()).then_some(call.name);
                self.invoke(name, call.kind, args)
            }

            fn invoke_dynamic(
                &self,
                call: &DynamicMemberCall,
                args: &mut [Variant],
                _context: &mut TypedContext,
            ) -> Result<Variant, TypedFault> {
                self.invoke(call.name.as_deref(), call.kind, args)
            }
        }
    };
}
services!(PageList);
services!(PageItem);
