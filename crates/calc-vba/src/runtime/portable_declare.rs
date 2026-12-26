//! `Declare` off Windows. A project calls real shared libraries. Without Windows compatibility a call to a library of
//! Windows itself is refused with the reason: CalcVBA would answer some of those calls with stand-ins of its own, which a
//! project meets only when a person turns Windows compatibility on.
//!
//! As in Windows, `Lib "pricing.dll"` also finds a library that the program has loaded already, wherever its file is: an
//! add-in's own, which its VBA code calls. On Linux that is `pricing.so` or `libpricing.so`.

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
    (!stem.is_empty() && !stem.contains(['\\', '/', ':'])).then(|| [format!("{stem}.so"), format!("lib{stem}.so")])
}

/// The file of a loaded library with one of `names`, from the text of `/proc/self/maps`.
fn loaded_file(maps: &str, names: &[String; 2]) -> Option<String> {
    maps.lines().find_map(|line| {
        let path = line.get(line.find('/')?..)?;
        names.iter().any(|name| path.rsplit('/').next() == Some(name.as_str())).then(|| path.to_owned())
    })
}

fn loaded_library(library: &str) -> Option<String> {
    let names = file_names(library)?;
    loaded_file(&std::fs::read_to_string("/proc/self/maps").ok()?, &names)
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
    use super::{file_names, is_windows_library, loaded_file};

    #[test]
    fn a_library_of_windows_is_known_by_its_file_name() {
        for name in ["kernel32", "User32.DLL", r"C:\Windows\System32\shell32.dll", " gdi32 "] {
            assert!(is_windows_library(name), "{name}");
        }
        for name in ["libc.so.6", "pricing.dll", "kernel32.so", "/opt/lib/libuser32.so"] {
            assert!(!is_windows_library(name), "{name}");
        }
    }

    #[test]
    fn a_loaded_library_is_found_by_the_name_that_windows_gives_it() {
        let maps = "7f00-7f10 r-xp 00000000 08:01 12   /opt/my add-in/lib/libpricing.so\n7f20-7f30 rw-p 00000000 00:00 0\n";
        let found = |library| file_names(library).and_then(|names| loaded_file(maps, &names));
        for library in ["pricing.dll", "Pricing.DLL", "pricing"] {
            let expected = (library != "Pricing.DLL").then_some("/opt/my add-in/lib/libpricing.so");
            assert_eq!(found(library).as_deref(), expected, "{library}");
        }
        assert_eq!(found("libpricing.so"), None);
        assert_eq!(found("/elsewhere/pricing.dll"), None);
    }
}
