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
    /// Its functions are left out of the published tables (`XllHost::withdraw`).
    pub(crate) withdrawn: Cell<bool>,
    /// Its functions that finished a call while RTD ran, as the owner's tables name them.
    pub(crate) rtd_providers: std::cell::RefCell<std::collections::BTreeSet<crate::RtdProvider>>,
    /// A native async handle was issued for a function of this module. Its add-in thread may run
    /// module code after `xlAsyncReturn`, so the image stays loaded: `Drop` never calls `dlclose`.
    pub(crate) async_issued: Cell<bool>,
    /// xlAutoFree12, looked up on first use (dc-xiqbe.4): every DLLFree return asks for it.
    auto_free12: std::cell::OnceCell<Result<usize, String>>,
    /// How many times the loader's symbol table was queried through `address`.
    pub(crate) address_lookups: Cell<u32>,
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
/// dyld doesn't say which file a handle is for, so each loaded image is asked for by its path until
/// one answers with this handle. dyld keeps flags in a handle's two lowest bits.
#[cfg(target_os = "macos")]
fn loaded_path(handle: *mut c_void) -> Option<PathBuf> {
    let same = |other: *mut c_void| !other.is_null() && (other as usize) & !3 == (handle as usize) & !3;
    loaded_images().find(|path| same(module_handle_by_path(path)))
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn loaded_path(_handle: *mut c_void) -> Option<PathBuf> {
    None
}
/// The paths of the images in this process, the program itself first. Another thread can load or
/// unload one meanwhile: a number past the end has no name and is left out.
#[cfg(target_os = "macos")]
#[allow(deprecated)] // libc names another crate for these; they are dyld's own, documented functions
fn loaded_images() -> impl Iterator<Item = PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    (0..unsafe { libc::_dyld_image_count() }).filter_map(|index| {
        let name = unsafe { libc::_dyld_get_image_name(index) };
        (!name.is_null()).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(unsafe { CStr::from_ptr(name) }.to_bytes())))
    })
}

/// The full path of a loaded library whose file name is `name` (no directory part). Windows
/// resolves a bare module name among the modules in the process; `dlopen(RTLD_NOLOAD)` only
/// matches the string a library was opened with, so walk the loaded objects instead.
#[cfg(target_os = "linux")]
fn loaded_path_by_file_name(name: &str) -> Option<PathBuf> {
    struct Search<'a> {
        name: &'a str,
        found: Option<PathBuf>,
    }
    unsafe extern "C" fn visit(info: *mut libc::dl_phdr_info, _size: libc::size_t, data: *mut c_void) -> libc::c_int {
        let search = unsafe { &mut *data.cast::<Search>() };
        let path = unsafe { (*info).dlpi_name };
        if path.is_null() {
            return 0;
        }
        let path = PathBuf::from(unsafe { CStr::from_ptr(path) }.to_string_lossy().into_owned());
        if path.file_name().is_some_and(|file| file == search.name) {
            search.found = Some(path);
            return 1;
        }
        0
    }
    let mut search = Search { name, found: None };
    unsafe { libc::dl_iterate_phdr(Some(visit), (&mut search as *mut Search).cast()) };
    search.found
}
#[cfg(target_os = "macos")]
fn loaded_path_by_file_name(name: &str) -> Option<PathBuf> {
    loaded_images().find(|path| path.file_name().is_some_and(|file| file == name))
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn loaded_path_by_file_name(_name: &str) -> Option<PathBuf> {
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
/// The sign of the function wizard is a window, which only Windows has.
pub(crate) struct Wizard;
impl Wizard {
    pub(crate) fn open() -> Self {
        Self
    }
}
pub(crate) fn current_thread_id() -> u32 {
    #[cfg(target_os = "linux")]
    {
        // Asked several times by every add-in call, and a system call each time.
        thread_local!(static ID: u32 = unsafe { libc::syscall(libc::SYS_gettid) as u32 });
        ID.with(|id| *id)
    }
    #[cfg(not(target_os = "linux"))]
    {
        // A number of our own: a thread's handle does not fit in 32 bits.
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        thread_local!(static ID: u32 = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        ID.with(|id| *id)
    }
}
/// The handle of the host executable's own symbol table, the Unix analogue of its module base.
pub(crate) fn process_instance() -> usize {
    static INSTANCE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *INSTANCE.get_or_init(|| unsafe { libc::dlopen(std::ptr::null(), libc::RTLD_NOW) as usize })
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
    #[cfg(target_os = "macos")]
    unsafe {
        // The address is the stack's high end: it grows down from there.
        let thread = libc::pthread_self();
        let high = libc::pthread_get_stackaddr_np(thread) as usize;
        (high.saturating_sub(libc::pthread_get_stacksize_np(thread)), high)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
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
            withdrawn: Cell::new(false),
            rtd_providers: Default::default(),
            async_issued: Cell::new(false),
            auto_free12: std::cell::OnceCell::new(),
            address_lookups: Cell::new(0),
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
        let by_file_name = (path.components().count() == 1).then(|| loaded_path_by_file_name(name)).flatten();
        let handle = Self::open(by_file_name.as_deref().unwrap_or(path), libc::RTLD_NOW | libc::RTLD_NOLOAD)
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
    /// Hand the host callback to an add-in before xlAutoOpen. Either our `DnaCalcBindMdCallBack12`
    /// (the portable xlcall source) or the Excel 2010 SDK / Excel-DNA `SetExcel12EntryPt` takes it
    /// (dc-xiqbe.3); an add-in with neither cannot reach the dispatcher and is refused.
    pub(crate) fn bind_host(&self) -> Result<(), String> {
        let bind = self.address("DnaCalcBindMdCallBack12").or_else(|_| self.address("SetExcel12EntryPt")).map_err(|_| {
            format!(
                "{} exports neither DnaCalcBindMdCallBack12 nor SetExcel12EntryPt: no way to hand it the host callback",
                self.path.display()
            )
        })?;
        // ubs:ignore -- both exports take the one callback pointer; they come from the leased module.
        let bind: unsafe extern "C" fn(
            unsafe extern "C" fn(i32, i32, *const *mut calc_xll_abi::XlOper12, *mut calc_xll_abi::XlOper12) -> i32,
        ) = unsafe { std::mem::transmute(bind) };
        unsafe { bind(crate::callbacks::md_callback12) };
        // Optional: an add-in that can queue macros takes the doorbell too (dc-f3f0p).
        if let Ok(doorbell) = self.address("DnaCalcBindPostMacro") {
            // ubs:ignore -- the export takes the one doorbell pointer; it comes from the leased module.
            let doorbell: unsafe extern "C" fn(unsafe extern "C" fn(*const u16)) = unsafe { std::mem::transmute(doorbell) };
            unsafe { doorbell(crate::callbacks::post_macro12) };
        }
        // Optional: an add-in that serves RTD learns that this host drives its servers through the
        // `DnaCalcRtd*` exports (crate::rtd, version 1) before xlAutoOpen (dc-5rwgm).
        if let Ok(bind) = self.address("DnaCalcBindRtd") {
            // ubs:ignore -- the export takes the ABI version; it comes from the leased module.
            let bind: unsafe extern "C" fn(i32) = unsafe { std::mem::transmute(bind) };
            unsafe { bind(1) };
        }
        Ok(())
    }
    /// Runtime initialization limits are measured for Windows hosts only.
    pub(crate) fn reserve_runtime_initialization(&self) -> Result<(), String> {
        Ok(())
    }
    /// The module's `xlAutoFree12`, resolved once.
    pub(crate) fn auto_free12(&self) -> Result<usize, String> {
        self.auto_free12.get_or_init(|| self.address("xlAutoFree12")).clone()
    }
    pub(crate) fn address(&self, name: &str) -> Result<usize, String> {
        self.address_lookups.set(self.address_lookups.get() + 1);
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
        if !self.handle.is_null() {
            unsafe { libc::dlclose(self.handle) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Native-only: dlopens the C library.
    #[test]
    fn auto_free12_is_looked_up_once_per_module() {
        let module = Module::open_library(if cfg!(target_os = "macos") { "libSystem.B.dylib" } else { "libc.so.6" }).unwrap();
        let before = module.address_lookups.get();
        assert!(module.auto_free12().is_err());
        assert!(module.auto_free12().is_err());
        assert_eq!(module.address_lookups.get() - before, 1);
    }
    /// Native-only: a module asked for by its file name says which file it is, and one that isn't loaded isn't found.
    #[test]
    fn a_loaded_module_is_found_by_its_file_name() {
        let name = if cfg!(target_os = "macos") { "libSystem.B.dylib" } else { "libc.so.6" };
        let module = Module::loaded(name).unwrap();
        assert!(module.path.is_absolute() && module.path.ends_with(name), "{module:?}");
        assert!(Module::loaded("libno-such-module.so").is_err());
    }
    /// Native-only: a local variable lies within the stack's bounds, on this thread and on another.
    #[test]
    fn the_stack_bounds_hold_a_local_variable() {
        let check = || {
            let (low, high) = stack_limits();
            assert!((low..high).contains(&(&raw const low as usize)), "{low:#x}..{high:#x}");
        };
        check();
        std::thread::spawn(check).join().unwrap();
    }
}
