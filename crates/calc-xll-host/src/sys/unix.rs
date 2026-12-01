//! Unix module loading: `dlopen` of an add-in built from the C API source against the portable
//! xlcall header. A Windows `.xll` (a PE file) is not loadable here and `dlopen` says so.
use std::{
    cell::Cell,
    ffi::{CStr, CString, c_void},
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
};

pub(crate) struct Module {
    pub handle: *mut c_void,
    pub path: PathBuf,
    /// The measured xlOil 0.22.1 loader is a Windows image: never true here.
    pub(crate) measured_xloil: bool,
    pub(crate) delay_cleanup: Cell<bool>,
    /// A native async handle was issued for a function of this module. Its add-in thread may run
    /// module code after `xlAsyncReturn`, so the image stays loaded: `Drop` never calls `dlclose`.
    pub(crate) async_issued: Cell<bool>,
}

/// The glibc `link_map` head: the load address and the path the library was loaded from.
#[repr(C)]
struct LinkMap {
    base: usize,
    name: *const libc::c_char,
}
/// The path a loaded library was found at, as the dynamic linker recorded it.
#[cfg(target_os = "linux")]
fn loaded_path(handle: *mut c_void) -> Option<PathBuf> {
    let mut map = std::ptr::null_mut::<LinkMap>();
    let status = unsafe { libc::dlinfo(handle, libc::RTLD_DI_LINKMAP, (&mut map as *mut *mut LinkMap).cast()) };
    if status != 0 || map.is_null() {
        return None;
    }
    let name = unsafe { (*map).name };
    if name.is_null() {
        return None;
    }
    let text = unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned();
    (!text.is_empty()).then(|| PathBuf::from(text))
}
#[cfg(not(target_os = "linux"))]
fn loaded_path(_handle: *mut c_void) -> Option<PathBuf> {
    None
}

fn last_error() -> String {
    let text = unsafe { libc::dlerror() };
    if text.is_null() {
        "unknown dlopen error".into()
    } else {
        unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
    }
}

/// The handle of an already loaded module by full path, or null. Takes no new reference.
pub(crate) fn module_handle_by_path(path: &Path) -> *mut c_void {
    let Ok(name) = CString::new(path.as_os_str().as_encoded_bytes()) else {
        return std::ptr::null_mut();
    };
    let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD) };
    if !handle.is_null() {
        unsafe { libc::dlclose(handle) };
    }
    handle
}
pub(crate) fn current_thread_id() -> u32 {
    #[cfg(target_os = "linux")]
    {
        unsafe { libc::syscall(libc::SYS_gettid) as u32 }
    }
    #[cfg(not(target_os = "linux"))]
    {
        unsafe { libc::pthread_self() as usize as u32 }
    }
}
/// The handle of the host executable's own symbol table, the Unix analogue of its module base.
pub(crate) fn process_instance() -> usize {
    unsafe { libc::dlopen(std::ptr::null(), libc::RTLD_NOW) as usize }
}
/// The current thread's stack bounds (low, high); (0, 0) where the platform does not say.
pub(crate) fn stack_limits() -> (usize, usize) {
    #[cfg(target_os = "linux")]
    unsafe {
        let mut attr: libc::pthread_attr_t = std::mem::zeroed();
        if libc::pthread_getattr_np(libc::pthread_self(), &mut attr) != 0 {
            return (0, 0);
        }
        let (mut base, mut size) = (std::ptr::null_mut::<c_void>(), 0usize);
        let status = libc::pthread_attr_getstack(&attr, &mut base, &mut size);
        libc::pthread_attr_destroy(&mut attr);
        if status != 0 {
            return (0, 0);
        }
        (base as usize, base as usize + size)
    }
    #[cfg(not(target_os = "linux"))]
    {
        (0, 0)
    }
}
/// There is no XLCALL32.DLL on Unix: the add-in reaches the host through its own xlcall source.
pub(crate) fn bind_companion() -> Option<PathBuf> {
    None
}

impl fmt::Debug for Module {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Module").field(&self.path).finish()
    }
}
impl Module {
    fn wrap(handle: *mut c_void, path: PathBuf) -> Rc<Self> {
        Rc::new(Self {
            handle,
            path,
            measured_xloil: false,
            delay_cleanup: Cell::new(false),
            async_issued: Cell::new(false),
        })
    }
    fn open(path: &Path, flags: i32) -> Result<*mut c_void, String> {
        let name = CString::new(path.as_os_str().as_encoded_bytes())
            .map_err(|_| "NUL in module path".to_string())?;
        unsafe { libc::dlerror() };
        let handle = unsafe { libc::dlopen(name.as_ptr(), flags) };
        if handle.is_null() {
            Err(format!("dlopen {}: {}", path.display(), last_error()))
        } else {
            Ok(handle)
        }
    }
    /// Load an add-in by its full path. `RTLD_LOCAL`: its symbols stay out of the host's namespace.
    pub(crate) fn load(path: &Path) -> Result<Rc<Self>, String> {
        let path = std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let handle = Self::open(&path, libc::RTLD_NOW | libc::RTLD_LOCAL)?;
        Ok(Self::wrap(handle, path))
    }
    /// A module already in the process, by path or name. The host executable answers to its own path.
    pub(crate) fn loaded(name: &str) -> Result<Rc<Self>, String> {
        let path = Path::new(name);
        if let (Ok(exe), Ok(given)) = (std::env::current_exe(), std::fs::canonicalize(path))
            && exe == given
        {
            let handle = unsafe { libc::dlopen(std::ptr::null(), libc::RTLD_NOW) };
            return Ok(Self::wrap(handle, exe));
        }
        let handle = Self::open(path, libc::RTLD_NOW | libc::RTLD_NOLOAD)
            .map_err(|_| format!("registration module is not loaded: {name}"))?;
        let full = loaded_path(handle)
            .or_else(|| std::fs::canonicalize(path).ok())
            .unwrap_or_else(|| path.to_path_buf());
        Ok(Self::wrap(handle, full))
    }
    /// A module as CALL and REGISTER.ID open it: one already in the process, otherwise `dlopen`.
    pub(crate) fn open_library(name: &str) -> Result<Rc<Self>, String> {
        if let Ok(module) = Self::loaded(name) {
            return Ok(module);
        }
        let handle = Self::open(Path::new(name), libc::RTLD_NOW | libc::RTLD_LOCAL)?;
        let full = loaded_path(handle)
            .or_else(|| std::fs::canonicalize(name).ok())
            .unwrap_or_else(|| PathBuf::from(name));
        Ok(Self::wrap(handle, full))
    }
    /// Hand the host callback to an add-in built from the portable xlcall source. Its `Excel12v`
    /// reaches the dispatcher only through this binding, so an add-in without it is refused.
    pub(crate) fn bind_host(&self) -> Result<(), String> {
        let bind = self.address("DnaCalcBindMdCallBack12").map_err(|_| {
            format!(
                "{} is not built against the portable xlcall header (no DnaCalcBindMdCallBack12 export)",
                self.path.display()
            )
        })?;
        // ubs:ignore -- the export has this fixed signature in xlcall.c and comes from the leased module.
        let bind: unsafe extern "C" fn(
            unsafe extern "C" fn(i32, i32, *const *mut calc_xll_abi::XlOper12, *mut calc_xll_abi::XlOper12) -> i32,
        ) = unsafe { std::mem::transmute(bind) };
        unsafe { bind(crate::callbacks::md_callback12) };
        Ok(())
    }
    /// Runtime initialization limits are measured for Windows hosts only.
    pub(crate) fn reserve_runtime_initialization(&self) -> Result<(), String> {
        Ok(())
    }
    pub(crate) fn address(&self, name: &str) -> Result<usize, String> {
        let symbol = CString::new(name).map_err(|_| "NUL in XLL export name")?;
        let ptr = unsafe { libc::dlsym(self.handle, symbol.as_ptr()) };
        if ptr.is_null() {
            Err(format!("missing export {name} in {}", self.path.display()))
        } else {
            Ok(ptr as usize)
        }
    }
    pub(crate) fn ordinal(&self, ordinal: u16) -> Result<usize, String> {
        Err(format!("missing export ordinal {ordinal}: ordinal exports are a Windows concept"))
    }
}
impl Drop for Module {
    fn drop(&mut self) {
        if self.async_issued.get() {
            return;
        }
        unsafe { libc::dlclose(self.handle) };
    }
}
