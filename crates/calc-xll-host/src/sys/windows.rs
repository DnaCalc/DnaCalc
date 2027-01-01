//! Windows module loading: LoadLibraryExW, the PE image checks and the measured xlOil teardown.
use crate::native::{XLOIL_0221_CLEANED, XLOIL_0221_REMOVED, XLOIL_DELAY_RELEASES};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::BTreeSet,
    ffi::{CString, c_void},
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Mutex, OnceLock, atomic::Ordering},
};

#[path = "process_name.rs"]
mod process_name;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, path: *mut u16, length: u32) -> u32;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
    fn FindResourceW(module: *mut c_void, name: *const u16, kind: *const u16) -> *mut c_void;
    fn SizeofResource(module: *mut c_void, resource: *mut c_void) -> u32;
    fn LoadResource(module: *mut c_void, resource: *mut c_void) -> *mut c_void;
    fn LockResource(resource: *mut c_void) -> *const u8;
    fn GetCurrentThreadId() -> u32;
    fn GetCurrentProcess() -> *mut c_void;
    fn TerminateProcess(process: *mut c_void, code: u32) -> i32;
    fn AddVectoredExceptionHandler(first: u32, handler: unsafe extern "system" fn(*mut *mut u32) -> i32) -> *mut c_void;
    fn GetCurrentProcessId() -> u32;
    fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
}
/// Whether this process has loaded an add-in.
static LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The last act of a program that has closed its add-ins and its documents. An ordinary end gives every library one more
/// turn, and Python's, which PyXLL has shut down by then, faults in it about once in six times.
pub fn end_process(code: u8) {
    if LOADED.load(Ordering::Relaxed) {
        use std::io::Write;
        let _ = (std::io::stdout().flush(), std::io::stderr().flush());
        unsafe { TerminateProcess(GetCurrentProcess(), code.into()) };
    }
}

/// A function of the C library that is given an impossible argument, such as the number of a file that isn't open, ends the
/// program unless the program has said otherwise. An add-in's mistake must not: the function fails with EINVAL and the
/// add-in goes on. Jinx makes one when it is reloaded in a program that was started with its output going elsewhere.
pub(crate) fn outlive_invalid_arguments() {
    static ONCE: OnceLock<()> = OnceLock::new();
    type Handler = unsafe extern "C" fn(*const u16, *const u16, *const u16, u32, usize);
    unsafe extern "C" fn told(_: *const u16, _: *const u16, _: *const u16, _: u32, _: usize) {
        calc_xll_abi::log(|| "an add-in gave a function of the C library an impossible argument".into());
    }
    ONCE.get_or_init(|| unsafe {
        // The C library that add-ins share, which may not be the one in this program.
        let library = LoadLibraryExW(wide("ucrtbase.dll".as_ref()).as_ptr(), std::ptr::null_mut(), 0x800);
        let set = if library.is_null() { library } else { GetProcAddress(library, c"_set_invalid_parameter_handler".as_ptr().cast()) };
        if !set.is_null() {
            let set: unsafe extern "C" fn(Option<Handler>) -> Option<Handler> = std::mem::transmute(set);
            set(Some(told));
        }
    });
}
#[cfg(test)]
#[test]
fn an_impossible_argument_to_the_c_library_does_not_end_the_program() {
    outlive_invalid_arguments();
    unsafe {
        let close = GetProcAddress(GetModuleHandleW(wide("ucrtbase.dll".as_ref()).as_ptr()), c"_close".as_ptr().cast());
        let close: unsafe extern "C" fn(i32) -> i32 = std::mem::transmute(close);
        assert_eq!(close(-5), -1);
        assert_eq!(close(1000), -1);
    }
}

/// With the add-in call log on, a memory fault of this process is written there with the module it happened in: add-ins
/// take over stderr, and a fault while the program ends leaves no other trace.
fn log_faults() {
    static ONCE: OnceLock<()> = OnceLock::new();
    unsafe extern "system" fn fault(pointers: *mut *mut u32) -> i32 {
        // EXCEPTION_POINTERS starts with the EXCEPTION_RECORD: code, flags, the next record, the address.
        let record = unsafe { *pointers };
        if unsafe { *record } == 0xC000_0005 {
            let address = unsafe { *record.cast::<*const u16>().add(2) };
            let (mut module, mut name) = (std::ptr::null_mut(), [0u16; 512]);
            let length = unsafe {
                GetModuleHandleExW(6, address, &mut module);
                if module.is_null() { 0 } else { GetModuleFileNameW(module, name.as_mut_ptr(), 512) as usize }
            };
            let place = if length == 0 { "no loaded module".into() } else { String::from_utf16_lossy(&name[..length]) };
            calc_xll_abi::log(|| format!("memory fault at {address:?} in {place} + {:#x}", (address as usize).wrapping_sub(module as usize)));
        }
        0
    }
    if calc_xll_abi::log_is_on() {
        ONCE.get_or_init(|| {
            unsafe { AddVectoredExceptionHandler(1, fault) };
        });
    }
}
#[repr(C)]
struct WindowClass {
    style: u32,
    procedure: usize,
    class_extra: i32,
    window_extra: i32,
    instance: *mut c_void,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu: *const u16,
    name: *const u16,
}
#[link(name = "user32")]
unsafe extern "system" {
    fn GetClassInfoW(instance: *mut c_void, name: *const u16, class: *mut WindowClass) -> i32;
    fn UnregisterClassW(name: *const u16, instance: *mut c_void) -> i32;
    fn EnumWindows(
        callback: unsafe extern "system" fn(*mut c_void, isize) -> i32,
        data: isize,
    ) -> i32;
    fn EnumChildWindows(
        parent: *mut c_void,
        callback: unsafe extern "system" fn(*mut c_void, isize) -> i32,
        data: isize,
    ) -> i32;
    fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
    fn GetWindowLongPtrW(window: *mut c_void, index: i32) -> isize;
    fn GetClassNameW(window: *mut c_void, name: *mut u16, length: i32) -> i32;
    fn DestroyWindow(window: *mut c_void) -> i32;
    fn RegisterClassW(class: *const WindowClass) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        instance: *mut c_void,
        parameter: *mut c_void,
    ) -> *mut c_void;
    fn DefWindowProcW(window: *mut c_void, message: u32, wparam: usize, lparam: isize) -> isize;
}
#[link(name = "dbghelp")]
unsafe extern "system" {
    fn ImageDirectoryEntryToData(
        base: *mut c_void,
        mapped_as_image: u8,
        directory: u16,
        size: *mut u32,
    ) -> *mut c_void;
}

pub(crate) fn wide(path: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.encode_wide().chain(Some(0)).collect()
}

const XLOIL_0221: [u8; 32] = [
    0xf0, 0x8e, 0x0b, 0x44, 0xee, 0x61, 0x14, 0x7b, 0x25, 0xba, 0x15, 0x3b, 0x41, 0x26, 0x43, 0x54,
    0x72, 0xd3, 0xcd, 0x62, 0x52, 0xf1, 0xa2, 0x6a, 0x11, 0x77, 0x18, 0x0c, 0x6d, 0xc7, 0xa8, 0xb0,
];
const XLOIL_CORE_0221: [u8; 32] = [
    0xb5, 0x3a, 0x0c, 0x36, 0x75, 0xc4, 0x9e, 0x5b, 0xa6, 0x13, 0x9f, 0xdc, 0x61, 0x1d, 0xc4, 0xbf,
    0x58, 0x85, 0xb0, 0x35, 0xe6, 0xeb, 0xe6, 0xee, 0xa5, 0x5b, 0x10, 0x47, 0x66, 0xa2, 0x4a, 0xbf,
];

/// The handle of an already loaded module by full path, or null.
pub(crate) fn module_handle_by_path(path: &Path) -> *mut c_void {
    unsafe { GetModuleHandleW(wide(path.as_os_str()).as_ptr()) }
}
pub(crate) fn current_thread_id() -> u32 {
    unsafe { GetCurrentThreadId() }
}
/// The base address of the host executable, as xlGetInstPtr reports it.
pub(crate) fn process_instance() -> usize {
    unsafe { GetModuleHandleW(std::ptr::null()) as usize }
}
/// The current thread's stack bounds (low, high).
pub(crate) fn stack_limits() -> (usize, usize) {
    let (mut low, mut high) = (0usize, 0usize);
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    (low, high)
}
/// Load the executable's own XLCALL32.DLL by full path, once, before any XLL: an XLL that
/// then loads "XLCALL32.DLL" by name gets this module, whatever its own search order would
/// find first (answer 13 A.3 #5: the application directory does not always win). Returns the
/// path of the XLCALL32.DLL module the process holds (None when neither exists).
pub(crate) fn bind_companion() -> Option<PathBuf> {
    static BOUND: OnceLock<()> = OnceLock::new();
    BOUND.get_or_init(|| {
        if let Ok(exe) = std::env::current_exe() {
            let companion = exe.with_file_name("XLCALL32.DLL");
            if companion.is_file() {
                let path = wide(companion.as_os_str());
                // The handle stays loaded for the process lifetime, as Excel's own does.
                unsafe { LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), 0) };
            }
        }
    });
    let name = "XLCALL32.DLL\0".encode_utf16().collect::<Vec<_>>();
    let handle = unsafe { GetModuleHandleW(name.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    let mut buffer = vec![0u16; 32768];
    let length = unsafe { GetModuleFileNameW(handle, buffer.as_mut_ptr(), buffer.len() as u32) };
    (length != 0 && (length as usize) < buffer.len())
        .then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..length as usize])))
}

/// Keep the .NET Framework's loader (mscoree.dll and mscoreei.dll) in the process, once,
/// before any XLL. Excel-DNA's loader asks it for the runtime that the add-in's .dna file
/// names. When that runtime isn't installed, the add-in calls into mscoreei.dll again after
/// letting go of it, and with no other user of the library that call ended the program
/// (dc-s5vua). With the library still there the add-in shows its own message instead.
/// No runtime is started here. A computer without the .NET Framework has nothing to keep.
pub(crate) fn keep_net_loader() -> bool {
    static KEPT: OnceLock<bool> = OnceLock::new();
    *KEPT.get_or_init(|| {
        #[repr(C)]
        struct Guid(u32, u16, u16, [u8; 8]);
        // CLSID_CLRMetaHost and IID_ICLRMetaHost, from metahost.h.
        const CLASS: Guid = Guid(
            0x9280_188d,
            0x0e8e,
            0x4867,
            [0xb3, 0x0c, 0x7f, 0xa8, 0x38, 0x84, 0xe8, 0xde],
        );
        const INTERFACE: Guid = Guid(
            0xd332_db9e,
            0xb9b3,
            0x4125,
            [0x82, 0x07, 0xa1, 0x48, 0x84, 0xf5, 0x32, 0x16],
        );
        type Create = unsafe extern "system" fn(*const Guid, *const Guid, *mut *mut c_void) -> i32;
        const SYSTEM32: u32 = 0x800;
        const PIN: u32 = 1;
        let name = |text: &str| wide(std::ffi::OsStr::new(text));
        unsafe {
            // Neither this handle nor the object below is ever released.
            let shim = LoadLibraryExW(name("mscoree.dll").as_ptr(), std::ptr::null_mut(), SYSTEM32);
            if shim.is_null() {
                return false;
            }
            // One load is one count, and an add-in that lets go once too often takes it. Pinned, it stays.
            let pin = |library: &str| {
                let mut module = std::ptr::null_mut();
                GetModuleHandleExW(PIN, name(library).as_ptr(), &mut module) != 0
            };
            if !pin("mscoree.dll") {
                return false;
            }
            let create = GetProcAddress(shim, c"CLRCreateInstance".as_ptr().cast());
            if create.is_null() {
                return false;
            }
            // mscoree.dll loads mscoreei.dll, from the Framework's own folder, to answer this.
            let create = std::mem::transmute::<*mut c_void, Create>(create);
            let mut host = std::ptr::null_mut();
            create(&CLASS, &INTERFACE, &mut host);
            pin("mscoreei.dll")
        }
    })
}

pub(crate) struct Module {
    pub handle: *mut c_void,
    pub path: PathBuf,
    pub(crate) measured_xloil: bool,
    pub(crate) qualified_native_profile: bool,
    pub(crate) image_size: usize,
    pub(crate) delay_cleanup: Cell<bool>,
    /// Its functions are left out of the published tables (`XllHost::withdraw`).
    pub(crate) withdrawn: Cell<bool>,
    /// Its functions that finished a call while RTD ran, as the owner's tables name them.
    pub(crate) rtd_providers: std::cell::RefCell<std::collections::BTreeSet<crate::RtdProvider>>,
    /// A native async handle was issued for a function of this module (dc-1nbp.25). Its add-in
    /// thread may run module code after `xlAsyncReturn`, so the image stays loaded until process
    /// exit: `Drop` never calls `FreeLibrary`.
    pub(crate) async_issued: Cell<bool>,
    /// xlAutoFree12, looked up on first use (dc-xiqbe.4): every DLLFree return asks for it.
    auto_free12: std::cell::OnceCell<Result<usize, String>>,
    /// How many times the loader's symbol table was queried through `address`.
    pub(crate) address_lookups: Cell<u32>,
}
impl fmt::Debug for Module {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Module").field(&self.path).finish()
    }
}
impl Module {
    fn measured_native_profile(path: &Path) -> bool {
        // Python and arbitrary plugins may own additional threads, extension
        // modules or native UI. They retain the existing process-lifetime refusal.
        if path.file_name().is_none_or(|name| name != "xlOil.xll")
            || std::env::var_os("XLOIL_SETTINGS_DIR").is_some_and(|value| !value.is_empty())
        {
            return false;
        }
        let Some(appdata) = std::env::var_os("APPDATA") else {
            return false;
        };
        if !matches!(
            PathBuf::from(appdata).join("xlOil/xlOil.ini").try_exists(),
            Ok(false)
        ) {
            return false;
        }
        [
            (
                "xlOil.ini",
                "fc0efa4fcd582988425a94685249c28e217116f6bb321eef5e8e4d0b901b04c2",
            ),
            (
                "xlOil_SQL.dll",
                "3294a2525cfb1039bffb308261d2a3620b4f5ac63545dfcfd26eb0df055aff5d",
            ),
            (
                "xlOil_Utils.dll",
                "74a29dffb30d3827c5f2a8d9f2b1581a1c7bd6ec33ac44a4490ab5e0300f89ff",
            ),
        ]
        .iter()
        .all(|(name, expected)| {
            std::fs::read(path.with_file_name(name))
                .is_ok_and(|bytes| format!("{:x}", Sha256::digest(bytes)) == *expected)
        })
    }
    fn release_native_window_classes(core: *mut c_void) -> bool {
        // Successful xlAutoClose destroys its message window but leaves the
        // xlOilHidden class registered against this host EXE. The log sink also
        // leaves a window whose procedure lives in the core. Remove only that
        // exact owner-thread UI while its object and code are still alive.
        struct Windows {
            core: *mut c_void,
            process: u32,
            thread: u32,
            log: Vec<*mut c_void>,
            valid: bool,
        }
        unsafe extern "system" fn visit(window: *mut c_void, data: isize) -> i32 {
            let state = unsafe { &mut *(data as *mut Windows) };
            let mut process = 0;
            let thread = unsafe { GetWindowThreadProcessId(window, &mut process) };
            if process != state.process {
                return 1;
            }
            let procedure = unsafe { GetWindowLongPtrW(window, -4) };
            let mut owner = std::ptr::null_mut();
            if procedure == 0
                || unsafe { GetModuleHandleExW(6, procedure as *const u16, &mut owner) } == 0
            {
                state.valid = false;
                return 1;
            }
            if owner != state.core {
                return 1;
            }
            let mut name = [0u16; 128];
            let len = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
            if thread == state.thread
                && len > 0
                && String::from_utf16_lossy(&name[..len as usize]) == "xlOil_Log"
                && unsafe { GetWindowLongPtrW(window, -6) } as *mut c_void == state.core
            {
                state.log.push(window);
            } else {
                state.valid = false;
            }
            1
        }
        unsafe extern "system" fn visit_root(window: *mut c_void, data: isize) -> i32 {
            unsafe {
                visit(window, data);
            }
            let state = unsafe { &*(data as *const Windows) };
            let mut process = 0;
            unsafe {
                GetWindowThreadProcessId(window, &mut process);
            }
            if process == state.process {
                unsafe {
                    EnumChildWindows(window, visit, data);
                }
            }
            1
        }
        let mut windows = Windows {
            core,
            process: unsafe { GetCurrentProcessId() },
            thread: unsafe { GetCurrentThreadId() },
            log: Vec::new(),
            valid: true,
        };
        if unsafe { EnumWindows(visit_root, &mut windows as *mut Windows as isize) } == 0
            || !windows.valid
        {
            return false;
        }
        // UnregisterClass refuses if any window still uses the class. Verify the
        // procedure's module before touching either process-local registration.
        // https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-unregisterclassw
        let mut classes = Vec::new();
        for (name, instance) in [
            ("xlOilHidden", unsafe { GetModuleHandleW(std::ptr::null()) }),
            ("xlOil_Log", core),
        ] {
            let name = wide(std::ffi::OsStr::new(name));
            // ubs:ignore -- WindowClass contains only integers/raw pointers; GetClassInfoW must succeed before fields are read.
            let mut class: WindowClass = unsafe { std::mem::zeroed() };
            if unsafe { GetClassInfoW(instance, name.as_ptr(), &mut class) } == 0 {
                return false;
            }
            let mut owner = std::ptr::null_mut();
            if class.instance != instance
                || unsafe { GetModuleHandleExW(6, class.procedure as *const u16, &mut owner) } == 0
                || owner != core
            {
                return false;
            }
            classes.push((name, instance));
        }
        // The message class is first. Its removal must succeed before changing
        // shared log UI: another live XLL context still has a message window and
        // makes UnregisterClass fail without changing that window or its class.
        for (index, (name, instance)) in classes.into_iter().enumerate() {
            if index == 1 {
                for window in &windows.log {
                    if unsafe { DestroyWindow(*window) } == 0 {
                        return false;
                    }
                }
            }
            if unsafe { UnregisterClassW(name.as_ptr(), instance) } == 0 {
                return false;
            }
        }
        true
    }
    fn delayed_core(&self) -> Option<*mut c_void> {
        if !self.measured_xloil
            || !self.delay_cleanup.get()
            || self.image_size == 0
            || !self.qualified_native_profile
            || !Self::measured_native_profile(&self.path)
        {
            return None;
        }
        // This exact loader uses the documented PE32+ delay-load helper once for
        // xlOil.dll and never releases that reference. Its unload table is absent.
        // After successful teardown and final XLL unload, that orphaned reference
        // prevents the core's static COM connector from being constructed again.
        // https://learn.microsoft.com/windows/win32/debug/pe-format
        static DBGHELP: Mutex<()> = Mutex::new(());
        let _serial = DBGHELP.lock().ok()?;
        let mut size = 0;
        let directory = unsafe { ImageDirectoryEntryToData(self.handle, 1, 13, &mut size) };
        let offset = (directory as usize).checked_sub(self.handle as usize)?;
        if directory.is_null()
            || size == 0
            || size % 32 != 0
            || offset.checked_add(size as usize)? > self.image_size
        {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(directory.cast::<u8>(), size as usize) };
        for descriptor in bytes.chunks_exact(32) {
            let word =
                |at: usize| u32::from_le_bytes(descriptor[at..at + 4].try_into().unwrap()) as usize;
            if word(0) == 0 {
                break;
            }
            if word(0) != 1 {
                return None;
            }
            let (name, slot) = (word(4), word(8));
            if name.checked_add(10)? > self.image_size
                || slot.checked_add(std::mem::size_of::<usize>())? > self.image_size
            {
                return None;
            }
            let base = self.handle.cast::<u8>();
            let name = unsafe { std::slice::from_raw_parts(base.add(name), 10) };
            if !name.eq_ignore_ascii_case(b"xlOil.dll\0") {
                continue;
            }
            let core = unsafe { base.add(slot).cast::<*mut c_void>().read_unaligned() };
            if core.is_null() {
                return None;
            }
            let mut path = vec![0u16; 32768];
            let len =
                unsafe { GetModuleFileNameW(core, path.as_mut_ptr(), path.len() as u32) } as usize;
            if len == 0 || len >= path.len() {
                return None;
            }
            use std::os::windows::ffi::OsStringExt;
            let path = PathBuf::from(std::ffi::OsString::from_wide(&path[..len]));
            if std::fs::canonicalize(&path).ok()?
                != std::fs::canonicalize(self.path.with_file_name("xlOil.dll")).ok()?
                || Sha256::digest(std::fs::read(path).ok()?).as_slice() != XLOIL_CORE_0221
            {
                return None;
            }
            return Some(core);
        }
        None
    }
    fn resource(&self, name: &str, kind: &str) -> Option<&[u8]> {
        unsafe {
            let resource = FindResourceW(
                self.handle,
                wide(std::ffi::OsStr::new(name)).as_ptr(),
                wide(std::ffi::OsStr::new(kind)).as_ptr(),
            );
            if resource.is_null() {
                return None;
            }
            let size = SizeofResource(self.handle, resource) as usize;
            let loaded = LoadResource(self.handle, resource);
            if loaded.is_null() {
                return None;
            }
            let bytes = LockResource(loaded);
            if bytes.is_null() {
                return None;
            }
            Some(std::slice::from_raw_parts(bytes, size))
        }
    }
    /// dc-xiqbe.3: hand the host callback to the add-in before xlAutoOpen, so an embedded host
    /// (python.exe, dotnet.exe, a test binary) whose executable has no MdCallBack12 export still
    /// works. The add-in's `SetExcel12EntryPt` (Excel 2010 SDK, Excel-DNA) or
    /// `DnaCalcBindMdCallBack12` takes it when exported; an XLCALL32.DLL (calc-xll-shim) already
    /// in the process takes it through `DnaCalcSetShimCallback12`. An add-in with none of these
    /// still reaches the executable's own MdCallBack12 export.
    pub(crate) fn bind_host(&self) -> Result<(), String> {
        let callback = crate::callbacks::md_callback12 as *const () as usize;
        for name in [c"SetExcel12EntryPt", c"DnaCalcBindMdCallBack12"] {
            let address = unsafe { GetProcAddress(self.handle, name.as_ptr().cast()) };
            if !address.is_null() {
                // ubs:ignore -- both exports take the one callback pointer; they come from the loaded module.
                let bind: unsafe extern "system" fn(usize) = unsafe { std::mem::transmute(address) };
                unsafe { bind(callback) };
            }
        }
        let shim_name: Vec<u16> = "XLCALL32.DLL".encode_utf16().chain(Some(0)).collect();
        let shim = unsafe { GetModuleHandleW(shim_name.as_ptr()) };
        if !shim.is_null() {
            let address = unsafe { GetProcAddress(shim, c"DnaCalcSetShimCallback12".as_ptr().cast()) };
            if !address.is_null() {
                // ubs:ignore -- the export has this signature in calc-xll-shim's bridge.rs.
                let set: unsafe extern "system" fn(usize) = unsafe { std::mem::transmute(address) };
                unsafe { set(callback) };
            }
        }
        Ok(())
    }
    pub(crate) fn reserve_runtime_initialization(&self) -> Result<(), String> {
        if self.measured_xloil && XLOIL_0221_REMOVED.load(Ordering::Acquire) {
            return Err("dc-snz.21: reopening the measured xlOil 0.22.1 runtime after teardown is not modelled; restart the host".into());
        }
        let Some(payload) = self.resource("__MAIN__", "NATIVE_ASSEMBLY") else {
            return Ok(());
        };
        let digest: [u8; 32] = Sha256::digest(payload).into();
        let runtime = self
            .resource("__MAIN___ORIGINAL_DLL_FILE_NAME", "PROPERTY")
            .map(|bytes| {
                let units = bytes
                    .chunks_exact(2)
                    .map(|b| u16::from_le_bytes([b[0], b[1]]))
                    .take_while(|u| *u != 0)
                    .collect::<Vec<_>>();
                let path = self
                    .path
                    .parent()
                    .unwrap()
                    .join(String::from_utf16_lossy(&units));
                std::fs::canonicalize(&path).unwrap_or(path)
            });
        // Runtime initialization belongs to the process, not an XllHost instance.
        // Retain identities before entry, including a failed partial initialization.
        // A payload hash also catches renamed XLL copies and extracted runtimes.
        static ATTEMPTED: OnceLock<Mutex<(BTreeSet<[u8; 32]>, BTreeSet<PathBuf>)>> =
            OnceLock::new();
        let mut attempted = ATTEMPTED.get_or_init(Default::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if attempted.0.contains(&digest)
            || runtime.as_ref().is_some_and(|p| attempted.1.contains(p))
        {
            return Err("dc-snz.2: reinitializing a packed Native AOT runtime already attempted in this process is not modelled; restart the host".into());
        }
        attempted.0.insert(digest);
        if let Some(path) = runtime {
            attempted.1.insert(path);
        }
        Ok(())
    }
    /// Whether it has Excel-DNA's loader in it.
    fn is_excel_dna(&self) -> bool {
        ["ASSEMBLY_LZMA", "ASSEMBLY"].iter().any(|kind| self.resource("EXCELDNA.LOADER", kind).is_some())
    }
    /// The .NET it asks for. None unless it is Excel-DNA's and made for .NET 6 or later.
    fn dotnet_need(&self, bytes: &[u8]) -> Option<crate::dotnet::Need> {
        // Every such .xll has Microsoft's nethost in it, which looks for this library.
        let host: Vec<u8> = "hostfxr.dll".encode_utf16().flat_map(u16::to_le_bytes).collect();
        if !bytes.windows(host.len()).any(|at| at == host) {
            return None;
        }
        // Packed, the .dna is in the .xll. Else it lies beside it.
        let dna = match self.resource("__MAIN__", "DNA") {
            Some(packed) => packed.to_vec(),
            None => std::fs::read(self.path.with_extension("dna")).ok()?,
        };
        let settings = |name: &str| {
            let beside = std::fs::read(self.path.with_file_name(name)).ok();
            beside.or_else(|| self.resource("__CUSTOM_RUNTIMECONFIG__", "SOURCE").map(<[u8]>::to_vec))
        };
        crate::dotnet::Need::of_dna(&String::from_utf8_lossy(&dna), settings, crate::dotnet::everywhere().as_deref())
    }
    pub(crate) fn load(path: &Path) -> Result<Rc<Self>, String> {
        log_faults();
        outlive_invalid_arguments();
        LOADED.store(true, Ordering::Relaxed);
        let path = std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
        // Framework add-ins use System.IO.Path, which rejects the extended Win32 prefix.
        let text = path.to_string_lossy();
        let path = if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            PathBuf::from(format!(r"\\{unc}"))
        } else if let Some(local) = text.strip_prefix(r"\\?\") {
            PathBuf::from(local)
        } else {
            path
        };
        let bytes = std::fs::read(&path);
        let measured_xloil = bytes
            .as_ref()
            .is_ok_and(|bytes| Sha256::digest(bytes).as_slice() == XLOIL_0221);
        // Qualification is fixed before native initialization: a sibling ini
        // does not describe a runtime loaded through an override/user setting or
        // a previously resident core. Rechecking at release can only withdraw it.
        let qualified_native_profile = measured_xloil
            && Self::measured_native_profile(&path)
            && unsafe { GetModuleHandleW(wide(std::ffi::OsStr::new("xlOil.dll")).as_ptr()) }
                .is_null();
        // Reinitialization is permitted only after the old core has actually
        // left the process. Retained registrations and Python's extension lease
        // can keep it mapped, in which case the existing refusal still applies.
        if measured_xloil
            && XLOIL_0221_REMOVED.load(Ordering::Acquire)
            && XLOIL_0221_CLEANED.load(Ordering::Acquire)
            && unsafe { GetModuleHandleW(wide(std::ffi::OsStr::new("xlOil.dll")).as_ptr()) }
                .is_null()
        {
            XLOIL_0221_REMOVED.store(false, Ordering::Release);
            XLOIL_0221_CLEANED.store(false, Ordering::Release);
        }
        let image_size = bytes
            .as_ref()
            .ok()
            .and_then(|bytes| {
                let pe = u32::from_le_bytes(bytes.get(60..64)?.try_into().ok()?) as usize;
                if bytes.get(pe..pe + 4)? != b"PE\0\0" {
                    return None;
                }
                let at = pe.checked_add(24 + 56)?;
                Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
            })
            .unwrap_or(0);
        keep_net_loader();
        // Search the XLL's directory and normal safe locations, never the current directory.
        let handle = unsafe {
            LoadLibraryExW(
                wide(path.as_os_str()).as_ptr(),
                std::ptr::null_mut(),
                0x1100,
            )
        };
        if handle.is_null() {
            return Err(format!(
                "LoadLibraryExW {}: {}",
                path.display(),
                std::io::Error::last_os_error()
            ));
        }
        let module = Rc::new(Self {
            handle,
            path,
            measured_xloil,
            qualified_native_profile,
            image_size,
            delay_cleanup: Cell::new(false),
            withdrawn: Cell::new(false),
            rtd_providers: Default::default(),
            async_issued: Cell::new(false),
            auto_free12: std::cell::OnceCell::new(),
            address_lookups: Cell::new(0),
        });
        if let Some(need) = bytes.as_ref().ok().and_then(|bytes| module.dotnet_need(bytes)) {
            crate::dotnet::prepare(&need);
        }
        if module.is_excel_dna() && !bytes.is_ok_and(|bytes| process_name::knows_the_switch(&bytes)) {
            // SAFETY: the module has just been loaded, and only this thread knows of it.
            unsafe { process_name::answer_excel(module.handle) };
        }
        Ok(module)
    }
    pub(crate) fn loaded(name: &str) -> Result<Rc<Self>, String> {
        let mut handle = std::ptr::null_mut();
        if unsafe { GetModuleHandleExW(0, wide(std::ffi::OsStr::new(name)).as_ptr(), &mut handle) }
            == 0
        {
            return Err(format!("registration module is not loaded: {name}"));
        }
        Self::from_handle(handle)
    }
    /// A module as CALL and REGISTER.ID open it: one already in the process (by name, with or
    /// without the `.dll` default extension), otherwise LoadLibrary from the safe search path.
    pub(crate) fn open_library(name: &str) -> Result<Rc<Self>, String> {
        if let Ok(module) = Self::loaded(name) {
            return Ok(module);
        }
        let absolute = Path::new(name).is_absolute();
        let handle = unsafe {
            LoadLibraryExW(
                wide(std::ffi::OsStr::new(name)).as_ptr(),
                std::ptr::null_mut(),
                if absolute { 0x1100 } else { 0x1000 },
            )
        };
        if handle.is_null() {
            return Err(format!(
                "LoadLibraryExW {name}: {}",
                std::io::Error::last_os_error()
            ));
        }
        Self::from_handle(handle)
    }
    fn from_handle(handle: *mut c_void) -> Result<Rc<Self>, String> {
        let mut path = vec![0u16; 32768];
        let length =
            unsafe { GetModuleFileNameW(handle, path.as_mut_ptr(), path.len() as u32) } as usize;
        if length == 0 || length >= path.len() {
            unsafe {
                FreeLibrary(handle);
            }
            return Err("cannot read registered module path".into());
        }
        use std::os::windows::ffi::OsStringExt;
        Ok(Rc::new(Self {
            handle,
            path: std::ffi::OsString::from_wide(&path[..length]).into(),
            measured_xloil: false,
            qualified_native_profile: false,
            image_size: 0,
            delay_cleanup: Cell::new(false),
            withdrawn: Cell::new(false),
            rtd_providers: Default::default(),
            async_issued: Cell::new(false),
            auto_free12: std::cell::OnceCell::new(),
            address_lookups: Cell::new(0),
        }))
    }
    /// The module's `xlAutoFree12`, resolved once.
    pub(crate) fn auto_free12(&self) -> Result<usize, String> {
        self.auto_free12.get_or_init(|| self.address("xlAutoFree12")).clone()
    }
    pub(crate) fn address(&self, name: &str) -> Result<usize, String> {
        self.address_lookups.set(self.address_lookups.get() + 1);
        let name = CString::new(name).map_err(|_| "NUL in XLL export name")?;
        let ptr = unsafe { GetProcAddress(self.handle, name.as_ptr().cast()) };
        if ptr.is_null() {
            Err(format!(
                "missing export {} in {}",
                name.to_string_lossy(),
                self.path.display()
            ))
        } else {
            Ok(ptr as usize)
        }
    }
    pub(crate) fn ordinal(&self, ordinal: u16) -> Result<usize, String> {
        let ptr = unsafe { GetProcAddress(self.handle, usize::from(ordinal) as *const u8) };
        if ptr.is_null() {
            Err(format!("missing export ordinal {ordinal}"))
        } else {
            Ok(ptr as usize)
        }
    }
}
impl Drop for Module {
    fn drop(&mut self) {
        if self.async_issued.get() {
            // Completion observed (xlAsyncReturn) is not module quiescence: keep the image.
            return;
        }
        let delayed_core = self.delayed_core();
        unsafe {
            let unloaded = FreeLibrary(self.handle) != 0
                && GetModuleHandleW(wide(self.path.as_os_str()).as_ptr()).is_null();
            if unloaded && let Some(core) = delayed_core {
                // Balance only the measured loader's own delay-load reference,
                // once its image is gone. Never decrement another live XLL's
                // reference or remove a retained callable/async code lease.
                if Self::release_native_window_classes(core) && FreeLibrary(core) != 0 {
                    XLOIL_DELAY_RELEASES.fetch_add(1, Ordering::AcqRel);
                    if GetModuleHandleW(
                        wide(self.path.with_file_name("xlOil.dll").as_os_str()).as_ptr(),
                    )
                    .is_null()
                    {
                        XLOIL_0221_CLEANED.store(true, Ordering::Release);
                    }
                }
            }
        }
    }
}

/// The window by which an add-in knows that its function is called from the function wizard and may answer without
/// working: Microsoft's example for the C API looks for a window of the class `bosa_sdm_XL` with an empty title
/// (<https://learn.microsoft.com/en-us/office/client-developer/excel/how-to-call-xll-functions-from-the-function-wizard-or-replace-dialog-boxes>),
/// and Excel-DNA's `ExcelDnaUtil.IsInFunctionWizard` for one on the main thread with a scroll bar and five edit boxes. Ours
/// is never shown, and is there only during a call for a person who tries values or enters a formula.
pub(crate) struct Wizard(*mut c_void);

impl Wizard {
    pub(crate) fn open() -> Self {
        let name = |name: &str| wide(std::ffi::OsStr::new(name));
        let (window, edit, scroll) = (name("bosa_sdm_XL9"), name("EDTBX"), name("ScrollBar"));
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        for class_name in [&window, &edit] {
            // ubs:ignore -- WindowClass contains only integers and raw pointers.
            let mut class: WindowClass = unsafe { std::mem::zeroed() };
            class.instance = instance;
            class.name = class_name.as_ptr();
            class.procedure = DefWindowProcW as usize;
            // It fails when the class is there already, from the call before.
            unsafe { RegisterClassW(&class) };
        }
        const CHILD: u32 = 0x4000_0000;
        let create = |class: &[u16], style: u32, parent: *mut c_void| unsafe {
            let none = std::ptr::null_mut();
            CreateWindowExW(0, class.as_ptr(), std::ptr::null(), style, 0, 0, 0, 0, parent, none, instance, none)
        };
        let top = create(&window, 0x8000_0000, std::ptr::null_mut());
        if !top.is_null() {
            create(&scroll, CHILD, top);
            for _ in 0..5 {
                create(&edit, CHILD, top);
            }
        }
        Self(top)
    }
}

impl Drop for Wizard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the window was made by this thread, and goes with its children.
            unsafe { DestroyWindow(self.0) };
        }
    }
}

#[cfg(test)]
mod wizard_tests {
    use super::*;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumThreadWindows(
            thread: u32,
            callback: unsafe extern "system" fn(*mut c_void, isize) -> i32,
            data: isize,
        ) -> i32;
        fn GetWindowTextLengthW(window: *mut c_void) -> i32;
        fn IsWindowVisible(window: *mut c_void) -> i32;
    }

    fn class_of(window: *mut c_void) -> String {
        let mut name = [0_u16; 256];
        let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), 256) };
        String::from_utf16_lossy(&name[..length as usize])
    }

    unsafe extern "system" fn child(window: *mut c_void, data: isize) -> i32 {
        unsafe { (*(data as *mut Vec<String>)).push(class_of(window)) };
        1
    }

    unsafe extern "system" fn top(window: *mut c_void, data: isize) -> i32 {
        if class_of(window).starts_with("bosa_sdm_XL") {
            assert_eq!(unsafe { (GetWindowTextLengthW(window), IsWindowVisible(window)) }, (0, 0));
            let mut children: Vec<String> = Vec::new();
            unsafe { EnumChildWindows(window, child, &raw mut children as isize) };
            unsafe { (*(data as *mut Vec<Vec<String>>)).push(children) };
        }
        1
    }

    #[test]
    fn dc_3u1jy__an_addin_that_looks_for_the_function_wizard_finds_it_during_an_exploratory_call_only() {
        let found = || {
            let mut found: Vec<Vec<String>> = Vec::new();
            unsafe { EnumThreadWindows(current_thread_id(), top, &raw mut found as isize) };
            found
        };
        assert!(found().is_empty());
        for _ in 0..2 {
            let open = Wizard::open();
            let children = found().pop().expect("the window is there");
            assert_eq!(children.iter().filter(|class| *class == "ScrollBar").count(), 1);
            assert_eq!(children.iter().filter(|class| *class == "EDTBX").count(), 5);
            assert_eq!(children.len(), 6);
            drop(open);
            assert!(found().is_empty());
        }
    }
}

#[cfg(test)]
mod reload_tests {
    use super::*;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn IsWindow(window: *mut c_void) -> i32;
    }
    unsafe extern "system" fn procedure(
        window: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }
    /// Native-only: exercises process-local Win32 window/class ownership without Excel.
    #[test]
    fn native_reload_ui_cleanup_preserves_live_or_unknown_contexts() {
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let create = |name: &str, message_only: bool| {
            let name = wide(std::ffi::OsStr::new(name));
            // ubs:ignore -- WindowClass contains only integers/raw pointers; GetClassInfoW must succeed before fields are read.
            let mut class: WindowClass = unsafe { std::mem::zeroed() };
            class.instance = instance;
            class.name = name.as_ptr();
            class.procedure = procedure as usize;
            assert_ne!(unsafe { RegisterClassW(&class) }, 0);
            let window = unsafe {
                CreateWindowExW(
                    0,
                    name.as_ptr(),
                    name.as_ptr(),
                    0,
                    0,
                    0,
                    1,
                    1,
                    if message_only {
                        -3isize as *mut c_void
                    } else {
                        std::ptr::null_mut()
                    },
                    std::ptr::null_mut(),
                    instance,
                    std::ptr::null_mut(),
                )
            };
            assert!(!window.is_null());
            window
        };
        let hidden = create("xlOilHidden", true);
        let log = create("xlOil_Log", false);
        assert!(!Module::release_native_window_classes(instance));
        assert_ne!(
            unsafe { IsWindow(log) },
            0,
            "live context lost shared log UI"
        );
        assert_ne!(unsafe { DestroyWindow(hidden) }, 0);
        let unknown = create("DnaCalc.Reload.Unknown", false);
        assert!(!Module::release_native_window_classes(instance));
        assert_ne!(
            unsafe { IsWindow(log) },
            0,
            "unknown core UI allowed partial teardown"
        );
        assert_ne!(unsafe { DestroyWindow(unknown) }, 0);
        assert_ne!(
            unsafe {
                UnregisterClassW(
                    wide(std::ffi::OsStr::new("DnaCalc.Reload.Unknown")).as_ptr(),
                    instance,
                )
            },
            0
        );
        assert!(Module::release_native_window_classes(instance));
        assert_eq!(unsafe { IsWindow(log) }, 0);
        for name in ["xlOilHidden", "xlOil_Log"] {
            // ubs:ignore -- WindowClass contains only integers/raw pointers; GetClassInfoW must succeed before fields are read.
            let mut class: WindowClass = unsafe { std::mem::zeroed() };
            assert_eq!(
                unsafe {
                    GetClassInfoW(
                        instance,
                        wide(std::ffi::OsStr::new(name)).as_ptr(),
                        &mut class,
                    )
                },
                0
            );
        }
    }
}

#[cfg(test)]
mod net_loader_tests {
    use super::*;
    #[test]
    fn dc_s5vua_the_net_loader_stays_when_an_addin_lets_go_of_it() {
        let module = |name: &str| unsafe {
            GetModuleHandleW(wide(std::ffi::OsStr::new(name)).as_ptr())
        };
        if !keep_net_loader() {
            // Every Windows has the .NET Framework. Wine has no mscoreei.dll.
            let wine = unsafe {
                GetProcAddress(module("ntdll.dll"), c"wine_get_version".as_ptr().cast())
            };
            assert!(!wine.is_null(), "the .NET Framework's loader isn't there");
            return;
        }
        for name in ["mscoree.dll", "mscoreei.dll"] {
            let kept = module(name);
            assert!(!kept.is_null(), "{name}");
            // An add-in that lets go of it, more often than it asked for it.
            for _ in 0..8 {
                unsafe { FreeLibrary(kept) };
            }
            assert_eq!(module(name), kept, "{name}");
        }
    }
}
