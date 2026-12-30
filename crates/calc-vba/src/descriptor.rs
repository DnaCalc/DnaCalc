//! Type-library metadata for VBA's `Excel` and `Office` references, derived directly from
//! `calc-object-model`'s committed descriptor (`excel.json`, `office.json`). No private member
//! tables or synthetic Excel/Office IIDs live here (dc-piw0.5, docs/architecture/OBJECT_MODEL.md).
use calc_object_model::descriptor::{
    Descriptor, Guid, InterfaceId, InvokeKind, Member, Param, ParamFlag, TypeInfo, TypeKind,
    TypeRef,
};
use calcvba_com::{
    ComDefaultValue, ComInterfaceIid, OptionalParamDefault, SourceTypeKind, TypeLibAppObject,
    TypeLibConstantMetadata, TypeLibEventDispatchPath, TypeLibEventMetadata,
    TypeLibMemberInvokeKind, TypeLibMemberMetadata, TypeLibMetadataBlob, TypeLibParamType,
    TypeLibResolveRequest, TypeLibResolvedIdentity, TypeLibWireType,
};
use calcvba_symbol::TypeLibResolver;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

/// The members of Excel's `_Global` interface, the names a project can use without a qualifier
/// (<https://learn.microsoft.com/dotnet/api/microsoft.office.interop.excel._global>). Any other name
/// of `Application`, and a worksheet function's, is an undeclared name there.
const GLOBAL_MEMBERS: [&str; 49] = [
    "ActiveCell", "ActiveChart", "ActiveDialog", "ActiveMenuBar", "ActivePrinter", "ActiveSheet",
    "ActiveWindow", "ActiveWorkbook", "AddIns", "Application", "Assistant", "Cells", "Charts",
    "Columns", "CommandBars", "Creator", "DDEAppReturnCode", "DialogSheets",
    "Excel4IntlMacroSheets", "Excel4MacroSheets", "MenuBars", "Modules", "Names", "Parent",
    "Range", "Rows", "Selection", "Sheets", "ShortcutMenus", "ThisWorkbook", "Toolbars",
    "Windows", "Workbooks", "WorksheetFunction", "Worksheets", "_Evaluate", "_Run2", "Calculate",
    "DDEExecute", "DDEInitiate", "DDEPoke", "DDERequest", "DDETerminate", "Evaluate",
    "ExecuteExcel4Macro", "Intersect", "Run", "SendKeys", "Union",
];

/// Excel's real `_Global` interface GUID (`EXCEL.EXE`), used for the `Excel.Global` appobject.
pub(crate) const GLOBAL_GUID_TEXT: &str = "{000208DB-0000-0000-C000-000000000046}";

/// DNA Calc's own resumable-continuation numeric benchmark interface (`DnaCalcObjects.Range`).
pub(crate) const TYPED_RANGE_IID: [u8; 16] = *b"DnaCalcRange0001";

/// Document events currently delivered by DNA Calc's host (`dc-hsa5.12`).
pub(crate) fn guid_to_com_iid(guid: Guid) -> ComInterfaceIid {
    ComInterfaceIid {
        data1: guid.data1,
        data2: guid.data2,
        data3: guid.data3,
        data4: guid.data4,
    }
}

pub(crate) fn guid_to_bytes(guid: Guid) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    bytes[..4].copy_from_slice(&guid.data1.to_le_bytes());
    bytes[4..6].copy_from_slice(&guid.data2.to_le_bytes());
    bytes[6..8].copy_from_slice(&guid.data3.to_le_bytes());
    bytes[8..].copy_from_slice(&guid.data4);
    bytes
}

pub(crate) fn bytes_to_guid(bytes: [u8; 16]) -> Guid {
    Guid {
        data1: u32::from_le_bytes(bytes[..4].try_into().unwrap()),
        data2: u16::from_le_bytes(bytes[4..6].try_into().unwrap()),
        data3: u16::from_le_bytes(bytes[6..8].try_into().unwrap()),
        data4: bytes[8..].try_into().unwrap(),
    }
}

pub(crate) fn bytes_to_com_iid(bytes: [u8; 16]) -> ComInterfaceIid {
    guid_to_com_iid(bytes_to_guid(bytes))
}

pub(crate) fn global_iid_bytes() -> [u8; 16] {
    guid_to_bytes(Guid::parse(GLOBAL_GUID_TEXT).expect("valid _Global GUID"))
}

pub(crate) fn typed_range_com_iid() -> ComInterfaceIid {
    bytes_to_com_iid(TYPED_RANGE_IID)
}

pub(crate) fn interface_iid_bytes(id: InterfaceId) -> [u8; 16] {
    let descriptor = Descriptor::get();
    let iface = descriptor.default_interface(id);
    let guid = Guid::parse(&descriptor.ty(iface).guid).expect("descriptor interface GUID");
    guid_to_bytes(guid)
}

pub(crate) fn interface_id_by_name(name: &str) -> Option<InterfaceId> {
    let descriptor = Descriptor::get();
    let id = descriptor.id(name)?;
    Some(descriptor.default_interface(id))
}

/// The argument shapes a document event's callback can carry (`EventParameter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EventShape {
    Object,
    Boolean,
    BooleanByRef,
    Long,
}

/// The shapes of an Excel document event's arguments, or `None` when one is a scalar the event
/// callback cannot carry (String, enumerations).
fn event_shape(member: &Member) -> Option<Vec<EventShape>> {
    member
        .arguments()
        .map(|param| match param.ty.as_str() {
            "BOOL" => Some(EventShape::Boolean),
            "BOOL*" => Some(EventShape::BooleanByRef),
            "I4" => Some(EventShape::Long),
            ty => {
                let base = ty.strip_suffix('*')?;
                let scalar = base.starts_with("enum:")
                    || matches!(base, "BSTR" | "I4" | "I2" | "UI4" | "R8" | "VARIANT" | "BOOL");
                (!scalar).then_some(EventShape::Object)
            }
        })
        .collect()
}

/// The Excel event `event_name` of `host_document_type`, when its arguments are carriable.
pub(crate) fn event_for_object<'a>(
    descriptor: &'a Descriptor,
    host_document_type: &str,
    event_name: &str,
) -> Option<(&'a Member, Vec<EventShape>)> {
    let bare = bare_type(host_document_type);
    let events = if bare.eq_ignore_ascii_case("Worksheet") {
        "DocEvents"
    } else if bare.eq_ignore_ascii_case("Workbook") {
        "WorkbookEvents"
    } else if bare.eq_ignore_ascii_case("Application") {
        "AppEvents"
    } else if bare.eq_ignore_ascii_case("Chart") && CHART_EVENTS.iter().any(|event| event.eq_ignore_ascii_case(event_name)) {
        "ChartEvents"
    } else if bare.eq_ignore_ascii_case("QueryTable") {
        "RefreshEvents"
    } else if let Some((_, events)) = OBJECT_EVENTS.iter().find(|(ty, _)| bare.eq_ignore_ascii_case(ty)) {
        events
    } else {
        return None;
    };
    let member = event_member(descriptor, events, event_name)?;
    let shape = event_shape(member)?;
    Some((member, shape))
}

/// The objects of Office and of the VBA editor that raise events, by their interface, with the interface of the events.
pub(crate) const OBJECT_EVENTS: [(&str, &str); 4] = [
    ("_CommandBarButton", "_CommandBarButtonEvents"),
    ("_CommandBarComboBox", "_CommandBarComboBoxEvents"),
    ("CommandBarEvents", "_dispCommandBarControlEvents"),
    ("ReferencesEvents", "_dispReferencesEvents"),
];

fn bare_type(host_document_type: &str) -> &str {
    host_document_type.rsplit('.').next().unwrap_or(host_document_type)
}

fn event_member<'a>(descriptor: &'a Descriptor, events: &str, event_name: &str) -> Option<&'a Member> {
    descriptor
        .members(descriptor.id(events)?)
        .into_iter()
        .find(|member| member.name.eq_ignore_ascii_case(event_name))
}

/// The events of a chart that this host raises.
const CHART_EVENTS: [&str; 4] = ["Activate", "Deactivate", "Resize", "Select"];

/// Whether `event_name` is an Excel event of `host_document_type` that this host can't raise. Any other name after the
/// prefix, such as the `Handler` of `Worksheet_Handler`, is a procedure like the rest of the module's.
pub(crate) fn is_undelivered_document_event(host_document_type: &str, event_name: &str) -> bool {
    let bare = bare_type(host_document_type);
    let of_a_document = ["DocEvents", "WorkbookEvents", "ChartEvents"]
        .into_iter()
        .zip(["Worksheet", "Workbook", "Chart"])
        .any(|(events, ty)| bare.eq_ignore_ascii_case(ty) && event_member(Descriptor::get(), events, event_name).is_some());
    of_a_document && !is_delivered_document_event(host_document_type, event_name)
}

/// Whether `event_name` is an Excel event of `host_document_type` the project may handle. The
/// host raises only the events its commands cause; the others never fire in this host.
pub(crate) fn is_delivered_document_event(host_document_type: &str, event_name: &str) -> bool {
    event_for_object(Descriptor::get(), host_document_type, event_name).is_some()
}

/// Supplies `Excel` and `Office` metadata from `calc-object-model`'s committed descriptor, plus
/// DNA Calc's `DnaCalcObjects.Range` resumable-continuation benchmark interface.
pub(crate) struct DescriptorTypeLibResolver {
    /// Whether this compilation has a workbook document (`ThisWorkbook` on `Excel.Global`).
    pub(crate) has_workbook: bool,
    /// Which document events this project delivers (`None`, `Workbook`, or `All`).
    pub(crate) events: crate::events::DocumentEvents,
}

/// Resolves DNA Calc's descriptor libraries (`Excel`, `Office`, `DnaCalcObjects`) first, then
/// delegates other project references (`stdole`, `Scripting`, Windows registered libraries) to
/// CalcVBA's catalogue resolver.
pub(crate) struct WithReferences<'a> {
    pub(crate) own: &'a dyn TypeLibResolver,
    pub(crate) types_only: &'a crate::typelib_table::TypeLibraryTable,
    pub(crate) libraries: &'a [String],
    /// Whether the load's policy is Guarded.
    pub(crate) guarded: bool,
}

impl WithReferences<'_> {
    fn is_own_library(request: &TypeLibResolveRequest) -> bool {
        if request.reference_name.eq_ignore_ascii_case("Excel")
            || request.reference_name.eq_ignore_ascii_case("Office")
            || request.reference_name.eq_ignore_ascii_case("MSForms")
            || request
                .reference_name
                .eq_ignore_ascii_case("DnaCalcObjects")
        {
            return true;
        }
        request.libid_hint.as_deref().is_some_and(|hint| {
            let upper = hint.to_ascii_uppercase();
            upper.contains(crate::office::EXCEL_LIBRARY)
                || upper.contains(crate::office::OFFICE_LIBRARY)
                || upper.contains(crate::office::MSFORMS_LIBRARY)
        })
    }

    fn is_catalog_library(&self, request: &TypeLibResolveRequest) -> bool {
        self.libraries
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&request.reference_name))
    }
}

impl TypeLibResolver for WithReferences<'_> {
    fn dictionary_source(&self) -> calcvba_symbol::DictionarySource {
        if self.guarded {
            calcvba_symbol::DictionarySource::Engine
        } else {
            self.own.dictionary_source()
        }
    }

    fn interface_iid(
        &self,
        request: &TypeLibResolveRequest,
        blob: &TypeLibMetadataBlob,
    ) -> Option<ComInterfaceIid> {
        if Self::is_own_library(request) {
            self.own.interface_iid(request, blob)
        } else if self.types_only.matches_request(request) {
            self.types_only.interface_iid(request)
        } else if self.is_catalog_library(request) {
            calcvba_symbol::CatalogTypeLibResolver.interface_iid(request, blob)
        } else {
            self.own.interface_iid(request, blob)
        }
    }

    fn resolve(&self, request: &TypeLibResolveRequest) -> Option<TypeLibMetadataBlob> {
        if Self::is_own_library(request) {
            self.own.resolve(request)
        } else if self.types_only.matches_request(request) {
            self.types_only.resolve(request)
        } else if self.is_catalog_library(request) {
            calcvba_symbol::CatalogTypeLibResolver.resolve(request)
        } else {
            self.own.resolve(request)
        }
    }
}

/// [`WithReferences`] owning what it resolves against: a project compiled for the debugger keeps
/// it to compile watch expressions and Immediate lines at a stop (dc-jz14k.16).
pub(crate) struct OwnedReferences {
    /// DNA Calc's descriptor libraries; `None` for a project without the spreadsheet objects,
    /// which resolves against CalcVBA's catalogue.
    pub(crate) own: Option<DescriptorTypeLibResolver>,
    pub(crate) types_only: std::sync::Arc<crate::typelib_table::TypeLibraryTable>,
    pub(crate) libraries: Vec<String>,
    pub(crate) guarded: bool,
}

impl OwnedReferences {
    fn borrowed(&self) -> WithReferences<'_> {
        WithReferences {
            own: match &self.own {
                Some(own) => own,
                None => &calcvba_symbol::CatalogTypeLibResolver,
            },
            types_only: &self.types_only,
            libraries: &self.libraries,
            guarded: self.guarded,
        }
    }
}

impl TypeLibResolver for OwnedReferences {
    fn dictionary_source(&self) -> calcvba_symbol::DictionarySource {
        self.borrowed().dictionary_source()
    }

    fn interface_iid(
        &self,
        request: &TypeLibResolveRequest,
        blob: &TypeLibMetadataBlob,
    ) -> Option<ComInterfaceIid> {
        self.borrowed().interface_iid(request, blob)
    }

    fn resolve(&self, request: &TypeLibResolveRequest) -> Option<TypeLibMetadataBlob> {
        self.borrowed().resolve(request)
    }
}

impl DescriptorTypeLibResolver {
    fn match_library(request: &TypeLibResolveRequest) -> Option<&'static str> {
        if request
            .reference_name
            .eq_ignore_ascii_case("DnaCalcObjects")
        {
            return Some("DnaCalcObjects");
        }
        if request.reference_name.eq_ignore_ascii_case("Excel")
            || request.libid_hint.as_deref().is_some_and(|h| {
                h.to_ascii_uppercase()
                    .contains(crate::office::EXCEL_LIBRARY)
            })
        {
            return Some("Excel");
        }
        if request.reference_name.eq_ignore_ascii_case("Office")
            || request.libid_hint.as_deref().is_some_and(|h| {
                h.to_ascii_uppercase()
                    .contains(crate::office::OFFICE_LIBRARY)
            })
        {
            return Some("Office");
        }
        if request.reference_name.eq_ignore_ascii_case("MSForms")
            || request.libid_hint.as_deref().is_some_and(|h| {
                h.to_ascii_uppercase()
                    .contains(crate::office::MSFORMS_LIBRARY)
            })
        {
            return Some("MSForms");
        }
        None
    }

    fn resolve_dnacalc_objects(request: &TypeLibResolveRequest) -> Option<TypeLibMetadataBlob> {
        let Some(requested) = request.requested_coclass.as_deref() else {
            return Some(TypeLibMetadataBlob {
                constants: Vec::new().into(),
                identity: TypeLibResolvedIdentity {
                    reference_name: request.reference_name.clone(),
                    requested_coclass: None,
                    importlib: "calcvba-host-slots-v1".into(),
                    libid: None,
                    major_version: 1,
                    minor_version: 0,
                    lcid: None,
                    cache_key: "dnacalc-numeric-range-lib-v1".into(),
                },
                activation_prog_id: None,
                member_name_to_token: vec![],
                members: vec![],
                events: vec![],
                coclass_names: vec!["Range".into()],
                enum_type_names: Vec::new(),
                coclass_prog_ids: vec![],
                app_objects: vec![],
                extensible: false,
            });
        };
        if !requested.eq_ignore_ascii_case("Range") {
            return None;
        }
        let numeric = TypeLibMemberMetadata {
            name: "NumericValue".into(),
            token: 1,
            vtable_slot: Some(0),
            requires_argument: false,
            invoke_kind: TypeLibMemberInvokeKind::PropertyGet,
            parameter_names: vec![],
            parameter_optional: vec![],
            parameter_optional_defaults: vec![],
            is_default_member: true,
            parameter_types: vec![],
            parameter_wire_types: vec![],
            parameter_iids: vec![],
            return_type: Some(TypeLibParamType::Double),
            return_wire_type: None,
            callconv_is_stdcall: false,
            is_dual: false,
            interface_iid: Some(typed_range_com_iid()),
            source_typekind: None,
            vtable_slot_bound: Some(1),
        };
        Some(TypeLibMetadataBlob {
            constants: Vec::new().into(),
            identity: TypeLibResolvedIdentity {
                reference_name: request.reference_name.clone(),
                requested_coclass: Some("Range".into()),
                importlib: "calcvba-host-slots-v1".into(),
                libid: None,
                major_version: 1,
                minor_version: 0,
                lcid: None,
                cache_key: "dnacalc-numeric-range-v1".into(),
            },
            activation_prog_id: None,
            member_name_to_token: vec![(numeric.name.clone(), numeric.token)],
            members: vec![numeric],
            events: vec![],
            coclass_names: vec!["Range".into()],
            enum_type_names: Vec::new(),
            coclass_prog_ids: vec![],
            app_objects: vec![],
            extensible: false,
        })
    }

    /// The enumeration names belonging to `library`: those mentioned by descriptor parameters and
    /// return types (`enum:XlCalculation[I4]`, `enum:Office.MsoTriState[I4]`), plus constant-only
    /// enumerations whose members this library exposes. A variable declared `As XlCalculation`
    /// holds a Long.
    fn enum_type_names(descriptor: &Descriptor, library: &str) -> Vec<String> {
        let enums = descriptor.enumerations(library);
        if !enums.is_empty() {
            return enums.iter().map(|enumeration| enumeration.name.clone()).collect();
        }
        let mut names = std::collections::BTreeSet::new();
        for (id, _) in descriptor.types() {
            let owner_matches = descriptor.library(id).name.eq_ignore_ascii_case(library);
            for member in descriptor.members(id) {
                let texts = member.params.iter().map(|p| p.ty.as_str()).chain([member.ret.as_str()]);
                for text in texts {
                    if let Some(rest) = text.strip_prefix("enum:") {
                        let raw = rest.split('[').next().unwrap_or(rest);
                        if let Some((lib, name)) = raw.split_once('.') {
                            if lib.eq_ignore_ascii_case(library) {
                                names.insert(name.to_owned());
                            }
                        } else if owner_matches {
                            names.insert(raw.to_owned());
                        }
                    }
                }
            }
        }
        if library.eq_ignore_ascii_case("MSForms") {
            names.extend(
                crate::msforms_constants::MSFORMS_ENUM_NAMES.iter().map(|name| (*name).to_owned()),
            );
        }
        names.into_iter().collect()
    }

    fn library_coclasses(descriptor: &Descriptor, library: &str) -> Vec<String> {
        let mut names: Vec<String> = descriptor
            .types()
            .filter(|(id, _)| descriptor.library(*id).name.eq_ignore_ascii_case(library))
            .map(|(_, ty)| ty.name.clone())
            .collect();
        if library.eq_ignore_ascii_case("Excel") {
            names.push("Global".into());
        }
        names
    }

    fn library_identity(
        descriptor: &Descriptor,
        library: &str,
        request_name: &str,
        coclass: Option<&str>,
    ) -> TypeLibResolvedIdentity {
        let info = descriptor
            .libraries
            .iter()
            .find(|lib| lib.name.eq_ignore_ascii_case(library));
        let (major, minor) = info
            .and_then(|lib| lib.version.split_once('.'))
            .and_then(|(maj, min)| Some((maj.parse().ok()?, min.parse().ok()?)))
            .unwrap_or((1, 0));
        let libid = info.map(|lib| lib.guid.clone());
        let importlib = info
            .map(|lib| lib.source_file.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("descriptor:{library}"));
        let cache_key = match coclass {
            Some(name) => format!("dnacalc-descriptor:{library}:{name}"),
            None => format!("dnacalc-descriptor:{library}"),
        };
        TypeLibResolvedIdentity {
            reference_name: request_name.to_owned(),
            requested_coclass: coclass.map(str::to_owned),
            importlib,
            libid,
            major_version: major,
            minor_version: minor,
            lcid: info.map(|lib| lib.lcid),
            cache_key,
        }
    }

    fn resolve_descriptor_library(
        &self,
        library: &str,
        request: &TypeLibResolveRequest,
    ) -> Option<TypeLibMetadataBlob> {
        // Every project asks for much the same types, and each of them twice: once to check its modules, and once to
        // compile them. A type's metadata depends on nothing else than what is in the key.
        type Key = (String, String, Option<String>, bool, crate::events::DocumentEvents);
        static RESOLVED: LazyLock<Mutex<HashMap<Key, Arc<TypeLibMetadataBlob>>>> = LazyLock::new(Mutex::default);
        let resolved = || RESOLVED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let key = (
            library.to_owned(),
            request.reference_name.clone(),
            request.requested_coclass.clone(),
            self.has_workbook,
            self.events,
        );
        let known = resolved().get(&key).cloned();
        if let Some(blob) = known {
            return Some(TypeLibMetadataBlob::clone(&blob));
        }
        let blob = resolve_library_from_descriptor(
            Descriptor::get(),
            library,
            request,
            self.has_workbook,
            self.events,
            false,
        )?;
        resolved().insert(key, Arc::new(blob.clone()));
        Some(blob)
    }
}

pub(crate) fn interface_iid_from_descriptor(
    descriptor: &Descriptor,
    library: &str,
    request: &TypeLibResolveRequest,
) -> Option<ComInterfaceIid> {
    let requested = request.requested_coclass.as_deref()?;
    if library.eq_ignore_ascii_case("Excel") && requested.eq_ignore_ascii_case("Global") {
        return Some(bytes_to_com_iid(global_iid_bytes()));
    }
    let id = descriptor.id_in(library, requested)?;
    let iface = descriptor.default_interface(id);
    Guid::parse(&descriptor.ty(iface).guid).map(guid_to_com_iid)
}

pub(crate) fn resolve_library_from_descriptor(
    descriptor: &Descriptor,
    library: &str,
    request: &TypeLibResolveRequest,
    has_workbook: bool,
    events_mode: crate::events::DocumentEvents,
    types_only: bool,
) -> Option<TypeLibMetadataBlob> {
    let coclass_names = DescriptorTypeLibResolver::library_coclasses(descriptor, library);
    let coclass_prog_ids: Vec<(String, String)> = if types_only {
        coclass_names
            .iter()
            .filter_map(|name| {
                let id = descriptor.id_in(library, name)?;
                (descriptor.ty(id).kind == TypeKind::Coclass)
                    .then(|| (name.clone(), format!("{library}.{name}")))
            })
            .collect()
    } else {
        vec![]
    };
    let is_excel = !types_only && library.eq_ignore_ascii_case("Excel");
    let app_objects = if is_excel {
        vec![TypeLibAppObject {
            coclass: "Global".into(),
            clsid: GLOBAL_GUID_TEXT.into(),
            creatable: false,
        }]
    } else {
        vec![]
    };
    let Some(requested) = request.requested_coclass.as_deref() else {
        let mut enum_type_names = DescriptorTypeLibResolver::enum_type_names(descriptor, library);
        if is_excel {
            // These names were available to existing projects before the type-library export.
            enum_type_names.extend(["XlReadingOrder".into(), "XlFormatFromRightOrBelow".into()]);
        }
        return Some(TypeLibMetadataBlob {
            constants: library_constants(descriptor, library).into(),
            identity: DescriptorTypeLibResolver::library_identity(
                descriptor,
                library,
                &request.reference_name,
                None,
            ),
            activation_prog_id: None,
            member_name_to_token: vec![],
            members: vec![],
            events: vec![],
            coclass_names,
            enum_type_names,
            coclass_prog_ids,
            app_objects,
            extensible: false,
        });
    };

    // The library's own answer, above, names all its types, and a project asks for that too. A project has dozens of single
    // types, and the binder folds and sorts the names of each: a thousand names again for each was a third of a load.
    let coclass_names: Vec<_> = if types_only {
        coclass_names
    } else {
        coclass_names.into_iter().filter(|name| name.eq_ignore_ascii_case(requested)).collect()
    };
    if is_excel && requested.eq_ignore_ascii_case("Global") {
        let app_id = descriptor.default_interface(descriptor.id("Application")?);
        let global_iid = bytes_to_com_iid(global_iid_bytes());
        let mut members = Vec::new();
        let mut seen = HashSet::new();
        for member in descriptor.members(app_id) {
            if member.dispid == 0 {
                continue;
            }
            if !GLOBAL_MEMBERS.iter().any(|name| member.name.eq_ignore_ascii_case(name)) {
                continue;
            }
            if !has_workbook && member.name.eq_ignore_ascii_case("ThisWorkbook") {
                continue;
            }
            if !seen.insert((member.dispid, member.invoke)) {
                continue;
            }
            let mut meta = member_to_metadata(descriptor, app_id, member);
            meta.interface_iid = Some(global_iid);
            meta.is_dual = false;
            meta.source_typekind = Some(SourceTypeKind::Dispatch);
            meta.vtable_slot = None;
            meta.vtable_slot_bound = Some(7);
            members.push(meta);
        }
        let member_name_to_token = unique_name_tokens(&members);
        return Some(TypeLibMetadataBlob {
            constants: Vec::new().into(),
            identity: DescriptorTypeLibResolver::library_identity(
                descriptor,
                library,
                &request.reference_name,
                Some("Global"),
            ),
            activation_prog_id: None,
            member_name_to_token,
            members,
            events: vec![],
            coclass_names,
            coclass_prog_ids: vec![],
            enum_type_names: Vec::new(),
            app_objects,
            extensible: false,
        });
    }

    let id = descriptor.id_in(library, requested)?;
    let requested_ty = descriptor.ty(id);
    let iface_id = descriptor.default_interface(id);
    let mut members = Vec::new();
    let mut seen = HashSet::new();
    for member in descriptor.members(iface_id) {
        if !seen.insert((member.dispid, member.invoke)) {
            continue;
        }
        members.push(member_to_metadata(descriptor, iface_id, member));
    }
    if !types_only
        && descriptor
            .id("Application")
            .map(|app| descriptor.default_interface(app))
            == Some(iface_id)
    {
        let iid = Guid::parse(&descriptor.ty(iface_id).guid).map(guid_to_com_iid);
        members.extend(application_alias_metadata(descriptor, iid));
    }
    let mut events = if types_only {
        vec![]
    } else {
        coclass_events(descriptor, requested_ty, events_mode)
    };
    if !types_only
        && library.eq_ignore_ascii_case("MSForms")
        && requested_ty.name.eq_ignore_ascii_case("UserForm")
    {
        let iid = Guid::parse(&descriptor.ty(iface_id).guid).map(guid_to_com_iid);
        let source = descriptor
            .id_in("MSForms", "FormEvents")
            .map(|id| descriptor.ty(id).guid.clone());
        members.extend(userform_vbe_members(descriptor, iid));
        events.extend(userform_vbe_events(source));
    }
    let activation_prog_id = (types_only && requested_ty.kind == TypeKind::Coclass)
        .then(|| format!("{library}.{}", requested_ty.name));
    let extensible = !types_only && interface_extensible(descriptor, library, iface_id);
    let member_name_to_token = unique_name_tokens(&members);
    Some(TypeLibMetadataBlob {
        constants: Vec::new().into(),
        identity: DescriptorTypeLibResolver::library_identity(
            descriptor,
            library,
            &request.reference_name,
            Some(&requested_ty.name),
        ),
        activation_prog_id,
        member_name_to_token,
        members,
        events,
        coclass_names,
        enum_type_names: Vec::new(),
        coclass_prog_ids,
        app_objects,
        extensible,
    })
}

/// Whether a member `iface_id` does not declare binds late, by name, instead of being the compile
/// error "Method or data member not found": the interface (a coclass's default interface) does
/// not carry the type library's `nonextensible` flag. Excel 16.0 build 20625 (dc-n8m0t,
/// 2026-12-08) compiles an undeclared member on As Office.CommandBarControl, Range, Workbook and
/// Application, and refuses it on As Office.CommandBar and As Worksheet, exactly as the flags
/// reported by the registered type libraries say. For MSForms, Excel also compiles both a
/// Visible assignment and an undeclared method on Label, CommandButton, TextBox, ComboBox,
/// Frame and UserForm (dc-mctwe).
fn interface_extensible(descriptor: &Descriptor, library: &str, iface_id: InterfaceId) -> bool {
    (library.eq_ignore_ascii_case("Excel")
        || library.eq_ignore_ascii_case("Office")
        || library.eq_ignore_ascii_case("MSForms"))
        && !descriptor
            .ty(iface_id)
            .flags
            .iter()
            .any(|flag| flag.eq_ignore_ascii_case("nonextensible"))
}

impl TypeLibResolver for DescriptorTypeLibResolver {
    fn interface_iid(
        &self,
        request: &TypeLibResolveRequest,
        _blob: &TypeLibMetadataBlob,
    ) -> Option<ComInterfaceIid> {
        match Self::match_library(request)? {
            "DnaCalcObjects" => request
                .requested_coclass
                .as_deref()
                .filter(|name| name.eq_ignore_ascii_case("Range"))
                .map(|_| typed_range_com_iid()),
            library => {
                let requested = request.requested_coclass.as_deref()?;
                if library.eq_ignore_ascii_case("Excel") && requested.eq_ignore_ascii_case("Global")
                {
                    return Some(bytes_to_com_iid(global_iid_bytes()));
                }
                let descriptor = Descriptor::get();
                let id = descriptor.id_in(library, requested)?;
                let iface = descriptor.default_interface(id);
                Guid::parse(&descriptor.ty(iface).guid).map(guid_to_com_iid)
            }
        }
    }

    fn resolve(&self, request: &TypeLibResolveRequest) -> Option<TypeLibMetadataBlob> {
        match Self::match_library(request)? {
            "DnaCalcObjects" => Self::resolve_dnacalc_objects(request),
            library if request.importlib_hint.as_deref() == Some(DATA_OBJECT_ONLY) => {
                let ours = |name: &str| ["DataObject", "IDataAutoWrapper"].iter().any(|own| own.eq_ignore_ascii_case(name));
                if !request.requested_coclass.as_deref().is_none_or(ours) {
                    return None;
                }
                let mut blob = self.resolve_descriptor_library(library, request)?;
                blob.coclass_names.retain(|name| ours(name));
                if request.requested_coclass.is_none() {
                    blob.constants = Vec::new().into();
                    blob.enum_type_names.clear();
                }
                Some(blob)
            }
            library => self.resolve_descriptor_library(library, request),
        }
    }
}

/// The `import_lib` of a reference to the MSForms library that gives its DataObject and nothing
/// else: beside CalcForms, whose library has the controls and the constants.
pub(crate) const DATA_OBJECT_ONLY: &str = "MSForms DataObject";

/// First token of the members the VBE adds to a UserForm; FM20's type library does not declare
/// them (CalcForms FM20 facts, `FormEvents` "does not include Initialize, Activate, Deactivate,
/// QueryClose, Resize, or Terminate in this FM20 capture"). Their names and signatures are those of
/// the public documentation (`UserForm.Show`, `UserForm.Hide`, the `QueryClose` event: `Cancel As
/// Integer, CloseMode As Integer`).
pub(crate) const USERFORM_VBE_BASE: i32 = 0x4100_0000;

fn userform_vbe_members(
    descriptor: &Descriptor,
    iid: Option<ComInterfaceIid>,
) -> Vec<TypeLibMemberMetadata> {
    let member = |index: i32, name: &str, optional_variant: bool| TypeLibMemberMetadata {
        name: name.into(),
        token: USERFORM_VBE_BASE + index,
        vtable_slot: None,
        requires_argument: false,
        invoke_kind: TypeLibMemberInvokeKind::Method,
        parameter_names: if optional_variant { vec!["Modal".into()] } else { vec![] },
        parameter_optional: if optional_variant { vec![true] } else { vec![] },
        parameter_optional_defaults: if optional_variant {
            vec![OptionalParamDefault::OptionalVariant]
        } else {
            vec![]
        },
        is_default_member: false,
        parameter_types: if optional_variant { vec![TypeLibParamType::Variant] } else { vec![] },
        parameter_wire_types: if optional_variant {
            vec![TypeLibWireType::Automation(TypeLibParamType::Variant)]
        } else {
            vec![]
        },
        parameter_iids: if optional_variant { vec![None] } else { vec![] },
        return_type: None,
        return_wire_type: None,
        callconv_is_stdcall: true,
        is_dual: false,
        interface_iid: iid,
        source_typekind: Some(SourceTypeKind::Dispatch),
        vtable_slot_bound: Some(7),
    };
    let mut members = vec![
        member(0, "Show", true),
        member(1, "Hide", false),
    ];
    // Microsoft Forms documents the same Move and size members for UserForm and Control.
    if let Some(control) = descriptor.id_in("MSForms", "Control") {
        let control = descriptor.default_interface(control);
        for (index, name, kind) in [
            (2, "Move", InvokeKind::Method),
            (3, "Height", InvokeKind::Get),
            (3, "Height", InvokeKind::Put),
            (4, "Width", InvokeKind::Get),
            (4, "Width", InvokeKind::Put),
            (5, "Visible", InvokeKind::Get),
            (6, "Name", InvokeKind::Get),
            (7, "Tag", InvokeKind::Get),
            (7, "Tag", InvokeKind::Put),
            (8, "Left", InvokeKind::Get),
            (8, "Left", InvokeKind::Put),
            (9, "Top", InvokeKind::Get),
            (9, "Top", InvokeKind::Put),
        ] {
            let Some(control_member) = descriptor.member(control, name, kind) else {
                continue;
            };
            let mut metadata = TypeLibMemberMetadata {
                token: USERFORM_VBE_BASE + index,
                vtable_slot: None,
                is_dual: false,
                interface_iid: iid,
                source_typekind: Some(SourceTypeKind::Dispatch),
                vtable_slot_bound: Some(7),
                ..member_to_metadata(descriptor, control, control_member)
            };
            if name == "Move" {
                metadata.requires_argument = true;
                metadata.parameter_names.truncate(4);
                metadata.parameter_optional = vec![false, true, true, true];
                metadata.parameter_optional_defaults = vec![
                    OptionalParamDefault::Required,
                    OptionalParamDefault::OptionalVariant,
                    OptionalParamDefault::OptionalVariant,
                    OptionalParamDefault::OptionalVariant,
                ];
                metadata.parameter_types = vec![TypeLibParamType::Single,
                    TypeLibParamType::Variant, TypeLibParamType::Variant, TypeLibParamType::Variant];
                metadata.parameter_wire_types = metadata.parameter_types.iter().copied()
                    .map(TypeLibWireType::Automation).collect();
                metadata.parameter_iids.truncate(4);
            }
            members.push(metadata);
        }
    }
    // Excel 20625's Object Browser: `Property StartUpPosition As Integer` of the form's `_Form`
    // interface (frm1 smc7-answers).
    let position: Vec<_> = members
        .iter()
        .filter(|m| m.name == "Left")
        .map(|left| {
            let get = left.invoke_kind == TypeLibMemberInvokeKind::PropertyGet;
            let integer = TypeLibWireType::Automation(TypeLibParamType::Integer);
            TypeLibMemberMetadata {
                name: "StartUpPosition".into(),
                token: USERFORM_VBE_BASE + 13,
                parameter_types: if get { vec![] } else { vec![TypeLibParamType::Integer] },
                parameter_wire_types: if get { vec![] } else { vec![integer.clone()] },
                return_type: get.then_some(TypeLibParamType::Integer),
                return_wire_type: get.then_some(integer),
                ..left.clone()
            }
        })
        .collect();
    members.extend(position);
    members
}

fn userform_vbe_events(source_guid: Option<String>) -> Vec<TypeLibEventMetadata> {
    use TypeLibParamType as P;
    let event = |index: i32, name: &str, parameters: Vec<P>| TypeLibEventMetadata {
        name: name.into(),
        token: USERFORM_VBE_BASE + 0x100 + index,
        callback_arity: parameters.len() as u8,
        parameter_iids: vec![None; parameters.len()],
        parameter_types: parameters,
        dispatch_path: TypeLibEventDispatchPath::Dispatch,
        connection_point_iid: source_guid.clone(),
        dispatch_member_id: Some(USERFORM_VBE_BASE + 0x100 + index),
        coclass: Some("UserForm".into()),
    };
    vec![
        event(0, "Initialize", vec![]),
        event(1, "Terminate", vec![]),
        event(2, "Activate", vec![]),
        event(3, "Deactivate", vec![]),
        event(4, "Resize", vec![]),
    ]
}

/// First token of the worksheet-function names Excel's `Application` answers though its type
/// library does not declare them (`Application.Match`, `.CountA`, `.Transpose`, dc-711ye).
pub(crate) const APPLICATION_ALIAS_BASE: i32 = 0x4000_0000;

/// The `WorksheetFunction` methods `Application` does not declare itself, in token order: the
/// member at index `i` has token [`APPLICATION_ALIAS_BASE`] + `i`.
pub(crate) fn application_alias_members(descriptor: &Descriptor) -> Vec<&Member> {
    let (Some(app), Some(functions)) = (descriptor.id("Application"), descriptor.id("WorksheetFunction"))
    else {
        return Vec::new();
    };
    let app = descriptor.default_interface(app);
    let functions = descriptor.default_interface(functions);
    // Those that `Application` declares, and then those given already.
    let mut seen: HashSet<String> = descriptor.members(app).iter().map(|m| m.name.to_ascii_lowercase()).collect();
    descriptor
        .members(functions)
        .into_iter()
        .filter(|m| m.invoke == InvokeKind::Method && m.dispid != 0)
        .filter(|m| seen.insert(m.name.to_ascii_lowercase()))
        .collect()
}

/// Blob members for [`application_alias_members`]: late-by-token methods on the Application.
fn application_alias_metadata(
    descriptor: &Descriptor,
    iid: Option<ComInterfaceIid>,
) -> Vec<TypeLibMemberMetadata> {
    let Some(functions) = descriptor.id("WorksheetFunction") else {
        return Vec::new();
    };
    let functions = descriptor.default_interface(functions);
    application_alias_members(descriptor)
        .into_iter()
        .enumerate()
        .map(|(index, member)| {
            let mut meta = member_to_metadata(descriptor, functions, member);
            meta.token = APPLICATION_ALIAS_BASE + index as i32;
            meta.interface_iid = iid;
            meta.is_dual = false;
            meta.source_typekind = Some(SourceTypeKind::Dispatch);
            meta.vtable_slot = None;
            meta.vtable_slot_bound = Some(7);
            meta
        })
        .collect()
}

fn unique_name_tokens(members: &[TypeLibMemberMetadata]) -> Vec<(String, i32)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for m in members {
        if seen.insert(m.name.to_ascii_lowercase()) {
            out.push((m.name.clone(), m.token));
        }
    }
    out
}

fn coclass_events(
    descriptor: &Descriptor,
    ty: &TypeInfo,
    scope: crate::events::DocumentEvents,
) -> Vec<TypeLibEventMetadata> {
    if ty.kind != TypeKind::Coclass {
        return vec![];
    }
    let is_worksheet = ty.name.eq_ignore_ascii_case("Worksheet");
    let is_workbook = ty.name.eq_ignore_ascii_case("Workbook");
    if (is_worksheet && scope != crate::events::DocumentEvents::All)
        || (is_workbook && scope == crate::events::DocumentEvents::None)
    {
        return vec![];
    }
    let mut events = Vec::new();
    for ci in ty.coclass_interfaces.iter().filter(|ci| ci.source) {
        let Some(source_id) = descriptor.id(&ci.name) else {
            continue;
        };
        let source_ty = descriptor.ty(source_id);
        for member in descriptor.members(source_id) {
            if (is_worksheet || is_workbook) && !is_delivered_document_event(&ty.name, &member.name)
            {
                continue;
            }
            let mut param_types = Vec::new();
            let mut param_iids = Vec::new();
            for param in member.arguments() {
                let (pty, _, iid) = map_param_type(descriptor, param);
                param_types.push(pty);
                param_iids.push(iid);
            }
            events.push(TypeLibEventMetadata {
                name: member.name.clone(),
                token: member.dispid,
                callback_arity: param_types.len() as u8,
                parameter_types: param_types,
                parameter_iids: param_iids,
                dispatch_path: TypeLibEventDispatchPath::Dispatch,
                connection_point_iid: Some(source_ty.guid.clone()),
                dispatch_member_id: Some(member.dispid),
                coclass: Some(ty.name.clone()),
            });
        }
    }
    events
}

fn member_to_metadata(
    descriptor: &Descriptor,
    iface_id: InterfaceId,
    member: &Member,
) -> TypeLibMemberMetadata {
    let iface = descriptor.ty(iface_id);
    let iface_iid = Guid::parse(&iface.guid).map(guid_to_com_iid);
    let invoke_kind = match member.invoke {
        InvokeKind::Get => TypeLibMemberInvokeKind::PropertyGet,
        InvokeKind::Put => TypeLibMemberInvokeKind::PropertyPut,
        InvokeKind::Putref => TypeLibMemberInvokeKind::PropertyPutRef,
        InvokeKind::Method => TypeLibMemberInvokeKind::Method,
    };

    let mut parameter_names = Vec::new();
    let mut parameter_optional = Vec::new();
    let mut parameter_optional_defaults = Vec::new();
    let mut parameter_types = Vec::new();
    let mut parameter_wire_types = Vec::new();
    let mut parameter_iids = Vec::new();
    let mut requires_argument = false;

    for (index, param) in member.params.iter().enumerate() {
        if param.has(ParamFlag::Retval) {
            continue;
        }
        if param.has(ParamFlag::Lcid) {
            parameter_names.push(param.name.clone().unwrap_or_else(|| "lcid".into()));
            parameter_optional.push(true);
            parameter_optional_defaults.push(OptionalParamDefault::Lcid);
            parameter_types.push(TypeLibParamType::Long);
            parameter_wire_types.push(TypeLibWireType::Automation(TypeLibParamType::Long));
            parameter_iids.push(None);
            continue;
        }
        let name = param
            .name
            .clone()
            .unwrap_or_else(|| format!("arg{index}"));
        let optional = param.has(ParamFlag::Optional) || param.has(ParamFlag::Hasdefault);
        let (pty, wire, iid) = map_param_type(descriptor, param);
        let default = if let Some(value) = param.default.as_ref().and_then(|v| json_default(v, pty))
        {
            OptionalParamDefault::HasDefault(value)
        } else if optional {
            OptionalParamDefault::OptionalVariant
        } else {
            requires_argument = true;
            OptionalParamDefault::Required
        };
        parameter_names.push(name);
        parameter_optional.push(optional);
        parameter_optional_defaults.push(default);
        parameter_types.push(pty);
        parameter_wire_types.push(wire);
        parameter_iids.push(iid);
    }

    let (return_type, return_wire_type) = map_return_type(descriptor, iface, member);

    TypeLibMemberMetadata {
        name: member.name.clone(),
        token: member.dispid,
        vtable_slot: if iface.dual { member.slot } else { None },
        requires_argument,
        invoke_kind,
        parameter_names,
        parameter_optional,
        parameter_optional_defaults,
        is_default_member: member.dispid == 0,
        parameter_types,
        parameter_wire_types,
        parameter_iids,
        return_type,
        return_wire_type,
        callconv_is_stdcall: true,
        is_dual: iface.dual,
        interface_iid: iface_iid,
        source_typekind: Some(if iface.dual {
            SourceTypeKind::Interface
        } else {
            SourceTypeKind::Dispatch
        }),
        vtable_slot_bound: if iface.dual {
            iface.vtable_slots
        } else {
            Some(7)
        },
    }
}

fn json_default(value: &serde_json::Value, pty: TypeLibParamType) -> Option<ComDefaultValue> {
    match value {
        serde_json::Value::Bool(b) => Some(ComDefaultValue::Bool(*b)),
        serde_json::Value::Number(n) => {
            if matches!(pty, TypeLibParamType::Double | TypeLibParamType::Single) {
                n.as_f64().map(|v| ComDefaultValue::FloatBits(v.to_bits()))
            } else {
                n.as_i64()
                    .map(ComDefaultValue::Int)
                    .or_else(|| n.as_f64().map(|v| ComDefaultValue::FloatBits(v.to_bits())))
            }
        }
        serde_json::Value::String(s) => Some(ComDefaultValue::Str(s.clone())),
        serde_json::Value::Null => None,
        _ => None,
    }
}

fn known_interface_pointer(
    descriptor: &Descriptor,
    name: &str,
) -> Option<(String, Option<ComInterfaceIid>)> {
    if name.eq_ignore_ascii_case("IDispatch") || name.eq_ignore_ascii_case("IUnknown") {
        return None;
    }
    let id = descriptor.id(name)?;
    let lib = descriptor.library(id);
    if !lib.name.eq_ignore_ascii_case("Excel") && !lib.name.eq_ignore_ascii_case("Office") {
        return None;
    }
    let ty = descriptor.ty(id);
    let iface = descriptor.default_interface(id);
    let iid = Guid::parse(&descriptor.ty(iface).guid).map(guid_to_com_iid);
    Some((format!("{}.{}", lib.name, ty.name), iid))
}

fn map_base_type(base: &str, by_ref: bool) -> TypeLibParamType {
    use TypeLibParamType as P;
    match (base, by_ref) {
        ("VARIANT", false) => P::Variant,
        ("VARIANT", true) => P::ByRefVariant,
        ("BSTR", false) => P::String,
        ("BSTR", true) => P::ByRefString,
        ("BOOL", false) => P::Boolean,
        ("BOOL", true) => P::ByRefBoolean,
        ("I4" | "INT" | "UI4" | "UINT" | "ERROR" | "HRESULT", false) => P::Long,
        ("I4" | "INT" | "UI4" | "UINT" | "ERROR" | "HRESULT", true) => P::ByRefLong,
        ("I2" | "UI2", false) => P::Integer,
        ("I2" | "UI2", true) => P::ByRefInteger,
        ("UI1" | "I1", false) => P::Byte,
        ("UI1" | "I1", true) => P::ByRefByte,
        ("I8" | "UI8", false) => P::LongLong,
        ("I8" | "UI8", true) => P::ByRefLongLong,
        ("R4", false) => P::Single,
        ("R4", true) => P::ByRefSingle,
        ("R8", false) => P::Double,
        ("R8", true) => P::ByRefDouble,
        ("DATE", false) => P::Date,
        ("DATE", true) => P::ByRefDate,
        ("CY", false) => P::Currency,
        ("CY", true) => P::ByRefCurrency,
        ("DECIMAL", false) => P::Decimal,
        ("DECIMAL", true) => P::ByRefDecimal,
        (_, false) => P::Variant,
        (_, true) => P::ByRefVariant,
    }
}

fn map_param_type(
    descriptor: &Descriptor,
    param: &Param,
) -> (TypeLibParamType, TypeLibWireType, Option<ComInterfaceIid>) {
    let by_ref = param.has(ParamFlag::Out);
    let underlying = param.type_ref().underlying();
    let effective = if by_ref {
        match underlying {
            TypeRef::Pointer(inner) => *inner,
            other => other,
        }
    } else {
        underlying
    };
    map_type_ref(descriptor, &effective, by_ref)
}

fn map_return_type(
    descriptor: &Descriptor,
    iface: &TypeInfo,
    member: &Member,
) -> (Option<TypeLibParamType>, Option<TypeLibWireType>) {
    if iface.dual {
        let Some(retval) = member.retval() else {
            return (None, None);
        };
        let unwrapped = match retval.type_ref().underlying() {
            TypeRef::Pointer(inner) => *inner,
            other => other,
        };
        let (ty, wire, _) = map_type_ref(descriptor, &unwrapped, false);
        (Some(ty), Some(wire))
    } else {
        let ret = TypeRef::parse(&member.ret).underlying();
        if matches!(&ret, TypeRef::Base(b) if b == "VOID" || b == "HRESULT") {
            return (None, None);
        }
        let (ty, wire, _) = map_type_ref(descriptor, &ret, false);
        (Some(ty), Some(wire))
    }
}

fn map_type_ref(
    descriptor: &Descriptor,
    ty: &TypeRef,
    by_ref: bool,
) -> (TypeLibParamType, TypeLibWireType, Option<ComInterfaceIid>) {
    match ty {
        TypeRef::Base(b) => {
            let p = map_base_type(b, by_ref);
            (p, TypeLibWireType::Automation(p), None)
        }
        TypeRef::Pointer(inner) => match inner.as_ref() {
            TypeRef::Named(name) => {
                if !by_ref
                    && let Some((qualified, iid)) = known_interface_pointer(descriptor, name)
                {
                    (
                        TypeLibParamType::Object,
                        TypeLibWireType::InterfacePointer { name: qualified },
                        iid,
                    )
                } else {
                    let p = if by_ref {
                        TypeLibParamType::ByRefObject
                    } else {
                        TypeLibParamType::Object
                    };
                    (p, TypeLibWireType::Automation(p), None)
                }
            }
            TypeRef::Base(b) => {
                let p = map_base_type(b, by_ref);
                (p, TypeLibWireType::Automation(p), None)
            }
            TypeRef::SafeArray(_) => (
                TypeLibParamType::Variant,
                if by_ref {
                    TypeLibWireType::ByRefSafeArrayVariant
                } else {
                    TypeLibWireType::SafeArrayVariant
                },
                None,
            ),
            other => map_type_ref(descriptor, other, by_ref),
        },
        TypeRef::Named(name) => {
            if !by_ref
                && let Some((qualified, iid)) = known_interface_pointer(descriptor, name)
            {
                (
                    TypeLibParamType::Object,
                    TypeLibWireType::InterfacePointer { name: qualified },
                    iid,
                )
            } else {
                let p = if by_ref {
                    TypeLibParamType::ByRefObject
                } else {
                    TypeLibParamType::Object
                };
                (p, TypeLibWireType::Automation(p), None)
            }
        }
        TypeRef::SafeArray(_) => (
            TypeLibParamType::Variant,
            if by_ref {
                TypeLibWireType::ByRefSafeArrayVariant
            } else {
                TypeLibWireType::SafeArrayVariant
            },
            None,
        ),
        TypeRef::Enum { base, .. } => {
            let p = map_base_type(base, by_ref);
            (p, TypeLibWireType::Automation(p), None)
        }
        TypeRef::Alias { base, .. } => map_type_ref(descriptor, base, by_ref),
        TypeRef::Record(_) => {
            let p = if by_ref {
                TypeLibParamType::ByRefVariant
            } else {
                TypeLibParamType::Variant
            };
            (p, TypeLibWireType::Automation(p), None)
        }
    }
}

fn library_constants(descriptor: &Descriptor, library: &str) -> Vec<TypeLibConstantMetadata> {
    let enums = descriptor.enumerations(library);
    if enums.is_empty() && library.eq_ignore_ascii_case("MSForms") {
        return msforms_constants();
    }
    enums.iter()
        .flat_map(|enumeration| enumeration.members.iter().map(move |member| (enumeration, member)))
        .map(|(enumeration, member)| TypeLibConstantMetadata {
            // `XlCalculation.xlCalculationManual` and `Excel.XlCalculation.xlCalculationManual` name it too.
            owner: enumeration.name.clone(),
            name: member.name.clone(),
            value: ComDefaultValue::Int(member.value),
        })
        .collect()
}

fn msforms_constants() -> Vec<TypeLibConstantMetadata> {
    crate::msforms_constants::MSFORMS_ENUM_CONSTANTS
        .iter()
        .map(|&(name, value)| TypeLibConstantMetadata {
            owner: "MSForms".into(),
            name: name.into(),
            value: ComDefaultValue::Int(value),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn exported_constants_and_enum_types_come_from_their_library() {
        let excel = r#"{
            "library":{"name":"Excel","guid":"","version":"1.9"},
            "types":[],
            "enums":[{"name":"XlProbe","members":[{"name":"xlProbe","value":-4162}]}]
        }"#;
        let office = r#"{
            "library":{"name":"Office","guid":"","version":"2.8"},
            "types":[],
            "enums":[{"name":"MsoProbe","members":[{"name":"msoProbe","value":0}]}]
        }"#;
        let descriptor = Descriptor::from_files(&[excel, office]).unwrap();
        for (library, enum_name, name, expected) in [
            ("Excel", "XlProbe", "xlProbe", -4162),
            ("Office", "MsoProbe", "msoProbe", 0),
        ] {
            assert_eq!(DescriptorTypeLibResolver::enum_type_names(&descriptor, library), [enum_name]);
            let constants = library_constants(&descriptor, library);
            assert_eq!(constants.len(), 1);
            assert_eq!(constants[0].owner, enum_name);
            assert_eq!(constants[0].name, name);
            assert!(matches!(constants[0].value, ComDefaultValue::Int(value) if value == expected));
        }
    }

    /// dc-y7tqj: each library exposes its own enum types, including enums used only for constants.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_y7tqj_enum_type_names_scoped_per_library_and_include_constant_only_enums() {
        let resolver = DescriptorTypeLibResolver {
            has_workbook: true,
            events: crate::events::DocumentEvents::All,
        };
        let req = |name: &str| TypeLibResolveRequest {
            reference_name: name.into(),
            requested_coclass: None,
            importlib_hint: None,
            libid_hint: None,
            major_version_hint: None,
            minor_version_hint: None,
            lcid_hint: None,
        };
        let excel = resolver.resolve_descriptor_library("Excel", &req("Excel")).expect("Excel typelib");
        assert!(
            excel.enum_type_names.iter().all(|n| !n.contains('.') && !n.starts_with("Mso")),
            "Excel enum_type_names leaked Office/dotted entries: {:?}",
            excel.enum_type_names.iter().filter(|n| n.contains('.') || n.starts_with("Mso")).collect::<Vec<_>>()
        );
        for expected in [
            "XlCalculation",
            "XlCVError",
            "XlLineStyle",
            "XlUnderlineStyle",
            "XlDVType",
            "XlDVAlertStyle",
            "XlFormatConditionOperator",
            "XlInsertShiftDirection",
            "XlDeleteShiftDirection",
            "XlFindLookIn",
            "XlLookAt",
            "XlSearchOrder",
            "XlSearchWithin",
            "XlSortOn",
            "XlThemeColor",
            "XlReferenceType",
            "XlReadingOrder",
            "XlPlatform",
            "XlWBATemplate",
            "XlRangeValueDataType",
            "XlBuiltInDialog",
            "XlColumnDataType",
            "XlCellInsertionMode",
            "XlApplicationInternational",
            "XlFormatFromRightOrBelow",
            "XlPivotFieldOrientation",
            "XlPivotTableSourceType",
            "XlPivotTableVersionList",
            "XlSummaryColumn",
            "XlTrendlineType",
            "Constants",
        ] {
            assert!(
                excel.enum_type_names.iter().any(|n| n == expected),
                "Excel enum_type_names missing {expected}"
            );
        }
        let office = resolver.resolve_descriptor_library("Office", &req("Office")).expect("Office typelib");
        let exported_office_names: Vec<_> = Descriptor::get()
            .enumerations("Office")
            .iter()
            .map(|enumeration| enumeration.name.clone())
            .collect();
        assert_eq!(office.enum_type_names, exported_office_names);
        for expected in [
            "MsoTriState",
            "MsoAutomationSecurity",
            "MsoAutoShapeType",
            "MsoShapeType",
            "MsoConnectorType",
            "MsoTextOrientation",
        ] {
            assert!(
                office.enum_type_names.iter().any(|n| n == expected),
                "Office enum_type_names missing {expected}"
            );
        }
        // Compile a VBA module using constant-only enums from both libraries.
        let src = "Public Function EnumCheck() As Long\n Dim a As XlCVError\n Dim b As XlLineStyle\n Dim c As MsoShapeType\n a = xlErrNA\n b = xlContinuous\n c = msoChart\n EnumCheck = a + b + c\nEnd Function\n";
        let loaded = crate::load_module("Enums", src, 10_000).expect("constant-only enums must compile");
        assert_eq!(
            loaded.call("EnumCheck", &[]).unwrap(),
            calc_func::value::CalcValue::number(2046.0)
        );
    }
}
