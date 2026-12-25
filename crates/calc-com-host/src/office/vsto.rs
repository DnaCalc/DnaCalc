//! Add-ins made with Visual Studio's Office tools (VSTO), started by Microsoft's own runtime where it is installed.
//!
//! Microsoft documents the host's part (`IManagedAddin`, in the unmanaged API reference for Office development): such an add-in has
//! no class of its own in the registry but a `Manifest` value beside its `LoadBehavior`. The application makes the runtime's
//! loader by its class id and calls `Load` with that value and its Application object, and later `Unload`.
//!
//! The documentation doesn't say how the application then reaches the ribbon and the panes. We ask the loader for the documented
//! interfaces, itself and as services, since `AddInBase.RequestService` answers each by its interface's GUID.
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

impl IDTExtensibility2_Impl for Loaded_Impl {
    unsafe fn OnConnection(&self, application: *mut c_void, _: i32, _: *mut c_void, _: *mut *mut SAFEARRAY) -> HRESULT {
        unsafe { self.loader.Load(self.manifest.as_ptr(), application) }
    }
    unsafe fn OnDisconnection(&self, _: i32, _: *mut *mut SAFEARRAY) -> HRESULT {
        unsafe { self.loader.Unload() }
    }
    unsafe fn OnAddInsUpdate(&self, _: *mut *mut SAFEARRAY) -> HRESULT {
        S_OK
    }
    unsafe fn OnStartupComplete(&self, _: *mut *mut SAFEARRAY) -> HRESULT {
        S_OK
    }
    unsafe fn OnBeginShutdown(&self, _: *mut *mut SAFEARRAY) -> HRESULT {
        S_OK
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

/// What Microsoft's loader answers for the interfaces we ask it for, once it has loaded an installed add-in.
#[cfg(test)]
#[test]
#[ignore = "needs the key name of an installed VSTO add-in for Excel in VSTO_ADDIN, and Microsoft's VSTO runtime"]
fn what_the_installed_runtime_offers() {
    let _apartment = crate::tests::Apartment::new();
    let named = std::env::var("VSTO_ADDIN").expect("VSTO_ADDIN");
    let found = registered_addins(true).unwrap().into_iter().find(|addin| addin.progid.eq_ignore_ascii_case(&named)).unwrap();
    let projection = crate::Projection::new(0, Rc::new(crate::NoWorksheetAddins)).unwrap();
    let application = projection.application().unwrap();
    let loader: IManagedAddin = unsafe { CoCreateInstance(&LOADER, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let ask = |when: &str| {
        for (name, iid) in [
            ("IServiceProvider", IServiceProvider::IID),
            ("IDispatch", IDispatch::IID),
            ("IDTExtensibility2", IDTExtensibility2::IID),
            ("IRibbonExtensibility", IRibbonExtensibility::IID),
            ("ICustomTaskPaneConsumer", crate::interfaces::ICustomTaskPaneConsumer::IID),
        ] {
            let mut itself = ptr::null_mut();
            let answer = unsafe { loader.query(&iid, &mut itself) };
            let mut lines = format!("{when} {name}: itself {:#010x}", answer.0);
            if !itself.is_null() {
                drop(unsafe { IUnknown::from_raw(itself) });
            }
            if let Ok(services) = loader.cast::<IServiceProvider>() {
                for (as_what, wanted) in [("same", iid), ("IUnknown", IUnknown::IID), ("IDispatch", IDispatch::IID)] {
                    let mut service = ptr::null_mut();
                    let answer = unsafe { (Interface::vtable(&services).QueryService)(services.as_raw(), &iid, &wanted, &mut service) };
                    lines += &format!(", service as {as_what} {:#010x}", answer.0);
                    if !service.is_null() {
                        drop(unsafe { IUnknown::from_raw(service) });
                    }
                }
            }
            println!("{lines}");
        }
    };
    ask("before");
    println!("Load {:?}", unsafe { loader.Load(BSTR::from(found.manifest.unwrap()).as_ptr(), application.as_raw()) });
    ask("after");
    println!("Unload {:?}", unsafe { loader.Unload() });
}
