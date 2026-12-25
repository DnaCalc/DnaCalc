//! `Declare` off Windows without Windows compatibility: a project calls real shared libraries, and a call to a
//! library of Windows itself is refused with the reason. CalcVBA would answer some of those calls with stand-ins of
//! its own, which a project meets only when a person turns Windows compatibility on.

use super::spreadsheet::fault;
use calcvba_com::call::ComArg;
use calcvba_hal::{
    HostServices,
    error::{HalResult, HostErrorInfo},
    traits::{DynLinkDescriptorView, DynamicLinkHal},
};
use calcvba_runtime::{BindingHandle, DynLinkSymbol, RuntimeCallArgument, Variant};
use std::sync::Arc;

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

pub(super) struct PortableDeclare(pub Arc<dyn HostServices>);

impl DynamicLinkHal for PortableDeclare {
    fn bind_descriptor(&self, descriptor: &DynLinkDescriptorView<'_>) -> HalResult<BindingHandle> {
        check(descriptor)?;
        self.0.dynlink().bind_descriptor(descriptor)
    }
    fn invoke_bound_variants(&self, binding: BindingHandle, args: &[Variant]) -> HalResult<(Variant, Vec<Variant>)> {
        self.0.dynlink().invoke_bound_variants(binding, args)
    }
    fn invoke_descriptor_variants(
        &self, descriptor: &DynLinkDescriptorView<'_>, args: &[Variant],
    ) -> HalResult<(Variant, Vec<Variant>)> {
        check(descriptor)?;
        self.0.dynlink().invoke_descriptor_variants(descriptor, args)
    }
    fn invoke_declare(&self, descriptor: &DynLinkDescriptorView<'_>, args: &[ComArg<'_>]) -> HalResult<Variant> {
        check(descriptor)?;
        self.0.dynlink().invoke_declare(descriptor, args)
    }
    fn invoke_descriptor_arguments(
        &self, descriptor: &DynLinkDescriptorView<'_>, args: &[RuntimeCallArgument],
    ) -> HalResult<(Variant, Vec<Variant>)> {
        check(descriptor)?;
        self.0.dynlink().invoke_descriptor_arguments(descriptor, args)
    }
    fn invoke_symbol_variant(&self, symbol: DynLinkSymbol, arg: &Variant) -> HalResult<Variant> {
        self.0.dynlink().invoke_symbol_variant(symbol, arg)
    }
    fn last_dll_error(&self) -> i32 {
        self.0.dynlink().last_dll_error()
    }
}

#[cfg(test)]
mod tests {
    use super::is_windows_library;

    #[test]
    fn a_library_of_windows_is_known_by_its_file_name() {
        for name in ["kernel32", "User32.DLL", r"C:\Windows\System32\shell32.dll", " gdi32 "] {
            assert!(is_windows_library(name), "{name}");
        }
        for name in ["libc.so.6", "pricing.dll", "kernel32.so", "/opt/lib/libuser32.so"] {
            assert!(!is_windows_library(name), "{name}");
        }
    }
}
