//! `Declare` off Windows. A project calls real shared libraries. Without Windows compatibility a call to a library of
//! Windows itself is refused with the reason: CalcVBA would answer some of those calls with stand-ins of its own, which a
//! project meets only when a person turns Windows compatibility on.
//!
//! As in Windows, `Lib "pricing.dll"` also finds a library that the program has loaded already, wherever its file is: an
//! add-in's own, which its VBA code calls. On Linux that is `pricing.so` or `libpricing.so`, on a Mac
//! `pricing.dylib` or `libpricing.dylib`.

use super::spreadsheet::fault;
use calcvba_com::call::ComArg;
use calcvba_hal::{
    HostServices,
    error::{HalResult, HostErrorInfo},
    traits::{DynLinkDescriptorView, DynamicLinkHal},
};
use calcvba_runtime::{BindingHandle, DynLinkSymbol, RuntimeCallArgument, Variant};
use std::{cell::RefCell, collections::BTreeMap, sync::Arc};

/// Libraries every Windows installation has, by the name a `Declare` gives without `.dll`.
const WINDOWS_LIBRARIES: [&str; 28] = [
    "advapi32", "bcrypt", "comctl32", "comdlg32", "crypt32", "dwmapi", "gdi32", "gdiplus", "iphlpapi", "kernel32",
    "mpr", "msvcrt", "netapi32", "ntdll", "ole32", "oleacc", "oleaut32", "psapi", "secur32", "shell32", "shlwapi",
    "urlmon", "user32", "version", "wininet", "winhttp", "winmm", "ws2_32",
];

fn is_windows_library(library: &str) -> bool {
    let file = library.trim().rsplit(['\\', '/']).next().unwrap_or_default().to_ascii_lowercase();
    let stem = file.strip_suffix(".dll").unwrap_or(&file);
    WINDOWS_LIBRARIES.contains(&stem)
}

fn check(descriptor: &DynLinkDescriptorView<'_>) -> HalResult<()> {
    if !is_windows_library(descriptor.library) {
        return Ok(());
    }
    let message = format!(
        "{} is a part of Windows. DNA Calc stands in for some of its functions when Windows compatibility is on for this workbook",
        descriptor.library
    );
    let info = HostErrorInfo { description: Some(message.as_str().into()), ..Default::default() };
    Err(fault(53, message).with_host_error_info(info))
}

/// The names that `Lib "pricing.dll"` or `Lib "pricing"` may have as a file.
fn file_names(library: &str) -> Option<[String; 2]> {
    let library = library.trim();
    let stem = match library.rsplit_once('.') {
        Some((stem, end)) if end.eq_ignore_ascii_case("dll") => stem,
        Some(_) => return None,
        None => library,
    };
    let end = std::env::consts::DLL_EXTENSION;
    (!stem.is_empty() && !stem.contains(['\\', '/', ':'])).then(|| [format!("{stem}.{end}"), format!("lib{stem}.{end}")])
}

/// The file of a loaded library with one of `names`, from the text of [`loaded_libraries`].
fn loaded_file(maps: &str, names: &[String; 2]) -> Option<String> {
    maps.lines().find_map(|line| {
        let path = line.get(line.find('/')?..)?;
        names.iter().any(|name| path.rsplit('/').next() == Some(name.as_str())).then(|| path.to_owned())
    })
}

/// What the program has loaded, a line for each file with its path at the end.
#[cfg(not(target_os = "macos"))]
fn loaded_libraries() -> Option<String> {
    std::fs::read_to_string("/proc/self/maps").ok()
}

/// What the program has loaded, a line for each file. The system's own libraries are left out: a Mac program has
/// hundreds of them, and a name from Windows, such as `sqlite3.dll`, does not ask for the system's.
#[cfg(target_os = "macos")]
fn loaded_libraries() -> Option<String> {
    unsafe extern "C" {
        fn _dyld_image_count() -> u32;
        fn _dyld_get_image_name(index: u32) -> *const core::ffi::c_char;
    }
    // SAFETY: documented in <mach-o/dyld.h>; it only reads the loader's count.
    let count = unsafe { _dyld_image_count() };
    let paths = (0..count).filter_map(|index| {
        // SAFETY: the loader answers null for an index that is no longer there.
        let name = unsafe { _dyld_get_image_name(index) };
        // SAFETY: a name that is not null is the loader's own NUL-terminated path, copied here at once.
        let path = (!name.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(name) })?.to_str().ok()?;
        (!path.starts_with("/usr/lib/") && !path.starts_with("/System/")).then(|| path.to_owned())
    });
    Some(paths.collect::<Vec<_>>().join("\n"))
}

fn loaded_library(library: &str) -> Option<String> {
    loaded_file(&loaded_libraries()?, &file_names(library)?)
}

pub(super) struct PortableDeclare {
    host: Arc<dyn HostServices>,
    refuses_windows: bool,
    /// The files of the libraries found loaded, by the name in the `Declare`.
    loaded: RefCell<BTreeMap<String, String>>,
}

impl PortableDeclare {
    pub(super) fn new(host: Arc<dyn HostServices>) -> Self {
        let refuses_windows = !host.policy().windows_faithful;
        Self { host, refuses_windows, loaded: RefCell::default() }
    }

    /// Does `call` with the library that the descriptor names. One beside the workbook comes before one that is only loaded.
    fn with_library<T>(
        &self, descriptor: &DynLinkDescriptorView<'_>, call: impl Fn(&DynLinkDescriptorView<'_>) -> HalResult<T>,
    ) -> HalResult<T> {
        if self.refuses_windows {
            check(descriptor)?;
        }
        let found = self.loaded.borrow().get(descriptor.library).cloned();
        if let Some(file) = found {
            return call(&DynLinkDescriptorView { library: &file, ..descriptor.clone() });
        }
        let answer = call(descriptor);
        if !matches!(&answer, Err(error) if error.host_error_code == Some(53)) {
            return answer;
        }
        let Some(file) = loaded_library(descriptor.library) else { return answer };
        let answer = call(&DynLinkDescriptorView { library: &file, ..descriptor.clone() });
        self.loaded.borrow_mut().insert(descriptor.library.to_owned(), file);
        answer
    }
}

impl DynamicLinkHal for PortableDeclare {
    fn bind_descriptor(&self, descriptor: &DynLinkDescriptorView<'_>) -> HalResult<BindingHandle> {
        self.with_library(descriptor, |descriptor| self.host.dynlink().bind_descriptor(descriptor))
    }
    fn invoke_bound_variants(&self, binding: BindingHandle, args: &[Variant]) -> HalResult<(Variant, Vec<Variant>)> {
        self.host.dynlink().invoke_bound_variants(binding, args)
    }
    fn invoke_descriptor_variants(
        &self, descriptor: &DynLinkDescriptorView<'_>, args: &[Variant],
    ) -> HalResult<(Variant, Vec<Variant>)> {
        self.with_library(descriptor, |descriptor| self.host.dynlink().invoke_descriptor_variants(descriptor, args))
    }
    fn invoke_declare(&self, descriptor: &DynLinkDescriptorView<'_>, args: &[ComArg<'_>]) -> HalResult<Variant> {
        self.with_library(descriptor, |descriptor| self.host.dynlink().invoke_declare(descriptor, args))
    }
    fn invoke_descriptor_arguments(
        &self, descriptor: &DynLinkDescriptorView<'_>, args: &[RuntimeCallArgument],
    ) -> HalResult<(Variant, Vec<Variant>)> {
        self.with_library(descriptor, |descriptor| self.host.dynlink().invoke_descriptor_arguments(descriptor, args))
    }
    fn invoke_symbol_variant(&self, symbol: DynLinkSymbol, arg: &Variant) -> HalResult<Variant> {
        self.host.dynlink().invoke_symbol_variant(symbol, arg)
    }
    fn last_dll_error(&self) -> i32 {
        self.host.dynlink().last_dll_error()
    }
}

#[cfg(test)]
mod tests {
    use super::is_windows_library;
    #[cfg(not(windows))]
    use super::{file_names, loaded_file};

    #[test]
    fn a_library_of_windows_is_known_by_its_file_name() {
        for name in ["kernel32", "User32.DLL", r"C:\Windows\System32\shell32.dll", " gdi32 "] {
            assert!(is_windows_library(name), "{name}");
        }
        for name in ["libc.so.6", "pricing.dll", "kernel32.so", "/opt/lib/libuser32.so"] {
            assert!(!is_windows_library(name), "{name}");
        }
    }

    /// Not on Windows, where a library already has the name that a macro gives it.
    #[cfg(not(windows))]
    #[test]
    fn a_loaded_library_is_found_by_the_name_that_windows_gives_it() {
        let end = std::env::consts::DLL_EXTENSION;
        let file = format!("/opt/my add-in/lib/libpricing.{end}");
        let maps = format!("7f00-7f10 r-xp 00000000 08:01 12   {file}\n7f20-7f30 rw-p 00000000 00:00 0\n");
        let found = |library: &str| file_names(library).and_then(|names| loaded_file(&maps, &names));
        for library in ["pricing.dll", "Pricing.DLL", "pricing"] {
            let expected = (library != "Pricing.DLL").then_some(file.as_str());
            assert_eq!(found(library).as_deref(), expected, "{library}");
        }
        assert_eq!(found(&format!("libpricing.{end}")), None);
        assert_eq!(found("/elsewhere/pricing.dll"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_library_that_the_program_loaded_is_found_on_a_mac() {
        let folder = std::env::temp_dir().join(format!("dna-loaded-library-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (source, library) = (folder.join("loaded.c"), folder.join("libdna_loaded_probe.dylib"));
        std::fs::write(&source, "int dna_loaded_probe(void) { return 1; }\n").unwrap();
        let built = std::process::Command::new("cc").arg("-shared").arg(&source).arg("-o").arg(&library).status().unwrap();
        assert!(built.success());
        assert_eq!(super::loaded_library("dna_loaded_probe.dll"), None);
        let kept = calcvba_com::windows_ffi_bridge::OwnedLibrary::load_exact(library.as_os_str()).unwrap();
        let found = super::loaded_library("dna_loaded_probe.dll").unwrap();
        assert!(found.ends_with("/libdna_loaded_probe.dylib"), "{found}");
        drop(kept);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_windows_name_does_not_find_a_library_of_the_system() {
        let loaded = super::loaded_libraries().unwrap();
        let program = std::env::current_exe().unwrap();
        assert!(loaded.lines().any(|path| std::path::Path::new(path).file_name() == program.file_name()), "{loaded}");
        // Every Mac program has libSystem.B.dylib.
        assert_eq!(super::loaded_library("System.B"), None);
        assert_eq!(super::loaded_library("libSystem.B"), None);
    }
}
