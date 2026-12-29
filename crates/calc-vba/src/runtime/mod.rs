//! DNA-owned value adapter and runtime composition. Ported from OxVba 325257ea
//! adapters/spreadsheet-compat/src/lib.rs; compiler, code and state stay in OxVba.
use calc_func::value::fold_workbook_name;
use calcvba_bundle::coreir::CoreConst;
use calcvba_oxir::OxTy;
use calcvba_runtime::{
    VarType, Variant,
    safe_array::{SafeArray, SafeArrayBound},
};
use calcvba_symbol::manifest as sym;
use std::{collections::BTreeMap, sync::Arc};
mod cache;
#[cfg(any(forms_code, all(feature = "browser-jit", target_arch = "wasm32")))]
mod forms_code;
#[cfg(all(feature = "browser-jit", target_arch = "wasm32"))]
pub use forms_code::set_forms_code_source;
mod outside_rules;
mod portable_declare;
pub(crate) use cache::neutral::adapter_error;
pub(crate) mod spreadsheet;
mod worksheet;
pub use cache::{CodeCache, OwnedSession};
pub use calcvba_host::{Backend, CacheStats};
pub(crate) use spreadsheet::{ContextError, Range, RangeInfo, SpreadsheetContext};

/// Spreadsheet values; array cells are row-major and contain scalar values.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Empty,
    /// An omitted positional argument, distinct from a blank cell.
    Missing,
    /// A live read-only reference in the host's sheet namespace.
    Range(Range),
    Number(f64),
    Text(String),
    Boolean(bool),
    /// VBA CVErr / Excel error code, e.g. 2042 for #N/A.
    Error(i32),
    Array {
        rows: u32,
        columns: u32,
        cells: Vec<Value>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub type_name: String,
    pub by_ref: bool,
    pub optional: bool,
    pub param_array: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub module: String,
    pub qualified_name: String,
    pub parameters: Vec<Parameter>,
    pub return_type: String,
    pub description: String,
    pub category_number: Option<u16>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("compile: {0}")]
    Compile(String),
    #[error("unknown public function: {0}")]
    UnknownFunction(String),
    #[error("expected {expected} arguments, received {received}")]
    ArgumentCount { expected: usize, received: usize },
    #[error("unsupported signature: {0}")]
    UnsupportedSignature(String),
    #[error("value conversion: {0}")]
    ValueConversion(String),
    #[error("spreadsheet host refused the call: {0}")]
    HostRefused(String),
    #[error("execution budget exhausted")]
    BudgetExceeded,
    #[error("JIT backend is not enabled in this build")]
    BackendUnavailable,
    #[error("backend: {0}")]
    Backend(String),
    #[error("backend does not support this module: {0}")]
    UnsupportedBackend(String),
    #[error("VBA error {number}: {description}")]
    Runtime {
        number: i32,
        description: String,
        vba_source: String,
    },
}

#[derive(Clone)]
pub struct Module {
    engine: calcvba_host::Module,
    functions: Vec<(Function, calcvba_host::Procedure)>,
    worksheet_refusals: Vec<worksheet::Refusal>,
    spreadsheet_objects: bool,
    event_project: bool,
    /// Saved workbook components without a registered document instance.
    detached_workbooks: Vec<String>,
    /// The modules as compiled, when the project was compiled for the debugger.
    debug_modules: Option<Vec<crate::debug::DebugModule>>,
    /// The files and policy the load was given.
    context: crate::LoadContext,
    /// The project refers to CalcForms, so its host has CalcForms' two objects.
    calcforms: bool,
}
impl Module {
    pub fn load_spreadsheet(
        context: &crate::LoadContext,
        module_name: &str,
        source: &str,
    ) -> Result<Self, Error> {
        Self::load_inner(context, module_name, source, true)
    }
    fn load_inner(
        context: &crate::LoadContext,
        module_name: &str,
        source: &str,
        spreadsheet_objects: bool,
    ) -> Result<Self, Error> {
        Self::load_modules(
            context,
            vec![sym::ModuleUnit {
                module_name: module_name.into(),
                module_kind: sym::ModuleKind::Procedural,
                attributes: sym::ModuleAttributes::named(module_name),
                source: source.into(),
            }],
            &crate::events::ProjectReferences::none(),
            spreadsheet_objects,
            false,
            // Excel calls a Private function of the workbook from a cell (dc-wti6).
            true,
            crate::events::DocumentEvents::None,
            false,
            None,
        )
    }
    pub(crate) fn load_event_project(
        context: &crate::LoadContext,
        modules: &[crate::events::ProjectModule],
        references: &crate::events::ProjectReferences,
        private_worksheet_lookup: bool,
        events: crate::events::DocumentEvents,
        debug: bool,
        backend: Backend,
    ) -> Result<Self, Error> {
        let calcforms = modules.iter().any(|module| module.kind == crate::events::ModuleKind::Form || module.name == crate::calcforms::LIFETIME_MODULE);
        let detached_workbooks = modules
            .iter()
            .filter(|module| module.kind == crate::events::ModuleKind::DetachedWorkbook)
            .map(|module| module.name.clone())
            .collect();
        let modules = modules
            .iter()
            .map(|module| {
                let host = match module.kind {
                    crate::events::ModuleKind::Standard
                    | crate::events::ModuleKind::Class
                    | crate::events::ModuleKind::Form
                    | crate::events::ModuleKind::DetachedWorksheet => None,
                    crate::events::ModuleKind::Worksheet => Some("Excel.Worksheet"),
                    crate::events::ModuleKind::Chart => Some("Excel.Chart"),
                    crate::events::ModuleKind::Workbook | crate::events::ModuleKind::DetachedWorkbook => {
                        Some("Excel.Workbook")
                    }
                };
                // A class with a default instance.
                let detached = matches!(
                    module.kind,
                    crate::events::ModuleKind::DetachedWorksheet | crate::events::ModuleKind::Form
                );
                let mut attributes = sym::ModuleAttributes::named(&module.name);
                attributes.host_document_type = host.map(str::to_owned);
                attributes.vb_predeclared_id = host.is_some() || detached;
                sym::ModuleUnit {
                    module_name: module.name.clone(),
                    module_kind: if module.kind == crate::events::ModuleKind::Class || detached {
                        sym::ModuleKind::Class
                    } else if host.is_some() {
                        sym::ModuleKind::Document
                    } else {
                        sym::ModuleKind::Procedural
                    },
                    attributes,
                    source: module.source.clone(),
                }
            })
            .collect();
        let mut loaded = Self::load_modules(
            context,
            modules,
            references,
            true,
            true,
            private_worksheet_lookup,
            events,
            debug,
            calcforms.then_some(backend),
        )?;
        loaded.detached_workbooks = detached_workbooks;
        Ok(loaded)
    }
    #[allow(clippy::too_many_arguments)]
    fn load_modules(
        context: &crate::LoadContext,
        mut modules: Vec<sym::ModuleUnit>,
        references: &crate::events::ProjectReferences,
        spreadsheet_objects: bool,
        events: bool,
        private_worksheet_lookup: bool,
        document_events: crate::events::DocumentEvents,
        debug: bool,
        forms_backend: Option<Backend>,
    ) -> Result<Self, Error> {
        let calcforms = forms_backend.is_some();
        // CalcForms' library comes compiled; only the debugger needs it with its source.
        let library = (calcforms && debug).then(calcforms_calcvba_adapter::office::library_project);
        // Excel's RefEdit is a library of its own beside it.
        let refedit = calcforms && modules.iter().any(|module| module.source.to_ascii_lowercase().contains("refedit"));
        if refedit {
            calcforms_calcvba_adapter::refedit::let_code_add(&mut modules);
        }
        let refedit_library = (refedit && debug).then(calcforms_calcvba_adapter::refedit::project);
        let automatic_events = document_events == crate::events::DocumentEvents::All;
        let _policy = crate::policy::compilation_scope(context, &references.compiler);
        let mut member_metadata = BTreeMap::new();
        if events {
            for module in &mut modules {
                if matches!(
                    module.module_kind,
                    sym::ModuleKind::Class | sym::ModuleKind::Document
                ) {
                    blank_class_export_header(&mut module.source);
                }
                let (source, metadata) = exported_source(&module.source);
                module.source = source;
                member_metadata.insert(fold_workbook_name(&module.module_name), metadata);
            }
        }
        // A class of a project that this one refers to is an object here.
        let own_types: std::collections::BTreeSet<_> = modules.iter().filter(|module| module.module_kind != sym::ModuleKind::Procedural)
            .map(|module| module.module_name.to_ascii_lowercase()).collect();
        // Its user-defined types are declared here again, because a record is made by the project that declares its type.
        let mut records = String::new();
        for project in &references.projects {
            let sources: Vec<_> = modules.iter().map(|module| module.source.as_str()).collect();
            let theirs = project.records(&sources);
            for module in &mut modules {
                module.source = project.with_objects(&module.source, &own_types, &theirs);
            }
            records.extend(theirs.into_iter().map(|(_, declared)| declared));
        }
        // Record the authored extent before adding host members and private worksheet entries.
        let authored_ends: Vec<usize> = modules.iter().map(|module| module.source.len()).collect();
        for module in &mut modules {
            references.append_worksheet_controls(module);
        }
        if references.shared {
            let standard: Vec<_> = modules.iter().filter(|module| module.module_kind == sym::ModuleKind::Procedural).collect();
            let sources: Vec<_> = standard.iter().map(|module| module.source.as_str()).collect();
            let entries: Vec<_> = sources.iter().map(|source| crate::shared_projects::with_entries(source, &sources)).collect();
            let standard = modules.iter_mut().filter(|module| module.module_kind == sym::ModuleKind::Procedural);
            for (module, entries) in standard.zip(entries).filter(|(module, _)| module.module_name != crate::stand_in::MODULE) {
                module.source.push('\n');
                module.source.push_str(&entries);
            }
        }
        if !records.is_empty() {
            modules.push(sym::ModuleUnit {
                module_name: crate::shared_projects::RECORDS.into(),
                module_kind: sym::ModuleKind::Procedural,
                attributes: sym::ModuleAttributes::named(crate::shared_projects::RECORDS),
                source: records,
            });
        }
        let procedural: std::collections::HashSet<_> = modules
            .iter()
            .filter(|m| m.module_kind == sym::ModuleKind::Procedural)
            .map(|m| m.module_name.to_ascii_lowercase())
            .collect();
        let uses_dnacalc_objects = modules
            .iter()
            .any(|m| m.source.to_ascii_lowercase().contains("dnacalcobjects"));
        let mut manifest = sym::SymbolProjectManifest {
            project_name: "VBAProject".into(),
            project_kind: sym::ProjectKind::Library,
            modules,
            references: if spreadsheet_objects {
                let mut refs = vec![
                    sym::ProjectReference::TypeLibrary {
                        // VBA resolves unqualified types in reference order. DNA Calc supplies
                        // Excel and Office from its committed object-model descriptor (dc-piw0.5);
                        // the numeric-only benchmark interface stays available as DnaCalcObjects.Range.
                        name: "Excel".into(),
                        guid: Some(format!("{{{}}}", crate::office::EXCEL_LIBRARY)),
                        version_major: None,
                        version_minor: None,
                        lcid: None,
                        import_lib: None,
                    },
                    sym::ProjectReference::TypeLibrary {
                        name: "Office".into(),
                        guid: Some(format!("{{{}}}", crate::office::OFFICE_LIBRARY)),
                        version_major: None,
                        version_minor: None,
                        lcid: None,
                        import_lib: None,
                    },
                ];
                // CalcForms stands in the place of the MSForms type library.
                if calcforms {
                    refs.push(calcforms_calcvba_adapter::office::library_reference());
                }
                if refedit {
                    refs.push(calcforms_calcvba_adapter::refedit::reference());
                }
                // After it, for the DataObject, which is no control.
                if references.msforms || calcforms {
                    refs.push(sym::ProjectReference::TypeLibrary {
                        name: "MSForms".into(),
                        guid: Some(format!("{{{}}}", crate::office::MSFORMS_LIBRARY)),
                        version_major: None,
                        version_minor: None,
                        lcid: None,
                        import_lib: calcforms.then(|| crate::descriptor::DATA_OBJECT_ONLY.into()),
                    });
                }
                if uses_dnacalc_objects {
                    refs.push(sym::ProjectReference::TypeLibrary {
                        name: "DnaCalcObjects".into(),
                        guid: None,
                        version_major: None,
                        version_minor: None,
                        lcid: None,
                        import_lib: None,
                    });
                }
                refs.into_iter()
                    .chain(
                        references
                            .compiler
                            .iter()
                            .filter(|r| !is_descriptor_reference(r) && !(refedit && is_refedit(r)))
                            .cloned(),
                    )
                    .collect()
            } else {
                references.compiler.clone()
            },
            reference_projects: match &library {
                Some(library) => std::iter::once(library).chain(&refedit_library)
                    .map(calcforms_calcvba_adapter::office::library_as_reference).collect(),
                None if calcforms => std::iter::once(calcforms_calcvba_adapter::office::library_declarations())
                    .chain(refedit.then(calcforms_calcvba_adapter::refedit::declarations)).collect(),
                None => vec![],
            },
            conditional_constants: Default::default(),
            conditional_compilation_target: Default::default(),
            codepage: None,
        };
        let excel: Vec<_> = manifest.references.iter().filter(|own| is_descriptor_reference(own)).cloned().collect();
        let shared: Vec<_> = references.projects.iter().map(|project| project.stand_in(excel.clone())).collect();
        for (project, stand_in) in references.projects.iter().zip(&shared) {
            manifest.references.push(project.reference());
            manifest.reference_projects.push(calcforms_calcvba_adapter::office::library_as_reference(stand_in));
        }
        let descriptor_resolver = crate::descriptor::DescriptorTypeLibResolver {
            has_workbook: events,
            events: document_events,
        };
        let own: &dyn calcvba_symbol::TypeLibResolver = if spreadsheet_objects {
            &descriptor_resolver
        } else {
            &calcvba_symbol::CatalogTypeLibResolver
        };
        // CalcVBA keeps `PolicyMode::Safe` for DNA Calc's Guarded until the post-vx1 rename (dc-8ovd).
        let guarded = context.policy() == Some(crate::policy::PolicyMode::Safe);
        let chained = crate::descriptor::WithReferences {
            own,
            types_only: &references.types_only,
            libraries: &references.libraries,
            guarded,
        };
        let resolver: &dyn calcvba_symbol::TypeLibResolver = &chained;
        if events {
            validate_project_modules(&manifest, resolver, automatic_events)?;
        }
        // A project under the debugger compiles with a source map and runs on VM3 (dc-jz14k.16).
        let compile = |manifest: &sym::SymbolProjectManifest| {
            let mode = calcvba_host::portability::Mode::WindowsFaithful;
            if debug {
                // The session compiles watches and Immediate lines against the same libraries.
                let references = crate::descriptor::OwnedReferences {
                    own: spreadsheet_objects.then_some(crate::descriptor::DescriptorTypeLibResolver {
                        has_workbook: events,
                        events: document_events,
                    }),
                    types_only: references.types_only.clone(),
                    libraries: references.libraries.clone(),
                    guarded,
                };
                let references = std::sync::Arc::new(references);
                let closure: Vec<_> = library.iter().chain(&refedit_library).chain(&shared).chain([manifest]).cloned().collect();
                match closure.len() {
                    1 => calcvba_host::Module::load_project_for_debugging(manifest, references, mode),
                    _ => calcvba_host::Module::load_project_graph_for_debugging(&closure, references, mode),
                }
            } else if calcforms || !shared.is_empty() {
                let mut images = Vec::new();
                for project in &shared {
                    let compiled = calcvba_host::Module::load_project_with_portability(project, resolver, mode).map_err(engine_error)?;
                    images.push(compiled.to_image().map_err(engine_error)?);
                }
                let compiled: Vec<&[u8]> = calcforms.then(calcforms_calcvba_adapter::office::library_image).into_iter()
                    .chain(refedit.then(calcforms_calcvba_adapter::refedit::image))
                    .chain(images.iter().map(Vec::as_slice)).collect();
                let load = || {
                    calcvba_host::Module::load_project_with_compiled_references(
                        manifest,
                        &compiled,
                        resolver,
                        mode,
                    )
                };
                #[cfg(any(forms_code, all(feature = "browser-jit", target_arch = "wasm32")))]
                if forms_backend == Some(Backend::Jit) {
                    return forms_code::attach(load).map_err(engine_error);
                }
                load()
            } else {
                calcvba_host::Module::load_project_with_portability(manifest, resolver, mode)
            }
            .map_err(engine_error)
        };
        let mut engine = compile(&manifest)?;
        let entries = if private_worksheet_lookup {
            let entries = worksheet::private_entries(&mut manifest, &engine)?;
            if !entries.bridges.is_empty() {
                engine = compile(&manifest)?;
            }
            entries
        } else {
            Default::default()
        };
        if events && automatic_events {
            let descriptor = calc_object_model::Descriptor::get();
            for route in engine.event_routes() {
                let Some(native) = &route.native else { continue };
                // MSForms event sources need a live form or control, including labels
                // declared WithEvents. Opening the workbook attaches neither.
                let form_event = native.connection_point_iid.as_deref()
                    .and_then(calc_object_model::Guid::parse)
                    .and_then(|iid| descriptor.by_guid(&iid))
                    .is_some_and(|id| descriptor.library(id).name.eq_ignore_ascii_case("MSForms"));
                if form_event {
                    continue;
                }
                if native.parameter_types.iter().any(|ty| {
                    !matches!(ty, calcvba_com::TypeLibParamType::Boolean
                        | calcvba_com::TypeLibParamType::Object
                        | calcvba_com::TypeLibParamType::Long
                        | calcvba_com::TypeLibParamType::ByRefBoolean)
                }) {
                    return Err(Error::UnsupportedSignature(format!(
                        "automatic {} needs an event argument carrier unavailable in this runtime (dc-hsa5.12)",
                        native.name
                    )));
                }
            }
        }
        let functions: Vec<_> = engine
            .procedures()
            .filter(|p| {
                p.visibility == calcvba_host::Visibility::Public
                    && p.kind == calcvba_host::ProcedureKind::Function
                    && procedural.contains(&p.module.to_ascii_lowercase())
            })
            .map(|p| {
                let original = entries
                    .bridges
                    .get(&(p.module.clone(), p.name.clone()))
                    .unwrap_or(p);
                let mut entry = p.clone();
                // Calls supply every owning argument. Keep the original defaults
                // and optional markers in the adapter's metadata, while binding
                // the generated procedure's real session-owned handle.
                entry.parameters = original.parameters.clone();
                entry.return_type = original.return_type.clone();
                let metadata = member_metadata
                    .get(&fold_workbook_name(&original.module))
                    .and_then(|members| members.get(&fold_workbook_name(&original.name)));
                (
                    Function {
                        name: original.name.clone(),
                        module: original.module.clone(),
                        qualified_name: format!("{}.{}", original.module, original.name),
                        parameters: original
                            .parameters
                            .iter()
                            .map(|p| Parameter {
                                name: p.name.clone(),
                                type_name: type_name(&p.ty),
                                by_ref: p.by_ref,
                                optional: p.optional,
                                param_array: p.param_array,
                            })
                            .collect(),
                        return_type: original
                            .return_type
                            .as_ref()
                            .map(type_name)
                            .unwrap_or_default(),
                        description: metadata.map_or_else(String::new, |m| m.description.clone()),
                        category_number: metadata.and_then(|m| m.category_number),
                    },
                    entry,
                )
            })
            .collect();
        // Every public function of a document project is published. One whose signature or body
        // the owning typed route cannot carry runs on the dynamic runtime, as an add-in's or a
        // module's worksheet function does (OwnedSession::dynamic, dc-hsa5.12).
        let debug_modules = debug.then(|| {
            manifest
                .modules
                .iter()
                .zip(&authored_ends)
                .map(|(module, &own)| crate::debug::DebugModule {
                    name: module.module_name.clone(),
                    text: module.source.clone(),
                    generated: module.source[own..].to_owned(),
                })
                .collect()
        });
        Ok(Self {
            engine,
            functions,
            worksheet_refusals: entries.refusals,
            spreadsheet_objects,
            event_project: events && automatic_events,
            detached_workbooks: Vec::new(),
            debug_modules,
            context: context.clone(),
            calcforms,
        })
    }
    pub fn predicted_capabilities(&self) -> calcvba_lib::Prediction {
        self.engine.predicted_capabilities()
    }
    pub fn functions(&self) -> impl ExactSizeIterator<Item = &Function> {
        self.functions.iter().map(|(function, _)| function)
    }
    pub(crate) fn worksheet_refusals(&self) -> impl Iterator<Item = (&str, &str, &'static str)> {
        self.worksheet_refusals.iter().map(|entry| {
            (
                entry.name.as_str(),
                entry.qualified_name.as_str(),
                entry.reason,
            )
        })
    }
}

fn is_descriptor_reference(reference: &sym::ProjectReference) -> bool {
    match reference {
        sym::ProjectReference::TypeLibrary { name, guid, .. } => {
            name.eq_ignore_ascii_case("Excel")
                || name.eq_ignore_ascii_case("Office")
                || name.eq_ignore_ascii_case("MSForms")
                || guid.as_deref().is_some_and(|g| {
                    let upper = g.to_ascii_uppercase();
                    upper.contains(crate::office::EXCEL_LIBRARY)
                        || upper.contains(crate::office::OFFICE_LIBRARY)
                        || upper.contains(crate::office::MSFORMS_LIBRARY)
                })
        }
        _ => false,
    }
}

/// The library of Excel's RefEdit control.
fn is_refedit(reference: &sym::ProjectReference) -> bool {
    matches!(reference, sym::ProjectReference::TypeLibrary { name, guid, .. } if name.eq_ignore_ascii_case("RefEdit")
        || guid.as_deref().is_some_and(|guid| guid.to_ascii_uppercase().contains("00024517-0000-0000-C000-000000000046")))
}

fn validate_project_modules(
    manifest: &sym::SymbolProjectManifest,
    resolver: &dyn calcvba_symbol::TypeLibResolver,
    automatic_events: bool,
) -> Result<(), Error> {
    use calcvba_symbol::model::SymbolKind;
    // This pass checks names only. The compile reports the project's errors, one in a procedure's
    // body when that procedure is called (dc-711ye), so they do not stop it.
    let (env, errors) = calcvba_symbol::build_resolution_environment_located(manifest, resolver, true);
    let Some(env) = env else {
        let error = errors.last().map(|located| located.error.to_string()).unwrap_or_default();
        return Err(Error::Compile(error));
    };
    let compiled = env.modules().collect::<Vec<_>>();
    if compiled.len() != manifest.modules.len() {
        return Err(Error::UnsupportedSignature(
            "project module inventory changed its directory identity (dc-snz)".into(),
        ));
    }
    // The compiler preserves active manifest order and honors exported VB_Name.
    // Compare each source unit, so even a permutation of existing names refuses.
    for (module, unit) in compiled.into_iter().zip(&manifest.modules) {
        // ubs:ignore[rust.security.constant-time-compare] These are public source module kinds and names, not secrets.
        if module.module_kind != unit.module_kind
            || calcvba_symbol::model::fold_identifier(&unit.module_name)
                != calcvba_symbol::model::fold_identifier(module.module_name)
        {
            return Err(Error::UnsupportedSignature(format!(
                "project module {} changed its directory identity (dc-snz)",
                unit.module_name
            )));
        }
        // ubs:ignore[rust.security.constant-time-compare] A public module-kind discriminator controls event validation.
        if !automatic_events || module.module_kind != sym::ModuleKind::Document {
            continue;
        }
        let source = unit
            .attributes
            .host_document_type
            .as_deref()
            .ok_or_else(|| {
                Error::UnsupportedSignature("document host type is unavailable (dc-hsa5.12)".into())
            })?;
        let prefix = format!("{}_", source.rsplit('.').next().expect("host type name"));
        for id in env
            .symbols
            .symbols_in_scope(module.module_scope)
            .map_err(|error| Error::Compile(error.to_string()))?
        {
            let symbol = env.symbols.symbol(id).expect("declared symbol");
            if !matches!(symbol.kind, SymbolKind::Procedure | SymbolKind::Function) {
                continue;
            }
            let name = &env
                .symbols
                .name(symbol.name)
                .expect("declared name")
                .first_spelling;
            if name.len() >= prefix.len()
                && name.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
                && crate::descriptor::is_undelivered_document_event(source, &name[prefix.len()..])
            {
                return Err(Error::UnsupportedSignature(format!(
                    "document procedure {name} handles an Excel event that is not raised here (dc-hsa5.12)"
                )));
            }
        }
    }
    Ok(())
}
#[derive(Default)]
struct MemberMetadata {
    description: String,
    category_number: Option<u16>,
}

/// Blank the VBE class export header while preserving source offsets and line endings.
fn blank_class_export_header(source: &mut String) {
    let mut lines = source.split_inclusive('\n');
    let (Some(version), Some(begin)) = (lines.next(), lines.next()) else {
        return;
    };
    if !version
        .trim_start_matches('\u{feff}')
        .trim()
        .eq_ignore_ascii_case("VERSION 1.0 CLASS")
        || !begin.trim().eq_ignore_ascii_case("BEGIN")
    {
        return;
    }
    let mut end = version.len() + begin.len();
    for line in lines {
        end += line.len();
        let property = line.split('\'').next().unwrap_or_default().trim();
        if property.eq_ignore_ascii_case("END") {
            let padding: String = source[..end]
                .bytes()
                .map(|byte| match byte {
                    b'\r' => '\r',
                    b'\n' => '\n',
                    _ => ' ',
                })
                .collect();
            source.replace_range(..end, &padding);
            return;
        }
        if !property.is_empty()
            && !property.split_once('=').is_some_and(|(name, value)| {
                let name = name.trim();
                !name.is_empty()
                    && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                    && value.trim().parse::<i32>().is_ok()
            })
        {
            return;
        }
    }
}

/// One statement of a module's source, with its newline.
struct SourceStatement<'s> {
    text: String,
    /// Whether its first significant token is `Attribute`.
    attribute: bool,
    /// For one of the descriptive member attributes Excel exports inside a procedure
    /// (`Attribute F.VB_Description = "…"`, `Attribute F.VB_ProcData.VB_Invoke_Func = "…"`),
    /// complete and parsed: the member, the value's literal, and whether it is the description.
    metadata: Option<(&'s str, &'s str, bool)>,
}

fn source_statements(source: &str) -> Vec<SourceStatement<'_>> {
    use calcvba_syntax::{SyntaxKind as K, lexer::tokenize};
    let tokens = tokenize(source);
    let mut statements = Vec::new();
    let mut start = 0;
    for end in (0..tokens.len())
        .filter(|&i| tokens[i].0 == K::Newline)
        .map(|i| i + 1)
        .chain(std::iter::once(tokens.len()))
    {
        let statement = &tokens[start..end];
        start = end;
        let significant = statement
            .iter()
            .filter(|(kind, _)| {
                !matches!(
                    kind,
                    K::Whitespace | K::Comment | K::Newline | K::LineContinuation,
                )
            })
            .collect::<Vec<_>>();
        let description =
            significant.len() == 6 && significant[3].1.eq_ignore_ascii_case("VB_Description");
        let invoke = significant.len() == 8
            && significant[3].1.eq_ignore_ascii_case("VB_ProcData")
            && significant[4].0 == K::Dot
            && significant[5].1.eq_ignore_ascii_case("VB_Invoke_Func");
        let metadata = (description || invoke)
            && significant[0].0 == K::KwAttribute
            && significant[1].0 == K::Ident
            && significant[2].0 == K::Dot
            && significant[significant.len() - 2].0 == K::Eq
            && significant[significant.len() - 1].0 == K::StringLiteral
            // The frontend's lossless lexer also labels an unterminated string
            // StringLiteral. After the opening quote, escaped quotes occur in
            // pairs and only an odd final run includes a closing delimiter.
            && significant[significant.len() - 1].1.strip_prefix('"').is_some_and(|body| {
                body.bytes().rev().take_while(|byte| *byte == b'"').count() % 2 == 1
            });
        let text: String = statement.iter().map(|(_, text)| *text).collect();
        let metadata = (metadata && calcvba_syntax::parse(&text).errors().is_empty()).then(|| {
            let literal = significant.last().expect("parsed attribute value").1;
            (significant[1].1, literal, description)
        });
        statements.push(SourceStatement {
            attribute: significant
                .first()
                .is_some_and(|(kind, _)| *kind == K::KwAttribute),
            text,
            metadata,
        });
    }
    statements
}

/// The text with every character but its line breaks made a space.
fn blanked(text: &str) -> String {
    text.chars()
        .map(|ch| if matches!(ch, '\r' | '\n') { ch } else { ' ' })
        .collect()
}

/// Excel exports these descriptive member attributes inside the procedure. The
/// pinned frontend accepts them at module level. Relocate only complete, parsed
/// metadata statements and retain their values for the matching compiler-discovered member.
fn exported_source(source: &str) -> (String, BTreeMap<String, MemberMetadata>) {
    let mut body = String::with_capacity(source.len());
    let mut attributes = String::new();
    let mut members = BTreeMap::<String, MemberMetadata>::new();
    for statement in source_statements(source) {
        let Some((member, literal, description)) = statement.metadata else {
            body.push_str(&statement.text);
            continue;
        };
        let value = &literal[1..literal.len() - 1];
        let member = members.entry(fold_workbook_name(member)).or_default();
        if description {
            member.description = value.replace("\"\"", "\"");
        } else if let Some((_, number)) = value.rsplit_once("\\n") {
            member.category_number = number.parse().ok();
        }
        attributes.push_str(&statement.text);
        attributes.push('\n');
        body.push_str(&blanked(&statement.text));
    }
    if !attributes.is_empty() {
        body.push('\n');
        body.push_str(&attributes);
    }
    (body, members)
}

/// Whether the statement declares the procedure `member` (`Sub`, `Function` or `Property`).
fn declares(statement: &str, member: &str) -> bool {
    use calcvba_syntax::{SyntaxKind as K, lexer::tokenize};
    let tokens = tokenize(statement);
    let mut significant = tokens
        .iter()
        .filter(|(kind, _)| {
            !matches!(
                kind,
                K::Whitespace | K::Comment | K::Newline | K::LineContinuation
            )
        })
        .skip_while(|(kind, _)| {
            matches!(kind, K::KwPublic | K::KwPrivate | K::KwFriend | K::KwStatic)
        });
    let name = match significant.next() {
        Some((K::KwSub | K::KwFunction, _)) => significant.next(),
        Some((K::KwProperty, _)) => significant.nth(1),
        _ => None,
    };
    name.is_some_and(|(_, name)| fold_workbook_name(name) == fold_workbook_name(member))
}

/// [`module_code`] of a module's exported file, whose `Attribute` lines stand in their procedures.
pub(crate) fn file_code(text: &str) -> String {
    module_code(&exported_source(text).0)
}

/// The code of a module as the VBE shows it, from the text the project compiled for it
/// ([`exported_source`]'s, which the debugger shows and edits): without its `Attribute`
/// statements, the lines that declare a form's or a sheet's controls, the blank stand-ins the
/// procedure attributes left after their procedure's declaration, and the empty lines around those
/// attributes at the end. What follows them other than those empty lines (an edit typed after them)
/// stays.
pub(crate) fn module_code(text: &str) -> String {
    let statements = source_statements(text);
    let first = statements
        .iter()
        .position(|statement| statement.metadata.is_some())
        .unwrap_or(statements.len());
    // exported_source puts one empty line before the attributes it moved.
    let body = if first < statements.len() && first > 0 && statements[first - 1].text == "\n" {
        first - 1
    } else {
        first
    };
    let mut code: Vec<(&str, bool)> = statements[..body]
        .iter()
        .filter(|statement| !statement.text.trim_end().ends_with(crate::calcforms::DECLARED_LINE))
        .map(|statement| (statement.text.as_str(), statement.attribute))
        .collect();
    for moved in &statements[first..] {
        let Some((member, ..)) = moved.metadata else {
            continue;
        };
        // A procedure's attributes stood right after its declaration, and one for a member the
        // module does not declare among the module's own attributes at its head: each stand-in
        // after the ones before it, which are taken out first.
        let stand_in = blanked(&moved.text);
        if let Some(at) = (1..code.len()).find(|&at| {
            let ((before, attribute), (text, _)) = (code[at - 1], code[at]);
            text == stand_in && (attribute || declares(before, member))
        }) {
            code.remove(at);
        }
    }
    let mut code: String = code
        .into_iter()
        .filter(|(_, attribute)| !attribute)
        .map(|(text, _)| text)
        .collect();
    code.extend(
        statements[first..]
            .iter()
            .filter(|statement| !statement.attribute && statement.text != "\n")
            .map(|statement| statement.text.as_str()),
    );
    code
}

#[cfg(test)]
mod exported_tests {
    use super::{exported_source, module_code};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn module_code_is_the_exported_source_without_its_attribute_lines() {
        let crlf = "Attribute VB_Name = \"Module1\"\r\nPublic Function F() As Long\r\nAttribute F.VB_Description = \"text\"\r\nAttribute F.VB_ProcData.VB_Invoke_Func = \" \\n14\"\r\n    F = 7\r\nEnd Function\r\n\r\nSub G()\r\nAttribute G.VB_Description = \"g\"\r\n    \r\nEnd Sub\r\n\r\n";
        let lf = crlf.replace("\r\n", "\n");
        for source in [
            crlf,
            lf.as_str(),
            "Function F()\n    F = 1\nEnd Function\n",
            "Attribute VB_Name = \"M\"\nFunction F()\nEnd Function\n",
            // A blank line as wide as an attribute elsewhere stays.
            format!(
                "Sub A()\n{}\nEnd Sub\nFunction F()\nAttribute F.VB_Description = \"x\"\nEnd Function\n",
                " ".repeat("Attribute F.VB_Description = \"x\"".len())
            )
            .as_str(),
            "Public Property Get P() As Long\nAttribute P.VB_Description = \"p\"\nEnd Property\n",
            // Attributes of a member the module does not declare, among the module's own.
            "Attribute VB_Name = \"M\"\r\nAttribute Gone.VB_Description = \"g\"\r\nAttribute Gone.VB_ProcData.VB_Invoke_Func = \" \\n14\"\r\nFunction F()\r\nAttribute F.VB_Description = \"f\"\r\nEnd Function\r\n",
        ] {
            let code: String = source
                .split_inclusive('\n')
                .filter(|line| !line.starts_with("Attribute "))
                .collect();
            let (compiled, _) = exported_source(source);
            assert_eq!(module_code(&compiled), code, "{source:?}");
            assert_eq!(super::file_code(source), code, "{source:?}");
        }
        // An edit typed after the moved attributes stays.
        let (compiled, _) = exported_source(crlf);
        assert_eq!(
            module_code(&format!("{compiled}Sub H()\r\nEnd Sub\r\n")),
            format!("{}Sub H()\r\nEnd Sub\r\n", module_code(&compiled))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn exported_metadata_never_removes_executable_or_unknown_source() {
        for source in [
            "' Attribute F.VB_Description = \"comment\"\n",
            "F = \"Attribute F.VB_Description = x\"\n",
            "Attribute F.VB_Unknown = \"unknown\"\n",
            "Attribute F.VB_Description = \"bad\" : F = 99\n",
            "F = 1 + _\nAttribute F.VB_Description = \"continued\"\n",
            "Attribute F.VB_Description = \"unterminated\n",
            "Attribute F.VB_Description = \"unterminated\"\"\n",
        ] {
            let (adjusted, metadata) = exported_source(source);
            assert_eq!(adjusted, source);
            assert!(metadata.is_empty());
        }
        let source = "Public Function F() As Long\r\nAttribute F.VB_Description = \"text\"\r\n F = 7\r\nEnd Function\r\n";
        let (adjusted, metadata) = exported_source(source);
        assert!(adjusted.contains(" F = 7\r\nEnd Function\r\n"));
        assert!(adjusted.ends_with("Attribute F.VB_Description = \"text\"\r\n\n"));
        assert_eq!(
            metadata[&calc_func::value::fold_workbook_name("F")].description,
            "text"
        );
    }
}

fn bind_functions(
    functions: &[(Function, calcvba_host::Procedure)],
    mut bind: impl FnMut(
        &calcvba_host::Procedure,
    ) -> Result<calcvba_host::BoundProcedure, calcvba_host::Error>,
) -> Result<Vec<calcvba_host::BoundProcedure>, Error> {
    functions
        .iter()
        .map(|(_, p)| bind(p).map_err(engine_error))
        .collect()
}
fn call_function(
    functions: &[(Function, calcvba_host::Procedure)],
    spreadsheet: Option<&spreadsheet::SpreadsheetHost>,
    index: usize,
    args: &[Value],
    call: impl FnOnce(Vec<Variant>, Option<Vec<Variant>>) -> Result<Variant, Error>,
) -> Result<Value, Error> {
    let (metadata, procedure) = functions
        .get(index)
        .ok_or_else(|| Error::UnknownFunction(index.to_string()))?;
    let variadic = metadata.parameters.last().is_some_and(|p| p.param_array);
    let fixed = procedure.parameters.len() - usize::from(variadic);
    if (!variadic && args.len() > fixed)
        || metadata
            .parameters
            .iter()
            .take(fixed)
            .enumerate()
            .any(|(i, p)| !p.optional && args.get(i).is_none_or(|a| matches!(a, Value::Missing)))
    {
        return Err(Error::ArgumentCount {
            expected: fixed,
            received: args.len(),
        });
    }
    let argument = |value: &Value| match value {
        Value::Range(range) => spreadsheet
            .ok_or_else(|| {
                Error::UnsupportedSignature("Range requires spreadsheet host objects".into())
            })?
            .range_variant(*range),
        value => argument_variant(value),
    };
    let mut values = Vec::with_capacity(procedure.parameters.len());
    for (i, parameter) in procedure.parameters.iter().take(fixed).enumerate() {
        let value = match args.get(i) {
            Some(Value::Range(range))
                if !matches!(parameter.ty, OxTy::Variant | OxTy::Object(_)) =>
            {
                to_variant(
                    &spreadsheet
                        .ok_or_else(|| {
                            Error::UnsupportedSignature(
                                "Range requires spreadsheet host objects".into(),
                            )
                        })?
                        .read_argument_range(*range)?,
                )?
            }
            Some(value) if !matches!(value, Value::Missing) => argument(value)?,
            _ => match &parameter.default {
                Some(value) => default_variant(value),
                None if parameter.ty == OxTy::Variant => Variant::from_error_code(-2147352572),
                None if matches!(parameter.ty, OxTy::Object(_)) => Variant::nothing(),
                None => Variant::empty(),
            },
        };
        match coerce_argument(value, &parameter.ty) {
            // A number that does not fit the parameter's type is Excel's #NUM! (measured: a Long
            // parameter given 3000000000, simple-udf-cases.json); the body's own overflow stays
            // error 6, #VALUE!.
            Err(error) if is_overflow(&error) => return Ok(Value::Error(2036)),
            converted => values.push(converted?),
        }
    }
    let tail = variadic
        .then(|| {
            args.iter()
                .skip(fixed)
                .map(argument)
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;
    let result = call(values, tail)?;
    match spreadsheet {
        Some(host) => host.result(&result),
        None => from_variant(&result, false),
    }
}
fn engine_error(error: calcvba_host::Error) -> Error {
    match error {
        calcvba_host::Error::Compile(s) => Error::Compile(s),
        calcvba_host::Error::UnsupportedSignature(s) => Error::UnsupportedSignature(s),
        calcvba_host::Error::BudgetExceeded => Error::BudgetExceeded,
        calcvba_host::Error::BackendUnavailable => Error::BackendUnavailable,
        calcvba_host::Error::UnsupportedBackend(reason) => Error::UnsupportedBackend(reason),
        calcvba_host::Error::Runtime {
            number,
            description,
            vba_source,
        } => Error::Runtime {
            number,
            description,
            vba_source,
        },
        other => Error::Backend(other.to_string()),
    }
}

pub(crate) fn coerce_argument(value: Variant, ty: &OxTy) -> Result<Variant, Error> {
    use calcvba_bundle::NumericCoerceTarget as Target;
    let target = match ty {
        OxTy::Variant => return Ok(value),
        OxTy::Object(_) if value.vtype() == VarType::Object => return Ok(value),
        // A number or a text where the procedure wants an object, as in =Total(3): the cell shows #VALUE!.
        OxTy::Object(_) => {
            return Err(Error::Runtime { number: 13, description: "Type mismatch".into(), vba_source: String::new() });
        }
        OxTy::Array(element, _)
            if **element == OxTy::Variant && value.vtype() == VarType::ArrayVariant =>
        {
            return Ok(value);
        }
        OxTy::Str => return calcvba_eval::arith::coerce_string(&value).map_err(argument_error),
        OxTy::Bool => Target::Boolean,
        OxTy::Byte => Target::Byte,
        OxTy::Integer => Target::Integer,
        OxTy::Long => Target::Long,
        OxTy::LongLong => Target::LongLong,
        OxTy::Single => Target::Single,
        OxTy::Double => Target::Double,
        OxTy::Currency => Target::Currency,
        OxTy::Date => Target::Date,
        other => {
            return Err(Error::UnsupportedSignature(format!(
                "parameter type {other:?}"
            )));
        }
    };
    calcvba_eval::arith::coerce_numeric(&value, target).map_err(argument_error)
}

/// VBA's Overflow (error 6), raised by an argument's conversion to its parameter's type.
pub(crate) fn is_overflow(error: &Error) -> bool {
    matches!(error, Error::Runtime { number: 6, .. })
}

/// A worksheet value given to a VBA function's argument. A one-row array arrives as a
/// one-dimensional array (1 To n), as Excel passes `{1,2,3}`; any other array as
/// (1 To rows, 1 To columns) (measured, simple-udf-cases.json `SimpleDims`).
pub(crate) fn argument_variant(value: &Value) -> Result<Variant, Error> {
    if let Value::Array {
        rows: 1,
        columns,
        cells,
    } = value
        && *columns > 0
        && cells.len() == *columns as usize
        && !cells.iter().any(|cell| matches!(cell, Value::Array { .. }))
    {
        let values = cells
            .iter()
            .map(to_variant)
            .collect::<Result<Vec<_>, _>>()?;
        let array = SafeArray::from_shape_and_variants(
            vec![SafeArrayBound {
                count: *columns,
                lower: 1,
            }],
            values,
        )
        .map_err(Error::ValueConversion)?;
        return Ok(Variant::from_safearray(array));
    }
    to_variant(value)
}

fn argument_error(error: calcvba_eval::arith::ArithError) -> Error {
    Error::Runtime {
        number: error.code,
        description: error.message,
        vba_source: "VBAProject".into(),
    }
}

fn type_name(ty: &OxTy) -> String {
    match ty {
        OxTy::Bool => "Boolean",
        OxTy::Byte => "Byte",
        OxTy::Integer => "Integer",
        OxTy::Long => "Long",
        OxTy::LongLong => "LongLong",
        OxTy::Single => "Single",
        OxTy::Double => "Double",
        OxTy::Currency => "Currency",
        OxTy::Date => "Date",
        OxTy::Str => "String",
        OxTy::Variant => "Variant",
        OxTy::Object(_) => "Object",
        OxTy::Array(element, _) => return format!("{}()", type_name(element)),
        other => return format!("Unsupported({other:?})"),
    }
    .into()
}

pub(crate) fn to_variant(value: &Value) -> Result<Variant, Error> {
    Ok(match value {
        Value::Range(_) => {
            return Err(Error::ValueConversion(
                "Range requires a live spreadsheet invocation".into(),
            ));
        }
        Value::Empty => Variant::empty(),
        Value::Missing => Variant::from_error_code(-2147352572),
        Value::Number(value) => {
            if !value.is_finite() {
                return Err(Error::ValueConversion(
                    "spreadsheet numbers must be finite".into(),
                ));
            }
            Variant::from_f64(*value)
        }
        Value::Text(value) => Variant::from_string(value.as_str()),
        Value::Boolean(value) => Variant::from_bool(*value),
        Value::Error(code) => Variant::from_error_code(*code),
        Value::Array {
            rows,
            columns,
            cells,
        } => {
            let count = (*rows as usize).checked_mul(*columns as usize);
            if *rows == 0
                || *columns == 0
                || count != Some(cells.len())
                || cells.iter().any(|cell| matches!(cell, Value::Array { .. }))
            {
                return Err(Error::ValueConversion(
                    "array must be a nonempty rectangle of scalar cells".into(),
                ));
            }
            // VBA stores the first dimension fastest: column by column.
            let (row_count, column_count) = (*rows as usize, *columns as usize);
            let values = (0..column_count)
                .flat_map(|c| (0..row_count).map(move |r| r * column_count + c))
                .map(|index| to_variant(&cells[index]))
                .collect::<Result<Vec<_>, _>>()?;
            let array = SafeArray::from_shape_and_variants(
                vec![
                    SafeArrayBound {
                        count: *rows,
                        lower: 1,
                    },
                    SafeArrayBound {
                        count: *columns,
                        lower: 1,
                    },
                ],
                values,
            )
            .map_err(Error::ValueConversion)?;
            Variant::from_safearray(array)
        }
    })
}

pub(crate) fn from_variant(value: &Variant, inside_array: bool) -> Result<Value, Error> {
    Ok(match value.vtype() {
        VarType::Empty => Value::Empty,
        VarType::Boolean => Value::Boolean(value.as_bool().expect("Boolean carrier")),
        VarType::Error => Value::Error(value.as_error_code().expect("Error carrier")),
        VarType::String => {
            let text = value.as_bstr().expect("String carrier");
            if !text.byte_len().is_multiple_of(2) {
                return Err(Error::ValueConversion(
                    "result text has an odd BSTR byte length".into(),
                ));
            }
            Value::Text(
                String::from_utf16(&text.to_utf16_units()).map_err(|_| {
                    Error::ValueConversion("result text is not valid UTF-16".into())
                })?,
            )
        }
        VarType::ArrayVariant if !inside_array => {
            let array = value
                .as_safearray()
                .ok_or_else(|| Error::ValueConversion("unallocated result array".into()))?;
            let bounds = array
                .bounds()
                .ok_or_else(|| Error::ValueConversion("array has no bounds".into()))?;
            let (rows, columns) = match bounds.as_slice() {
                [columns] => (1, columns.count),
                [rows, columns] => (rows.count, columns.count),
                _ => {
                    return Err(Error::ValueConversion(
                        "only one or two dimensional result arrays are supported".into(),
                    ));
                }
            };
            if rows == 0 || columns == 0 {
                return Err(Error::ValueConversion(
                    "result array must be a nonempty rectangle".into(),
                ));
            }
            // Element r + c * rows holds cell (r, c): the first dimension is fastest.
            let cells = (0..array.len())
                .map(|index| {
                    let (r, c) = (index / columns as usize, index % columns as usize);
                    array
                        .variant_element(r + c * rows as usize)
                        .map_err(Error::ValueConversion)
                        .and_then(|value| from_variant(&value, true))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Value::Array {
                rows,
                columns,
                cells,
            }
        }
        VarType::Byte
        | VarType::Integer
        | VarType::Long
        | VarType::LongLong
        | VarType::Single
        | VarType::Double
        | VarType::Date
        | VarType::Currency
        | VarType::Decimal => {
            let number = calcvba_runtime::coerce::coerce_to(value, VarType::Double)
                .map_err(Error::ValueConversion)?;
            Value::Number(number.as_f64().expect("Double coercion"))
        }
        other => {
            return Err(Error::ValueConversion(format!(
                "unsupported result carrier {other:?}"
            )));
        }
    })
}

fn default_variant(value: &CoreConst) -> Variant {
    match value {
        CoreConst::Empty => Variant::empty(),
        CoreConst::Null => Variant::null(),
        CoreConst::Nothing => Variant::nothing(),
        CoreConst::Bool(v) => Variant::from_bool(*v),
        CoreConst::I16(v) => Variant::from_i16(*v),
        CoreConst::I32(v) => Variant::from_i32(*v),
        CoreConst::I64(v) => Variant::from_i64(*v),
        CoreConst::F64(v) => Variant::from_f64(f64::from_bits(*v)),
        CoreConst::F32(v) => Variant::from_f32(f32::from_bits(*v)),
        CoreConst::Currency(v) => Variant::from_currency_scaled_i64(*v),
        CoreConst::Date(v) => Variant::from_date_f64(f64::from_bits(*v)),
        CoreConst::Str(v) => Variant::from_string(v.as_str()),
        CoreConst::NullStr => Variant::null_string(),
        CoreConst::Missing => Variant::from_error_code(-2147352572),
    }
}
