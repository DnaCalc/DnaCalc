//! The loaded add-in set of a desktop application, once.
//!
//! OneCalc and DNA Calc both load add-ins, and both used to assemble the same pieces by hand: the
//! native XLL host, the Excel object model those XLLs see (`calc-com-host`'s projection, answering
//! `WM_GETOBJECT` on the shell's window chain), the RTD client, VBA and JavaScript modules, and the one
//! callable table that publishes every loaded function to CalcFml. [`AddinHost`] owns them and
//! nothing else does.
//!
//! What this crate does not know: any workbook, engine, document codec or user interface. It
//! reaches CalcFml (`CallableTable`, the user-function contract), CalcFunc's values, `calc-vba`
//! and the two native hosts, so it sits below OneCalc's dependency ceiling
//! (`tools/xtask/architecture.json` forbids `calc-host`, `calc-engine` and `calc-doc` here). An
//! application hands the table to its own owner of formulas (OneCalc's `Session`, DNA Calc's
//! workbook worker); what happens to a sheet cell stays that owner's business, and
//! [`AddinHost::sheet_changed`] and [`AddinHost::after_calculate`] only tell add-ins it happened.
//!
//! The XLL and COM halves of this crate need the Windows x64 shell (`calc-platform-desktop`), and
//! the embedded JavaScript loader is available on native platforms.
#[cfg(target_arch = "wasm32")]
compile_error!("calc-addin-host is native-only");

#[cfg(not(target_arch = "wasm32"))]
mod js;
mod settle;
#[cfg(not(target_arch = "wasm32"))]
pub use js::{JsBackend, load_js_addin, load_js_addin_on};
#[cfg(not(target_arch = "wasm32"))]
pub use calc_js_host::JsAddin;
#[cfg(not(target_arch = "wasm32"))]
mod host;
#[cfg(not(target_arch = "wasm32"))]
pub use host::{AddinHost, Document, VbaAddinLoad};

#[cfg(target_os = "linux")]
pub mod windows_addin;

#[cfg(windows)]
pub use calc_com_host::Projection;
#[cfg(not(target_arch = "wasm32"))]
pub use calc_xll_host::{Region, RtdClient, RtdInput};
#[cfg(not(target_arch = "wasm32"))]
pub use calc_fml::CallableTable;
#[cfg(windows)]
pub use calc_xll_host::{AsyncReturn, RegistrationInfo, RtdProvider, RunningVba, XllHost};
#[cfg(all(unix, not(target_arch = "wasm32")))]
pub use calc_xll_host::{AsyncReturn, RegistrationInfo, RtdProvider, RunningVba, XllHost};

/// Must run before this process creates a thread or loads an add-in.
///
/// Older Excel-DNA releases run their Excel-only start-up when the process is called `EXCEL.EXE`; the first variable
/// opts a host with its own name in. (Older releases can ignore it; the executable keeps its own name.) The second one
/// turns the ExcelDna.IntelliSense display off in every version: DNA Calc shows the same descriptions itself
/// (docs/architecture/ADDIN_INTELLISENSE.md). A value that the person set stays.
#[cfg(not(target_arch = "wasm32"))]
pub fn prepare_process() {
    // SAFETY: the caller runs this single-threaded, at the start of `main`.
    unsafe {
        #[cfg(windows)]
        std::env::set_var("EXCELDNA_ASSUME_EXCEL_PROCESS", "1");
        if std::env::var_os("EXCELDNA_INTELLISENSE_DISABLEDVERSIONS").is_none() {
            std::env::set_var("EXCELDNA_INTELLISENSE_DISABLEDVERSIONS", "*");
        }
    }
}

/// The bytes of the `.intellisense.xml` file that stands beside the add-in or workbook at `path` and describes its
/// functions, whichever case its name is written in. None when there is none, or it can't be read.
#[cfg(not(target_arch = "wasm32"))]
pub fn function_info_beside(path: &str) -> Option<Vec<u8>> {
    let wanted = calc_xll_values::function_info_file(path);
    let wanted = std::path::Path::new(&wanted);
    std::fs::read(wanted).ok().or_else(|| {
        // Its authors write `Adder.IntelliSense.xml`, and names on Linux keep their case.
        let name = wanted.file_name()?.to_str()?;
        let folder = wanted.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
        let entry = std::fs::read_dir(folder).ok()?.flatten()
            .find(|entry| entry.file_name().to_str().is_some_and(|entry| entry.eq_ignore_ascii_case(name)))?;
        std::fs::read(entry.path()).ok()
    })
}

/// A value as the harnesses' JSON reports show it: numbers, logicals and text as themselves,
/// an error as `{"error": "#N/A"}`, a blank as null, anything else as its debug text.
#[cfg(not(target_arch = "wasm32"))]
pub fn value_json(value: &calc_value::CalcValue) -> serde_json::Value {
    use calc_value::CoreRef;
    match value.core_ref() {
        CoreRef::Number(n) => serde_json::json!(n),
        CoreRef::Logical(b) => serde_json::json!(b),
        CoreRef::Text(t) => serde_json::json!(String::from_utf16_lossy(t.utf16_code_units())),
        CoreRef::Error(e) => serde_json::json!({"error":e.excel_spelling()}),
        CoreRef::Empty => serde_json::Value::Null,
        other => serde_json::json!({"value":format!("{other:?}")}),
    }
}
