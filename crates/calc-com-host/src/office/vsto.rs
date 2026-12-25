//! Add-ins made with Visual Studio's Office tools (VSTO), started by Microsoft's own runtime where it is installed.
//!
//! Microsoft documents the host's part (`IManagedAddin`, in the unmanaged API reference for Office development): such an add-in has
//! no class of its own in the registry but a `Manifest` value beside its `LoadBehavior`. The application makes the runtime's
//! loader by its class id and calls `Load` with that value and its Application object, and later `Unload`.
//!
//! The documentation doesn't say how the application then reaches the ribbon and the panes. Asked for the documented interfaces, the
//! runtime of 2010 (10.0.60910) has none before `Load`. Afterwards it has `IDTExtensibility2`, `ICustomTaskPaneConsumer`, `IDispatch` and
//! `IServiceProvider`. So we call the first as for any COM add-in, and ask for the ribbon as a service, since
//! `AddInBase.RequestService` answers each interface by its GUID.
use super::*;
use crate::interfaces::{IDTExtensibility2_Impl, IManagedAddin};
use std::ffi::c_void;
use windows::core::{IUnknown, implement};

/// The class of the loader, `VSTOLoader.dll` where Microsoft's runtime is installed.
pub(super) const LOADER: GUID = GUID::from_u128(0x99D651D7_5F7C_470E_8A3B_774D5D9536AC);

/// The loader of one add-in, in the shape that every other add-in has.
#[implement(IDTExtensibility2, Agile = false)]
struct Loaded {
    loader: IManagedAddin,
    manifest: BSTR,
}

/// Start the runtime's loader for the add-in of `manifest`. `OnConnection` of the first loads the add-in; the second is asked
/// for what the add-in offers.
pub(super) fn loader(manifest: &str) -> windows::core::Result<(IDTExtensibility2, IUnknown)> {
    let loader: IManagedAddin = unsafe { CoCreateInstance(&LOADER, None, CLSCTX_INPROC_SERVER) }?;
    let asked = loader.cast()?;
    Ok((Loaded { loader, manifest: BSTR::from(manifest) }.into(), asked))
}

/// The interface `I` of a loaded add-in: its loader's, or a service of it.
pub(super) fn offered<I: Interface>(loader: &IUnknown) -> windows::core::Result<I> {
    loader.cast::<I>().or_else(|_| {
        let services = loader.cast::<IServiceProvider>()?;
        // An add-in without it answers in many ways. All mean that it isn't there.
        unsafe { services.QueryService::<I>(&I::IID) }
            .or_else(|_| unsafe { services.QueryService::<IUnknown>(&I::IID) }?.cast())
            .map_err(|_| E_NOINTERFACE.into())
    })
}

impl Loaded {
    /// The add-in's own events. The loader has them once it has loaded the add-in, and an add-in may be without.
    fn events(&self) -> Option<IDTExtensibility2> {
        self.loader.cast().ok()
    }
}

impl IDTExtensibility2_Impl for Loaded_Impl {
    unsafe fn OnConnection(&self, application: *mut c_void, mode: i32, addin: *mut c_void, custom: *mut *mut SAFEARRAY) -> HRESULT {
        let loaded = unsafe { self.loader.Load(self.manifest.as_ptr(), application) };
        match self.events() {
            Some(events) if loaded.is_ok() => unsafe { events.OnConnection(application, mode, addin, custom) },
            _ => loaded,
        }
    }
    unsafe fn OnDisconnection(&self, mode: i32, custom: *mut *mut SAFEARRAY) -> HRESULT {
        let heard = self.events().map_or(S_OK, |events| unsafe { events.OnDisconnection(mode, custom) });
        let unloaded = unsafe { self.loader.Unload() };
        if heard.is_err() { heard } else { unloaded }
    }
    unsafe fn OnAddInsUpdate(&self, custom: *mut *mut SAFEARRAY) -> HRESULT {
        self.events().map_or(S_OK, |events| unsafe { events.OnAddInsUpdate(custom) })
    }
    unsafe fn OnStartupComplete(&self, custom: *mut *mut SAFEARRAY) -> HRESULT {
        self.events().map_or(S_OK, |events| unsafe { events.OnStartupComplete(custom) })
    }
    unsafe fn OnBeginShutdown(&self, custom: *mut *mut SAFEARRAY) -> HRESULT {
        self.events().map_or(S_OK, |events| unsafe { events.OnBeginShutdown(custom) })
    }
}

impl IDispatch_Impl for Loaded_Impl {
    fn GetTypeInfoCount(&self) -> windows::core::Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> windows::core::Result<ITypeInfo> {
        Err(E_NOTIMPL.into())
    }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> windows::core::Result<()> {
        Err(DISP_E_UNKNOWNNAME.into())
    }
    fn Invoke(
        &self,
        _: i32,
        _: *const GUID,
        _: u32,
        _: DISPATCH_FLAGS,
        _: *const DISPPARAMS,
        _: *mut VARIANT,
        _: *mut EXCEPINFO,
        _: *mut u32,
    ) -> windows::core::Result<()> {
        Err(DISP_E_MEMBERNOTFOUND.into())
    }
}

/// What Microsoft's loader answers for the interfaces we ask it for, once an installed add-in is connected as the program connects it.
#[cfg(test)]
#[test]
#[ignore = "needs the key name of an installed VSTO add-in for Excel in VSTO_ADDIN, and Microsoft's VSTO runtime"]
fn what_the_installed_runtime_offers() {
    let _apartment = crate::tests::Apartment::new();
    let named = std::env::var("VSTO_ADDIN").expect("VSTO_ADDIN");
    let projection = crate::Projection::new(0, Rc::new(crate::NoWorksheetAddins)).unwrap();
    projection.set_registered_com_addins(true).unwrap();
    projection.com_addins().unwrap();
    println!("connected {:?}", projection.connect_com_addin(&named, true));
    let office = &projection.state.office;
    let node = office.children(&office.addins().unwrap()).into_iter().find(|node| {
        node.addin.borrow().as_ref().is_some_and(|data| data.progid.eq_ignore_ascii_case(&named))
    });
    let data = node.unwrap().addin.borrow().clone().unwrap();
    let loader = data.loader.borrow().clone().expect("the loader");
    let interfaces = [
        ("null", GUID::zeroed()),
        ("IUnknown", IUnknown::IID),
        ("IDispatch", IDispatch::IID),
        ("IServiceProvider", IServiceProvider::IID),
        ("IDTExtensibility2", IDTExtensibility2::IID),
        ("IRibbonExtensibility", IRibbonExtensibility::IID),
        ("ICustomTaskPaneConsumer", crate::interfaces::ICustomTaskPaneConsumer::IID),
    ];
    let ask = |when: &str| {
        for (name, iid) in &interfaces {
            let mut itself = ptr::null_mut();
            println!("{when} {name}: itself {:#010x}", unsafe { loader.query(iid, &mut itself) }.0);
            if !itself.is_null() {
                drop(unsafe { IUnknown::from_raw(itself) });
            }
        }
        let services: IServiceProvider = loader.cast().unwrap();
        for (service, sid) in &interfaces {
            let mut line = format!("{when} service {service}:");
            for (wanted, iid) in &interfaces[1..] {
                let mut found = ptr::null_mut();
                let answer = unsafe { (Interface::vtable(&services).QueryService)(services.as_raw(), sid, iid, &mut found) };
                line += &format!(" {wanted} {:#010x}", answer.0);
                if !found.is_null() {
                    let found = unsafe { IUnknown::from_raw(found) };
                    let ribbon = found.cast::<IRibbonExtensibility>().is_ok();
                    line += if ribbon { " (has a ribbon)" } else { " (has no ribbon)" };
                }
            }
            println!("{line}");
        }
    };
    ask("connected");
    if let Ok(events) = loader.cast::<IDTExtensibility2>() {
        let mut custom = unsafe { SafeArrayCreateVector(VT_VARIANT, 0, 0) };
        println!("OnStartupComplete {:?}", unsafe { events.OnStartupComplete(&mut custom) });
        ask("started");
    }
    println!("disconnected {:?}", projection.connect_com_addin(&named, false));
}
