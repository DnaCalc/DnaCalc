//! `For Each` over a collection from a COM client: the object that `_NewEnum` gives.
use calc_object_model::{Descriptor, InterfaceId};
use std::{cell::Cell, ptr};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, Ole::*, Variant::*},
    },
    core::{GUID, HRESULT, IUnknown, Interface, implement},
};

/// The dispatch identifier of `_NewEnum` in every type library.
pub(crate) const NEW_ENUM: i32 = -4;

/// The items of a collection by its own `Count` and `Item`, as the client could ask for them itself. Each item is
/// asked for when the client comes to it.
#[implement(IEnumVARIANT, Agile = false)]
struct Items {
    collection: IDispatch,
    members: Members,
    /// The number of the next item, from 1.
    next: Cell<i32>,
}

#[derive(Clone, Copy)]
struct Members {
    count: i32,
    item: i32,
    /// The number that the collection gives its first item.
    first: i32,
    /// A range of several areas gives the cells of each in turn, or with `view` its rows or columns.
    areas: Option<i32>,
    view: Option<i32>,
}

/// The enumerator of `collection`; `None` for an object without the members that it needs.
pub(crate) fn items(interface: InterfaceId, view: Option<&str>, collection: IDispatch) -> Option<IUnknown> {
    let members = Descriptor::get().members(interface);
    let id = |name: &str| members.iter().find(|member| member.name == name).map(|member| member.dispid);
    let members = Members { count: id("CountLarge").or_else(|| id("Count"))?, item: id("Item")?, first: Descriptor::get().first_item(interface), areas: id("Areas"), view: view.and_then(id) };
    let items: IEnumVARIANT = Items { collection, members, next: Cell::new(1) }.into();
    items.cast().ok()
}

fn ask(object: &IDispatch, dispid: i32, index: Option<i32>) -> windows::core::Result<VARIANT> {
    let mut argument = VARIANT::from(index.unwrap_or_default());
    let params = DISPPARAMS {
        rgvarg: if index.is_some() { &mut argument } else { ptr::null_mut() },
        rgdispidNamedArgs: ptr::null_mut(),
        cArgs: u32::from(index.is_some()),
        cNamedArgs: 0,
    };
    let mut result = VARIANT::default();
    let kind = DISPATCH_METHOD | DISPATCH_PROPERTYGET;
    unsafe { object.Invoke(dispid, &GUID::zeroed(), 0, kind, &params, Some(&mut result), None, None) }?;
    Ok(result)
}

impl Items {
    fn count(&self, object: &IDispatch) -> windows::core::Result<f64> {
        f64::try_from(&ask(object, self.members.count, None)?)
    }

    /// The item with this number, from 1; `None` behind the last one.
    fn item(&self, number: i32) -> windows::core::Result<Option<VARIANT>> {
        let Some(areas) = self.members.areas else {
            let there = f64::from(number) <= self.count(&self.collection)?;
            return there.then(|| ask(&self.collection, self.members.item, Some(number - 1 + self.members.first))).transpose();
        };
        let areas = IDispatch::try_from(&ask(&self.collection, areas, None)?)?;
        let ids = |object: &IDispatch, name: windows::core::PCWSTR| {
            let mut dispid = 0;
            unsafe { object.GetIDsOfNames(&GUID::zeroed(), &name, 1, 0, &mut dispid) }.map(|()| dispid)
        };
        let (count, item) = (ids(&areas, windows::core::w!("Count"))?, ids(&areas, windows::core::w!("Item"))?);
        let count = i32::try_from(&ask(&areas, count, None)?)?;
        if count == 1 {
            let there = f64::from(number) <= self.count(&self.collection)?;
            return there.then(|| ask(&self.collection, self.members.item, Some(number))).transpose();
        }
        let mut before = 0.0;
        for area in 1..=count {
            let mut area = IDispatch::try_from(&ask(&areas, item, Some(area))?)?;
            if let Some(view) = self.members.view {
                area = IDispatch::try_from(&ask(&area, view, None)?)?;
            }
            let cells = self.count(&area)?;
            if f64::from(number) <= before + cells {
                return ask(&area, self.members.item, Some((f64::from(number) - before) as i32)).map(Some);
            }
            before += cells;
        }
        Ok(None)
    }
}

impl IEnumVARIANT_Impl for Items_Impl {
    fn Next(&self, wanted: u32, items: *mut VARIANT, given: *mut u32) -> HRESULT {
        if !given.is_null() {
            unsafe { *given = 0 };
        }
        if items.is_null() || given.is_null() && wanted != 1 {
            return E_POINTER;
        }
        for place in 0..wanted {
            let item = match self.item(self.next.get()) {
                Ok(Some(item)) => item,
                Ok(None) => return S_FALSE,
                Err(why) => {
                    // Nothing is given with an error, so the client has nothing to release.
                    for earlier in 0..place {
                        unsafe { ptr::replace(items.add(earlier as usize), VARIANT::default()) };
                    }
                    if !given.is_null() {
                        unsafe { *given = 0 };
                    }
                    return why.code();
                }
            };
            unsafe { items.add(place as usize).write(item) };
            self.next.set(self.next.get() + 1);
            if !given.is_null() {
                unsafe { *given = place + 1 };
            }
        }
        S_OK
    }

    fn Skip(&self, count: u32) -> HRESULT {
        for _ in 0..count {
            match self.item(self.next.get()) {
                Ok(Some(_)) => self.next.set(self.next.get() + 1),
                Ok(None) => return S_FALSE,
                Err(why) => return why.code(),
            }
        }
        S_OK
    }

    fn Reset(&self) -> windows::core::Result<()> {
        self.next.set(1);
        Ok(())
    }

    fn Clone(&self) -> windows::core::Result<IEnumVARIANT> {
        let (collection, next) = (self.collection.clone(), self.next.clone());
        Ok(Items { collection, members: self.members, next }.into())
    }
}
