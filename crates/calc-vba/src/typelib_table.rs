//! GUID-keyed type-library table (`PORTABLE_EXECUTION.md` 5.2, 5.3, dc-9brxh).
//!
//! Each referenced type library is in one of three states:
//! - `Implemented`: supplied by DNA Calc's descriptor or CalcVBA's portable implementation
//!   (`VBA`, `Excel`, `Office`, `stdole`, `MSForms`, `Scripting`, `VBScript_RegExp_55`).
//! - `TypesOnly`: CalcVBA's catalogue (VBIDE) or a loaded `tools/com-descriptor` `LibraryFile`
//!   supplies compile-time types, members, and enumerations. Instance creation needs runtime
//!   support and otherwise raises VBA error 429 ("ActiveX component can't create object").
//! - `Unknown`: no descriptor is available; independent modules compile and run, and only
//!   procedures naming its types fail at entry. Every unknown reference stays visible in the
//!   portability report even when dormant (owner decision 2, 2026-11-28).

use calc_object_model::descriptor::{Descriptor, TypeKind};
use calcvba_com::{ComInterfaceIid, TypeLibMetadataBlob, TypeLibResolveRequest};
use calcvba_symbol::portability::TypeLibraryState;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

// Microsoft Visual Basic for Applications Extensibility 5.3.
const VBIDE_LIBRARY: &str = "0002E157-0000-0000-C000-000000000046";

/// Microsoft Scripting Runtime (`scrrun.dll`).
pub const SCRIPTING_LIBRARY: &str = "420B2830-E718-11CF-893D-00A0C9054228";
/// Microsoft VBScript Regular Expressions 5.5 (`vbscript.dll`).
pub const VBSCRIPT_REGEXP_LIBRARY: &str = "3F4DACA7-160D-11D2-A8E9-00104B365C9F";
/// Alternate MSForms 2.0 library GUID observed in the VBA corpus (`corpus-vba-census.md`).
pub const MSFORMS_ALT_LIBRARY: &str = "92C78480-A79F-11D0-8ADF-00A0C91110EB";

/// Canonical corpus type-library GUIDs tracked for `TypesOnly` descriptor adoption
/// (`docs/plan/corpus-vba-census.md`, `dc-9brxh`). Each library stays `Unknown` until its
/// `tools/com-descriptor` JSON is loaded into a [`TypeLibraryTable`].
pub const CORPUS_TYPES_ONLY_GUIDS: &[(&str, &str)] = &[
    ("MSXML2", "F5078F18-C551-11D3-89B9-0000F81FE221"),
    ("ADODB", "B691E011-1797-432E-907A-4D8C69339129"),
    ("ADODB", "2A75196C-D9EB-4129-B803-931327F72D5C"),
    ("ADODB", "EF53050B-882E-4776-B643-EDA472E8E3F2"),
    ("WinHttp", "662901FC-6951-4854-9EB2-D9A2570F2B2E"),
    ("MSHTML", "3050F1C5-98B5-11CF-BB82-00AA00BDCE0B"),
    ("IWshRuntimeLibrary", "F935DC20-1CF0-11D0-ADB9-00C04FD58A0B"),
    ("Word", "00020905-0000-0000-C000-000000000046"),
    ("Outlook", "00062FFF-0000-0000-C000-000000000046"),
];

/// Normalize a GUID string to uppercase without braces.
pub fn normalize_guid(guid: &str) -> String {
    let trimmed = guid.trim();
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}'))
        && start < end
    {
        return trimmed[start + 1..end].to_ascii_uppercase();
    }
    trimmed.trim_matches(['{', '}']).to_ascii_uppercase()
}

/// Whether `guid` (or fallback `name` when no GUID was supplied) identifies a library that
/// DNA Calc / CalcVBA implements on every platform.
pub fn is_implemented_library(guid: Option<&str>, name: Option<&str>) -> bool {
    if let Some(guid) = guid {
        let normalized = normalize_guid(guid);
        return matches!(
            normalized.as_str(),
            crate::office::VBA_LIBRARY
                | crate::office::EXCEL_LIBRARY
                | crate::office::OFFICE_LIBRARY
                | crate::office::STDOLE_LIBRARY
                | crate::office::MSFORMS_LIBRARY
                | MSFORMS_ALT_LIBRARY
                | SCRIPTING_LIBRARY
                | VBSCRIPT_REGEXP_LIBRARY
        );
    }
    name.is_some_and(|name| {
        name.eq_ignore_ascii_case("VBA")
            || name.eq_ignore_ascii_case("Excel")
            || name.eq_ignore_ascii_case("Office")
            || name.eq_ignore_ascii_case("stdole")
            || name.eq_ignore_ascii_case("MSForms")
            || name.eq_ignore_ascii_case("Scripting")
            || name.eq_ignore_ascii_case("VBScript_RegExp_55")
    })
}

/// Whether `guid` or `name` identifies a library supplied by CalcVBA's built-in portable
/// catalogue (`stdole`, `Scripting`, `VBScript_RegExp_55` and VBIDE metadata).
pub fn is_portable_catalog_library(guid: Option<&str>, name: Option<&str>) -> bool {
    if let Some(guid) = guid {
        let normalized = normalize_guid(guid);
        return matches!(
            normalized.as_str(),
            crate::office::STDOLE_LIBRARY | SCRIPTING_LIBRARY | VBSCRIPT_REGEXP_LIBRARY | VBIDE_LIBRARY
        );
    }
    name.is_some_and(|name| {
        name.eq_ignore_ascii_case("stdole")
            || name.eq_ignore_ascii_case("Scripting")
            || name.eq_ignore_ascii_case("VBScript_RegExp_55")
            || name.eq_ignore_ascii_case("VBIDE")
    })
}

#[derive(Clone)]
struct TypesOnlyEntry {
    library_name: String,
    guid: String,
    descriptor: Arc<Descriptor>,
}

/// Registry of loaded `TypesOnly` descriptors keyed by library GUID and name.
#[derive(Clone, Default)]
pub struct TypeLibraryTable {
    entries: Vec<TypesOnlyEntry>,
    by_guid: HashMap<String, usize>,
    by_name: HashMap<String, usize>,
    prog_ids: HashSet<String>,
}

impl std::fmt::Debug for TypeLibraryTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<_> = self
            .entries
            .iter()
            .map(|e| format!("{}({})", e.library_name, e.guid))
            .collect();
        f.debug_struct("TypeLibraryTable")
            .field("types_only", &names)
            .finish()
    }
}

impl TypeLibraryTable {
    /// Construct the default table with all committed `TypesOnly` descriptors.
    ///
    /// Additional Windows-extracted descriptors (`tools/com-descriptor` JSON) plug in here
    /// via `add_types_only_json` once reviewed and committed (dc-9brxh).
    pub fn new() -> Self {
        Self::default()
    }

    /// Load a `tools/com-descriptor` `LibraryFile` JSON into this table as a `TypesOnly` library.
    pub fn add_types_only_json(&mut self, json: &str) -> Result<(), String> {
        let descriptor = Descriptor::from_files(&[json])?;
        let Some(info) = descriptor.libraries.first() else {
            return Err("descriptor JSON contains no library metadata".into());
        };
        let library_name = info.name.clone();
        let guid = normalize_guid(&info.guid);
        for (_, ty) in descriptor.types() {
            if ty.kind == TypeKind::Coclass {
                let prog_id = format!("{library_name}.{}", ty.name);
                self.prog_ids.insert(prog_id.to_ascii_lowercase());
            }
        }
        let idx = self.entries.len();
        self.by_guid.insert(guid.clone(), idx);
        self.by_name
            .insert(library_name.to_ascii_lowercase(), idx);
        self.entries.push(TypesOnlyEntry {
            library_name,
            guid,
            descriptor: Arc::new(descriptor),
        });
        Ok(())
    }

    /// Classify a referenced library by its GUID (preferred) or name.
    pub fn classify(&self, guid: Option<&str>, name: Option<&str>) -> TypeLibraryState {
        if is_implemented_library(guid, name) {
            return TypeLibraryState::Implemented;
        }
        if is_portable_catalog_library(guid, name) || self.find_entry(guid, name).is_some() {
            return TypeLibraryState::TypesOnly;
        }
        TypeLibraryState::Unknown
    }

    fn find_entry(&self, guid: Option<&str>, name: Option<&str>) -> Option<&TypesOnlyEntry> {
        if let Some(guid) = guid {
            let normalized = normalize_guid(guid);
            if let Some(&idx) = self.by_guid.get(&normalized) {
                return Some(&self.entries[idx]);
            }
        }
        if let Some(name) = name {
            if let Some(&idx) = self.by_name.get(&name.to_ascii_lowercase()) {
                return Some(&self.entries[idx]);
            }
        }
        None
    }

    /// Whether `request` matches a loaded `TypesOnly` descriptor.
    pub(crate) fn matches_request(&self, request: &TypeLibResolveRequest) -> bool {
        self.find_entry(request.libid_hint.as_deref(), Some(&request.reference_name))
            .is_some()
    }

    /// Resolve compile-time metadata for a loaded `TypesOnly` descriptor.
    pub(crate) fn resolve(&self, request: &TypeLibResolveRequest) -> Option<TypeLibMetadataBlob> {
        let entry = self.find_entry(request.libid_hint.as_deref(), Some(&request.reference_name))?;
        crate::descriptor::resolve_library_from_descriptor(
            &entry.descriptor,
            &entry.library_name,
            request,
            false,
            crate::events::DocumentEvents::None,
            true,
        )
    }

    /// Resolve an interface IID from a loaded `TypesOnly` descriptor.
    pub(crate) fn interface_iid(&self, request: &TypeLibResolveRequest) -> Option<ComInterfaceIid> {
        let entry = self.find_entry(request.libid_hint.as_deref(), Some(&request.reference_name))?;
        crate::descriptor::interface_iid_from_descriptor(
            &entry.descriptor,
            &entry.library_name,
            request,
        )
    }

    /// Whether `prog_id` belongs to a coclass declared in a `TypesOnly` library (whose creation
    /// off Windows raises VBA error 429).
    pub fn is_types_only_prog_id(&self, prog_id: &str) -> bool {
        self.prog_ids.contains(&prog_id.to_ascii_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CORPUS_TYPES_ONLY_GUIDS, SCRIPTING_LIBRARY, TypeLibraryTable, VBSCRIPT_REGEXP_LIBRARY,
    };
    use calcvba_symbol::portability::TypeLibraryState;

    const WORD_SAMPLE_JSON: &str = r#"{
        "library": {
            "name": "Word",
            "guid": "{00020905-0000-0000-C000-000000000046}",
            "version": "8.7",
            "lcid": 0,
            "source_file": "MSWORD.OLB",
            "file_version": "16.0"
        },
        "types": [
            {
                "name": "_Application",
                "guid": "{00020970-0000-0000-C000-000000000046}",
                "kind": "interface",
                "dual": true,
                "members": [
                    {
                        "name": "Name",
                        "dispid": 0,
                        "invoke": "get",
                        "params": [{"name": "prop", "type": "BSTR*", "flags": ["out", "retval"]}],
                        "return": "HRESULT"
                    }
                ]
            },
            {
                "name": "Application",
                "guid": "{000209FF-0000-0000-C000-000000000046}",
                "kind": "coclass",
                "interfaces": [{"name": "_Application", "default": true}]
            }
        ],
        "enums": [
            {
                "name": "WdSaveOptions",
                "members": [
                    {"name": "wdDoNotSaveChanges", "value": 0},
                    {"name": "wdSaveChanges", "value": -1}
                ]
            }
        ]
    }"#;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn table_classifies_implemented_types_only_and_unknown_by_guid() {
        let mut table = TypeLibraryTable::new();

        for (name, guid) in [
            ("VBA", crate::office::VBA_LIBRARY),
            ("Excel", crate::office::EXCEL_LIBRARY),
            ("Office", crate::office::OFFICE_LIBRARY),
            ("stdole", crate::office::STDOLE_LIBRARY),
            ("MSForms", crate::office::MSFORMS_LIBRARY),
            ("Scripting", SCRIPTING_LIBRARY),
            ("VBScript_RegExp_55", VBSCRIPT_REGEXP_LIBRARY),
        ] {
            assert_eq!(
                table.classify(Some(guid), Some(name)),
                TypeLibraryState::Implemented,
                "{name}"
            );
        }

        assert_eq!(
            table.classify(Some(super::VBIDE_LIBRARY), Some("VBIDE")),
            TypeLibraryState::TypesOnly,
        );

        // Unloaded corpus libraries stay Unknown so dormant references are never hidden.
        for (name, guid) in CORPUS_TYPES_ONLY_GUIDS {
            assert_eq!(
                table.classify(Some(guid), Some(name)),
                TypeLibraryState::Unknown,
                "{name} ({guid})"
            );
        }

        // Loading a tools/com-descriptor LibraryFile promotes that GUID to TypesOnly.
        table.add_types_only_json(WORD_SAMPLE_JSON).unwrap();
        assert_eq!(
            table.classify(Some("{00020905-0000-0000-C000-000000000046}"), Some("Word")),
            TypeLibraryState::TypesOnly
        );
        assert!(table.is_types_only_prog_id("Word.Application"));
        assert!(table.is_types_only_prog_id("word.application"));
        assert!(!table.is_types_only_prog_id("Outlook.Application"));

        // Arbitrary third-party GUID remains Unknown.
        assert_eq!(
            table.classify(Some("{1967BEAC-A012-4000-8000-000000000001}"), Some("MissingControls")),
            TypeLibraryState::Unknown
        );
    }
}
