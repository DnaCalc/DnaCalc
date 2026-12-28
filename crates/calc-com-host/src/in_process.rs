//! DnaCalc.Application served from a library, in the client's own process (dc-nqe35): what the exported functions
//! of an in-process COM server do. Every `CreateObject` makes an application of its own, as a started Excel is one.
//! It ends when the client lets go of the last object of it.
use crate::{
    Projection,
    automation::APPLICATION_CLSID,
    registration::{self, HkcuClasses, TYPELIB_FILE},
};
use std::{
    cell::RefCell,
    ffi::c_void,
    mem::ManuallyDrop,
    os::windows::ffi::OsStringExt,
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_POINTER, HMODULE, S_OK},
        System::{
            Com::{IClassFactory, IClassFactory_Impl},
            LibraryLoader::{
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                GetModuleFileNameW, GetModuleHandleExW,
            },
        },
    },
    core::{BOOL, Error, GUID, HRESULT, IUnknown, Interface, PCWSTR, Ref, implement},
};

/// Makes the application a client asked for, with its object model bound.
pub type Make = fn() -> Result<Rc<Projection>, String>;

thread_local! {
    /// The applications that clients of this thread hold. It is not dropped when the thread ends: an application
    /// that a client still holds then has nothing left to end on.
    static APPLICATIONS: ManuallyDrop<RefCell<Vec<Rc<Projection>>>> = const { ManuallyDrop::new(RefCell::new(Vec::new())) };
}

#[implement(IClassFactory, Agile = false)]
struct Factory(Make);

impl Factory_Impl {
    fn make(&self) -> Result<Rc<Projection>, String> {
        let projection = (self.0)()?;
        let ending = Rc::downgrade(&projection);
        projection.when_unused(Rc::new(move || {
            let ended = APPLICATIONS.with(|held| {
                let mut held = held.borrow_mut();
                let at = held.iter().position(|it| std::ptr::eq(Rc::as_ptr(it), ending.as_ptr()))?;
                Some(held.remove(at))
            });
            drop(ended);
        }));
        APPLICATIONS.with(|held| held.borrow_mut().push(projection.clone()));
        Ok(projection)
    }
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(Error::from_hresult(E_POINTER));
        }
        unsafe { out.write(std::ptr::null_mut()) };
        if !outer.is_null() {
            return Err(Error::from_hresult(CLASS_E_NOAGGREGATION));
        }
        // A panic must not cross into the client.
        let made = catch_unwind(AssertUnwindSafe(|| self.make().and_then(|projection| projection.application())))
            .unwrap_or_else(|_| Err("DNA Calc could not start".into()));
        let application = made.map_err(|why| Error::new(E_FAIL, why))?;
        // Letting go of `application` ends it when the client got no reference.
        unsafe { application.query(iid, out) }.ok()
    }

    /// The library stays loaded in any case ([`can_unload`]).
    fn LockServer(&self, _: BOOL) -> windows::core::Result<()> {
        Ok(())
    }
}

/// `DllGetClassObject`: the factory of DnaCalc.Application, the one class there is.
///
/// # Safety
/// The arguments are those COM passes.
pub unsafe fn get_class_object(clsid: *const GUID, iid: *const GUID, out: *mut *mut c_void, make: Make) -> HRESULT {
    if out.is_null() || iid.is_null() || clsid.is_null() {
        return E_POINTER;
    }
    unsafe {
        out.write(std::ptr::null_mut());
        if *clsid != APPLICATION_CLSID {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        IClassFactory::from(Factory(make)).query(iid, out)
    }
}

/// `DllCanUnloadNow`: never. The threads that used the library keep state in it until they end.
pub fn can_unload() -> HRESULT {
    windows::Win32::Foundation::S_FALSE
}

/// The file of this library.
pub fn library_path() -> Result<PathBuf, String> {
    let mut module = HMODULE::default();
    let here = PCWSTR(library_path as *const () as *const u16);
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            here,
            &mut module,
        )
    }
    .map_err(|why| why.to_string())?;
    let mut name = vec![0u16; 32_768];
    let length = unsafe { GetModuleFileNameW(Some(module), &mut name) } as usize;
    if length == 0 || length == name.len() {
        return Err(Error::from_win32().to_string());
    }
    Ok(std::ffi::OsString::from_wide(&name[..length]).into())
}

fn type_library() -> PathBuf {
    let named = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let settings = named("DNACALC_SETTINGS_DIR")
        .or_else(|| named("LOCALAPPDATA").map(|folder| folder.join(calc_identity::THIS.windows_folder)))
        .unwrap_or_else(|| std::env::temp_dir().join(calc_identity::THIS.windows_folder));
    registration::folder(&settings).join(TYPELIB_FILE)
}

/// `DllRegisterServer`: registers this file for the current user, and writes the type library.
pub fn register() -> Result<(), String> {
    let (dll, tlb) = (library_path()?, type_library());
    let folder = tlb.parent().ok_or("the type library has no folder")?;
    std::fs::create_dir_all(folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    crate::write_type_library(&tlb)?;
    let mut own = HkcuClasses::OWN;
    registration::register_library(&mut own, &HkcuClasses::OTHER, &dll, &tlb)
}

/// `DllUnregisterServer`: takes back what [`register`] wrote.
pub fn unregister() -> Result<(), String> {
    let mut own = HkcuClasses::OWN;
    registration::unregister_library(&mut own, &HkcuClasses::OTHER, &type_library()).map(|_| ())
}

/// The status `regsvr32` shows for `outcome`, with the reason in the thread's error object.
pub fn status(outcome: Result<(), String>) -> HRESULT {
    match outcome {
        Ok(()) => S_OK,
        Err(why) => {
            let _ = crate::runtime::error(&calc_object_model::AutoError::excel(0, why), std::ptr::null_mut());
            E_FAIL
        }
    }
}
