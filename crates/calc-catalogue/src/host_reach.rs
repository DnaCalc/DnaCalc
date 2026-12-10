//! Host-reach capability declarations for worksheet functions (PORTABLE_EXECUTION.md 7.3, dc-xy16l).
//!
//! Each entry declares the host facilities a worksheet function call may need so workbook
//! portability reports and policy checks read one catalogue source of truth.

use crate::DeclarationRef;

/// A host facility a worksheet function or formula feature may require.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FormulaHostNeed {
    /// Reads or constructs Windows path persona text (`CELL("filename")`, `INFO("directory")`,
    /// `IMPORTCSV`, `IMPORTTEXT`, external workbook links).
    WindowsPath,
    /// Reads files through the host filesystem or mount table (`IMPORTCSV`, `IMPORTTEXT`,
    /// external workbook links).
    FileTree,
    /// Reads OS or application identity (`INFO("osversion"|"system"|"release")`).
    Identity,
    /// Reads the host clock or random entropy (`NOW`, `TODAY`, `RAND`, `RANDBETWEEN`, `RANDARRAY`).
    Clock,
    /// Reaches the network (`WEBSERVICE`, `IMAGE`, remote external links).
    Network,
    /// Opens an external target when the user activates the link (`HYPERLINK`).
    OpenExternal,
    /// Activates a Windows COM / RTD server (`RTD`).
    OsCom,
    /// Calls native DLL / XLM registered code (`CALL`, `REGISTER.ID`).
    NativeCode,
    /// Reaches an external DDE server (`=app|topic!item`).
    Dde,
    /// Reaches an OLAP or external data connection (`CUBE*`).
    DataConnection,
    /// Requires a Microsoft cloud service and account (`STOCKHISTORY`, `TRANSLATE`,
    /// `DETECTLANGUAGE`, `PY`, `COPILOT`): refused on every host, Windows included.
    ExternalService,
}

impl FormulaHostNeed {
    /// Stable dotted capability key matching `PORTABLE_EXECUTION.md` and `needs.json`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::WindowsPath => "path.windows",
            Self::FileTree => "fs.tree",
            Self::Identity => "identity",
            Self::Clock => "clock",
            Self::Network => "network",
            Self::OpenExternal => "open.external",
            Self::OsCom => "com.os",
            Self::NativeCode => "native.code:library",
            Self::Dde => "dde",
            Self::DataConnection => "data.connection",
            Self::ExternalService => "external.service",
        }
    }

    /// Execution-policy reach capability key when the need reaches outside the workbook
    /// (`GUARDED_EXECUTION.md` 4.1).
    pub const fn reach_key(self) -> Option<&'static str> {
        match self {
            Self::FileTree => Some("fs.read"),
            Self::Network => Some("network"),
            Self::OsCom => Some("com.activate"),
            Self::NativeCode => Some("ffi"),
            Self::Dde => Some("dde"),
            Self::DataConnection => Some("data.connection"),
            Self::ExternalService => Some("network"),
            Self::WindowsPath | Self::Identity | Self::Clock | Self::OpenExternal => None,
        }
    }
}

const WINDOWS_PATH: &[FormulaHostNeed] = &[FormulaHostNeed::WindowsPath];
const IDENTITY: &[FormulaHostNeed] = &[FormulaHostNeed::Identity];
const INFO_DYNAMIC: &[FormulaHostNeed] = &[FormulaHostNeed::WindowsPath, FormulaHostNeed::Identity];
const CLOCK: &[FormulaHostNeed] = &[FormulaHostNeed::Clock];
const NETWORK: &[FormulaHostNeed] = &[FormulaHostNeed::Network];
const IMPORT_FILE: &[FormulaHostNeed] = &[FormulaHostNeed::FileTree, FormulaHostNeed::WindowsPath];
const OPEN_EXTERNAL: &[FormulaHostNeed] = &[FormulaHostNeed::OpenExternal];
const OS_COM: &[FormulaHostNeed] = &[FormulaHostNeed::OsCom];
const NATIVE_CODE: &[FormulaHostNeed] = &[FormulaHostNeed::NativeCode];
const DATA_CONNECTION: &[FormulaHostNeed] = &[FormulaHostNeed::DataConnection];
const EXTERNAL_SERVICE: &[FormulaHostNeed] = &[FormulaHostNeed::ExternalService];

/// Worst-case host facilities declared for a catalogue entry when call arguments are unknown.
pub fn host_needs_for_declaration(entry: DeclarationRef) -> &'static [FormulaHostNeed] {
    host_needs_for_call(entry.spelling(), None)
}

/// Host facilities required by a call to `spelling` (with or without `_xlfn.`/`_xlws.` prefix),
/// narrowed when the first argument is a statically known text literal (for `CELL` and `INFO`).
pub fn host_needs_for_call(
    spelling: &str,
    first_string_arg: Option<&str>,
) -> &'static [FormulaHostNeed] {
    let bare = crate::file_unprefixed(spelling);
    if bare.eq_ignore_ascii_case("CELL") {
        return match first_string_arg.map(|arg| arg.trim().to_ascii_lowercase()) {
            Some(ref info) if info == "filename" => WINDOWS_PATH,
            Some(ref info)
                if matches!(
                    info.as_str(),
                    "address"
                        | "col"
                        | "color"
                        | "contents"
                        | "format"
                        | "parentheses"
                        | "prefix"
                        | "protect"
                        | "row"
                        | "type"
                        | "width"
                ) =>
            {
                &[]
            }
            _ => WINDOWS_PATH,
        };
    }
    if bare.eq_ignore_ascii_case("INFO") {
        return match first_string_arg.map(|arg| arg.trim().to_ascii_lowercase()) {
            Some(ref info) if info == "directory" => WINDOWS_PATH,
            Some(ref info) if matches!(info.as_str(), "osversion" | "system" | "release") => {
                IDENTITY
            }
            Some(ref info)
                if matches!(
                    info.as_str(),
                    "numfile" | "origin" | "recalc" | "totmem" | "memavail" | "memused"
                ) =>
            {
                &[]
            }
            _ => INFO_DYNAMIC,
        };
    }
    if bare.eq_ignore_ascii_case("WEBSERVICE") || bare.eq_ignore_ascii_case("IMAGE") {
        return NETWORK;
    }
    if bare.eq_ignore_ascii_case("IMPORTCSV") || bare.eq_ignore_ascii_case("IMPORTTEXT") {
        return IMPORT_FILE;
    }
    if bare.eq_ignore_ascii_case("RTD") {
        return OS_COM;
    }
    if bare.eq_ignore_ascii_case("CALL") || bare.eq_ignore_ascii_case("REGISTER.ID") {
        return NATIVE_CODE;
    }
    if bare.eq_ignore_ascii_case("HYPERLINK") {
        return OPEN_EXTERNAL;
    }
    if bare.eq_ignore_ascii_case("NOW")
        || bare.eq_ignore_ascii_case("TODAY")
        || bare.eq_ignore_ascii_case("RAND")
        || bare.eq_ignore_ascii_case("RANDBETWEEN")
        || bare.eq_ignore_ascii_case("RANDARRAY")
    {
        return CLOCK;
    }
    if bare.eq_ignore_ascii_case("STOCKHISTORY")
        || bare.eq_ignore_ascii_case("TRANSLATE")
        || bare.eq_ignore_ascii_case("DETECTLANGUAGE")
        || bare.eq_ignore_ascii_case("PY")
        || bare.eq_ignore_ascii_case("COPILOT")
    {
        return EXTERNAL_SERVICE;
    }
    if bare.eq_ignore_ascii_case("CUBEMEMBER")
        || bare.eq_ignore_ascii_case("CUBEVALUE")
        || bare.eq_ignore_ascii_case("CUBESET")
        || bare.eq_ignore_ascii_case("CUBESETCOUNT")
        || bare.eq_ignore_ascii_case("CUBERANKEDMEMBER")
        || bare.eq_ignore_ascii_case("CUBEMEMBERPROPERTY")
        || bare.eq_ignore_ascii_case("CUBEKPIMEMBER")
    {
        return DATA_CONNECTION;
    }
    &[]
}

#[cfg(test)]
mod tests {
    use super::{FormulaHostNeed, host_needs_for_call};
    use crate::named;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn host_reach_catalogue_entries_declare_documented_needs() {
        assert_eq!(named("SUM").unwrap().host_needs(), &[]);
        assert_eq!(
            named("CELL").unwrap().host_needs(),
            &[FormulaHostNeed::WindowsPath]
        );
        assert_eq!(
            host_needs_for_call("CELL", Some("filename")),
            &[FormulaHostNeed::WindowsPath]
        );
        assert_eq!(host_needs_for_call("CELL", Some("row")), &[]);
        assert_eq!(
            host_needs_for_call("INFO", Some("directory")),
            &[FormulaHostNeed::WindowsPath]
        );
        for info in ["osversion", "system", "release"] {
            assert_eq!(
                host_needs_for_call("INFO", Some(info)),
                &[FormulaHostNeed::Identity],
                "{info}"
            );
        }
        assert_eq!(host_needs_for_call("INFO", Some("numfile")), &[]);
        assert_eq!(
            named("WEBSERVICE").unwrap().host_needs(),
            &[FormulaHostNeed::Network]
        );
        assert_eq!(
            named("IMAGE").unwrap().host_needs(),
            &[FormulaHostNeed::Network]
        );
        assert_eq!(
            named("IMPORTCSV").unwrap().host_needs(),
            &[FormulaHostNeed::FileTree, FormulaHostNeed::WindowsPath]
        );
        assert_eq!(
            named("IMPORTTEXT").unwrap().host_needs(),
            &[FormulaHostNeed::FileTree, FormulaHostNeed::WindowsPath]
        );
        assert_eq!(named("RTD").unwrap().host_needs(), &[FormulaHostNeed::OsCom]);
        assert_eq!(
            named("CALL").unwrap().host_needs(),
            &[FormulaHostNeed::NativeCode]
        );
        assert_eq!(
            named("REGISTER.ID").unwrap().host_needs(),
            &[FormulaHostNeed::NativeCode]
        );
        assert_eq!(
            named("HYPERLINK").unwrap().host_needs(),
            &[FormulaHostNeed::OpenExternal]
        );
        for name in ["NOW", "TODAY", "RAND", "RANDBETWEEN", "RANDARRAY"] {
            assert_eq!(
                named(name).unwrap().host_needs(),
                &[FormulaHostNeed::Clock],
                "{name}"
            );
        }
        for name in [
            "STOCKHISTORY",
            "TRANSLATE",
            "DETECTLANGUAGE",
            "PY",
            "COPILOT",
        ] {
            assert_eq!(
                named(name).unwrap().host_needs(),
                &[FormulaHostNeed::ExternalService],
                "{name}"
            );
        }
        for name in [
            "CUBEMEMBER",
            "CUBEVALUE",
            "CUBESET",
            "CUBESETCOUNT",
            "CUBERANKEDMEMBER",
            "CUBEMEMBERPROPERTY",
            "CUBEKPIMEMBER",
        ] {
            assert_eq!(
                named(name).unwrap().host_needs(),
                &[FormulaHostNeed::DataConnection],
                "{name}"
            );
        }
        assert_eq!(
            host_needs_for_call("_xlfn.STOCKHISTORY", None),
            &[FormulaHostNeed::ExternalService]
        );
    }
}
