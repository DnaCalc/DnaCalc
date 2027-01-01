//! Explicit workbook projects and runtime-owned automatic document events.
//! Hosts attach document identities; the compiler selects private handlers.
use crate::{Backend, LoadContext, Module, OwnedSession, UserFunctions};
use std::{collections::BTreeMap, rc::Rc};
mod sheet_controls;
mod source;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod com_matrix;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod real_libraries;
#[cfg(test)]
mod tests;
pub use source::{
    EventPage, EventReadContext, EventSource, PausedEvent, ProcedureArg, ProcedureEntry, ProcedureError, ProcedureKind,
    FinishedRun, ParameterKind, PausedRun, RUN_ENDED, ProcedureParameter, ProcedureResult, RunProgress, end_running_code, resuming, take_last_failure, take_missing,
};
pub(crate) use source::{
    PausedProcedure, PausedRaise,
    callback_active, lease_is_active, record_event_refusal, record_event_unavailable, record_failure,
    record_object_denial, with_event_read,
};

/// Commands admitted by a mutable document-event owner. Ordinary worksheet UDFs
/// have no authority to execute these operations.
#[derive(Clone, Debug)]
pub enum CalculationCommand {
    Dirty,
    Full,
    Rebuild,
    Range(calc_func::value::ReferenceLike),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleKind {
    Standard,
    Class,
    /// A worksheet component without a worksheet object. Its class remains predeclared.
    DetachedWorksheet,
    /// A workbook component with workbook type metadata and no attached workbook instance.
    DetachedWorkbook,
    /// A UserForm on CalcForms: a class with a default instance, written by
    /// [`crate::calcforms::compose`].
    Form,
    Worksheet,
    /// A chart sheet document bound by its persisted code name.
    Chart,
    Workbook,
}
#[derive(Clone, Debug)]
pub struct ProjectModule {
    pub name: String,
    pub source: String,
    pub kind: ModuleKind,
}

pub struct LoadedProject {
    pub(crate) session: Rc<OwnedSession>,
    /// The lines of each module (by folded name) that the VBA editor does not show.
    pub(crate) hidden_lines: BTreeMap<String, Vec<u32>>,
    pub(crate) functions: UserFunctions,
}

/// The lines of each module's compiled source that the VBA editor does not show, by the module's
/// folded name: its `Attribute` lines and the control declarations DNA Calc adds to a form.
pub(crate) fn hidden_lines<'a>(
    modules: impl Iterator<Item = (&'a str, &'a str)>,
) -> BTreeMap<String, Vec<u32>> {
    modules
        .map(|(name, source)| {
            let hidden = source.lines().zip(1..).filter(|(line, _)| {
                line.trim_start()
                    .get(..10)
                    .is_some_and(|start| start.eq_ignore_ascii_case("attribute "))
                    || line.ends_with(crate::calcforms::DECLARED_LINE)
            });
            (calcvba_symbol::model::fold_identifier(name), hidden.map(|(_, at)| at).collect())
        })
        .collect()
}

pub(crate) fn editor_line(hidden_lines: &BTreeMap<String, Vec<u32>>, module: &str, line: u32) -> u32 {
    let hidden = hidden_lines
        .get(&calcvba_symbol::model::fold_identifier(module))
        .map_or(0, |lines| lines.partition_point(|&hidden| hidden < line));
    line - hidden as u32
}
impl LoadedProject {
    /// The line the VBA editor shows for line `line` of a module's compiled source, which also
    /// holds `Attribute` lines and may hold declarations of a form's controls.
    pub fn editor_line(&self, module: &str, line: u32) -> u32 {
        editor_line(&self.hidden_lines, module, line)
    }
    /// The engine the project runs on.
    pub fn backend(&self) -> Backend {
        self.session.backend()
    }
    /// UDF entries and automatic handlers share this exact owning project session.
    pub fn functions(&self) -> UserFunctions {
        self.functions.clone()
    }
    pub fn attach_document(&self, module: &str, source: &EventSource) -> Result<(), String> {
        calcvba_host_api::Session::attach_document(&*self.session, module, source.object())
            .map_err(|e| format!("automatic document attachment ({module}, dc-hsa5.12): {e}"))
    }
    /// Enable Application.WithEvents on the owning spreadsheet projection.
    pub fn application_events(&self) -> Result<EventSource, String> {
        self.session.application_events()
    }
    /// The project has forms on CalcForms: settle its modeless forms at the end of each macro.
    pub fn attach_calcforms(&self) {
        crate::calcforms::attach(self.session.form_session());
    }
    /// `sheet` holds controls on CalcForms, as members of `module`.
    pub fn attach_sheet_controls(&self, module: &str, space: usize, sheet: calc_object_model::ObjectKey) {
        crate::calcforms::attach_sheet(self.session.form_session(), module, space, sheet);
    }
    /// Make the sheets' controls that are not there yet. Their cells are read, so the workbook's
    /// session must be lent.
    pub fn build_sheet_controls(&self) {
        crate::calcforms::build_sheet_controls(self.session.form_session());
    }
    /// Where the cells of the controls on the sheet of `module` are now: a line for each control with its name, its linked
    /// cell and the cells of its list, separated by tabs. Before [`Self::build_sheet_controls`], so that no control writes
    /// to the cell that was its own. The workbook's session must be lent.
    pub fn follow_control_cells(&self, module: &str, cells: &str) {
        crate::calcforms::follow_cells(self.session.form_session(), module, cells);
    }
    /// The controls on the sheet of `module` as they are now, after `known`, their last drawing, and the text
    /// that a Ctrl+C in one of them took. Their cells are read, so the workbook's session must be lent.
    pub fn draw_sheet_controls(
        &self,
        module: &str,
        known: Option<&crate::calcforms::SheetDrawing>,
    ) -> Option<(crate::calcforms::SheetDrawing, Option<String>)> {
        crate::calcforms::draw_sheet(self.session.form_session(), module, known)
    }
    /// The sheets that macros of the project made and put controls on since it started, with the names that
    /// [`Self::sheet_control_states`] knows them by.
    pub fn new_control_sheets(&self) -> Vec<(calc_func::value::SheetId, String)> {
        crate::calcforms::new_control_sheets(self.session.form_session())
    }
    /// What the controls on the sheet of `module` have for the file, or `None` where they were never made. Their
    /// cells are read, so the workbook's session must be lent.
    pub fn sheet_control_states(&self, module: &str) -> Option<Vec<crate::calcforms::SheetState>> {
        crate::calcforms::sheet_states(self.session.form_session(), module)
    }
    /// Where the controls on the sheet of `module` are: left, top, width and height in points. `None` where they were never
    /// made. The workbook's session must be lent.
    pub fn sheet_control_places(&self, module: &str) -> Option<Vec<(String, [f32; 4])>> {
        crate::calcforms::sheet_places(self.session.form_session(), module)
    }
    /// Move the control `name` on the sheet of `module`. The workbook's session must be lent.
    pub fn place_sheet_control(&self, module: &str, name: &str, from: [f32; 4], to: [f32; 4]) {
        crate::calcforms::place_sheet_control(self.session.form_session(), module, name, from, to);
    }
    pub fn reset(&self) -> Result<(), String> {
        calcvba_host_api::Session::reset(&*self.session).map_err(|e| e.to_string())
    }
    /// The VBA file facet's current Windows directory when a mounted file session (or native
    /// Windows host) is active, so the workbook host can keep `INFO("directory")` synchronized
    /// after `ChDir` / `ChDrive` (dc-xy16l).
    pub fn current_directory(&self) -> Option<String> {
        self.session.current_directory()
    }
    /// `path` in full, as VBA's own file statements read it. `None` where the project has no files.
    pub fn full_path(&self, path: &str) -> Option<String> {
        self.session.whole_files().map(|files| files.full_path(path))
    }
    /// Whether the project's files hold `path`.
    pub fn file_exists(&self, path: &str) -> bool {
        self.session.whole_files().is_some_and(|files| files.exists(path))
    }
    /// The bytes of the file `path`, read where VBA's own file statements read it. `None` where the project has no files.
    pub fn read_file(&self, path: &str) -> Option<Result<Vec<u8>, String>> {
        self.session.whole_files().map(|files| files.read(path))
    }
    /// Writes the file `path` anew where VBA's own file statements write it. `None` where the project has no files.
    pub fn write_file(&self, path: &str, bytes: &[u8]) -> Option<Result<(), String>> {
        self.session.whole_files().map(|files| files.write(path, bytes))
    }
    /// Whether the project's files are ones that its host mounted for it.
    pub fn has_mounted_files(&self) -> bool {
        self.session.has_mounted_files()
    }
    /// How the project names the workbook file `path` of the program around it, where the two differ.
    pub fn shown_path(&self, path: &str) -> Option<String> {
        self.session.shown_path(path)
    }

    /// The program's path for the workbook file that the project names `path`, where the two differ.
    pub fn host_path(&self, path: &str) -> Option<String> {
        self.session.host_path(path)
    }

    /// Whether the project names files as Windows does: on Windows, in a mounted namespace, with Windows
    /// compatibility, and where it has no files.
    pub fn uses_windows_paths(&self) -> bool {
        self.session.uses_windows_paths()
    }

    /// Express a host-selected path in the VBA file facet's Windows namespace, if mounted (dc-0uw7j).
    pub fn windows_path_for_host(&self, path: &std::path::Path) -> Option<String> {
        self.session.windows_path_for_host(path)
    }
    /// The session under the debugger, when the project was loaded for it
    /// ([`load_project_for_debugging`]).
    pub fn debugger(&self) -> Option<crate::debug::DebugSession> {
        self.session
            .debuggable()
            .then(|| crate::debug::DebugSession {
                session: self.session.clone(),
            })
    }
}

/// Whether [`LoadedProject::attach_document`] refused a document because CalcVBA's typed route for event handlers can't
/// run what its handlers reach.
pub fn is_fast_handler_refusal(refusal: &str) -> bool {
    refusal.starts_with("automatic document attachment")
        && ["unsupported signature: typed", "unsupported signature: owning"].iter().any(|kind| refusal.contains(kind))
}

/// Which document events a project's handlers receive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocumentEvents {
    /// None: the project's worksheet functions only (the full UDF signature surface).
    None,
    /// The workbook's own events (`Workbook_Open`, `Workbook_AddinInstall`,
    /// `Workbook_BeforeSave`) beside the full UDF signature surface: an add-in's case.
    Workbook,
    /// Every automatic document event (DNA Calc's file projects), with the narrower UDF
    /// signatures that event projects admit (dc-hsa5.12).
    All,
}

/// The type-library references a project compiles against beside DNA's own objects.
#[derive(Clone, Debug, Default)]
pub struct ProjectReferences {
    pub(crate) compiler: Vec<calcvba_symbol::manifest::ProjectReference>,
    /// The reference names the platform's registered type libraries resolve.
    pub(crate) libraries: Vec<String>,
    /// References unavailable to this compiler, named if compilation needs one.
    unavailable: Vec<String>,
    /// Whether the project uses the MSForms library, supplied by DNA Calc's descriptor.
    pub(crate) msforms: bool,
    worksheet_controls: BTreeMap<String, Vec<sheet_controls::Member>>,
    /// Loaded `TypesOnly` descriptors keyed by library GUID (dc-9brxh).
    pub(crate) types_only: std::sync::Arc<crate::typelib_table::TypeLibraryTable>,
    /// The other workbooks' projects that this one refers to.
    pub(crate) projects: Vec<Rc<crate::shared_projects::SharedProject>>,
    /// Other projects can refer to this one ([`crate::shared_projects::may_be_referenced`]).
    pub(crate) shared: bool,
}
impl ProjectReferences {
    pub fn add_project(&mut self, project: Rc<crate::shared_projects::SharedProject>) {
        self.projects.push(project);
    }
    pub fn set_shared(&mut self, shared: bool) {
        self.shared = shared;
    }
    pub fn none() -> Self {
        Self::default()
    }
    /// Add the code names and saved CLSIDs of a worksheet document's ActiveX controls.
    /// Returns the names the compiler can bind on that document.
    pub fn add_worksheet_controls(
        &mut self,
        module: &str,
        controls: impl IntoIterator<Item = (String, Option<String>)>,
    ) -> Vec<String> {
        let members = sheet_controls::members(controls);
        let names = members.iter().map(|member| member.name.clone()).collect();
        if !members.is_empty() {
            self.msforms |= members.iter().any(|member| member.class.is_some());
            self.worksheet_controls.insert(calcvba_symbol::model::fold_identifier(module), members);
        }
        names
    }

    pub(crate) fn append_worksheet_controls(&self, module: &mut calcvba_symbol::manifest::ModuleUnit) {
        if module.attributes.host_document_type.as_deref() == Some("Excel.Worksheet")
            && let Some(members) = self.worksheet_controls.get(&calcvba_symbol::model::fold_identifier(&module.module_name))
        {
            sheet_controls::append_properties(&mut module.source, members);
        }
    }
    /// Attach a `tools/com-descriptor` `LibraryFile` JSON as a `TypesOnly` library so
    /// early-bound code compiles against its types and creation raises VBA error 429 off Windows.
    pub fn with_types_only_json(mut self, json: &str) -> Result<Self, String> {
        let mut table = (*self.types_only).clone();
        table.add_types_only_json(json)?;
        self.types_only = std::sync::Arc::new(table);
        Ok(self)
    }
    /// The references of an Office project read from its blob. Native Windows reads registered
    /// type libraries; non-Windows hosts resolve implemented portable libraries and loaded
    /// `TypesOnly` descriptors, while keeping unknown references in the manifest so CalcVBA's
    /// lazy unknown-reference refusal lets independent modules compile and run (dc-9brxh).
    pub fn of(project: &crate::office::OfficeProject) -> Result<Self, String> {
        let compiler = project.compiler_references()?;
        if !cfg!(all(windows, not(target_arch = "wasm32"))) {
            let libraries: Vec<String> = project
                .references()
                .iter()
                .filter(|reference| {
                    crate::typelib_table::is_portable_catalog_library(
                        reference.guid().as_deref(),
                        Some(reference.name()),
                    )
                })
                .map(|reference| reference.name().to_owned())
                .collect();
            let unavailable: Vec<String> = project
                .com_references()
                .iter()
                .filter(|reference| {
                    use crate::typelib_table::{is_implemented_library, is_portable_catalog_library};
                    let guid = reference.guid();
                    let name = Some(reference.name());
                    !is_implemented_library(guid.as_deref(), name)
                        && !is_portable_catalog_library(guid.as_deref(), name)
                })
                .map(|reference| reference.name().to_owned())
                .collect();
            return Ok(Self {
                compiler,
                libraries,
                unavailable,
                msforms: project.lists_msforms(),
                worksheet_controls: BTreeMap::new(),
                types_only: std::sync::Arc::new(crate::typelib_table::TypeLibraryTable::new()),
            projects: Vec::new(),
            shared: false,
            });
        }
        let libraries: Vec<String> = project
            .references()
            .iter()
            .filter(|reference| {
                !reference.is_msforms()
                    && !reference.is_project()
                    && !matches!(
                        reference.guid().as_deref(),
                        Some(
                            crate::office::VBA_LIBRARY
                                | crate::office::EXCEL_LIBRARY
                                | crate::office::OFFICE_LIBRARY
                        )
                    )
            })
            .map(|reference| reference.name().to_owned())
            .collect();
        Ok(Self {
            compiler,
            libraries,
            unavailable: project
                .references()
                .iter()
                .filter(|reference| reference.is_project())
                .map(|reference| reference.name().to_owned())
                .collect(),
            msforms: project.lists_msforms(),
            worksheet_controls: BTreeMap::new(),
            types_only: std::sync::Arc::new(crate::typelib_table::TypeLibraryTable::new()),
            projects: Vec::new(),
            shared: false,
        })
    }
}

impl ProjectReferences {
    /// The references a source project names (name and GUID of each type library). Implemented
    /// portable libraries (`MSForms`, `Scripting`, `VBScript_RegExp_55`, `stdole`) and any loaded
    /// `TypesOnly` descriptors resolve on every platform, and on Windows every other library does
    /// through its registration; unknown libraries stay in `compiler` so independent procedures
    /// still run while procedures naming them fail at entry (dc-9brxh).
    pub fn of_source_libraries(libraries: &[(String, Option<String>)]) -> Self {
        Self::of_libraries(libraries, cfg!(all(windows, not(target_arch = "wasm32"))))
    }

    /// [`Self::of_source_libraries`] on a host that has registered type libraries or has none.
    fn of_libraries(libraries: &[(String, Option<String>)], registered: bool) -> Self {
        let mut out = Self::none();
        for (name, guid) in libraries {
            if name.eq_ignore_ascii_case("MSForms")
                || guid
                    .as_deref()
                    .is_some_and(|g| {
                        let upper = g.to_ascii_uppercase();
                        upper.contains(crate::office::MSFORMS_LIBRARY)
                            || upper.contains(crate::typelib_table::MSFORMS_ALT_LIBRARY)
                    })
            {
                out.msforms = true;
            } else {
                out.compiler.push(calcvba_symbol::manifest::ProjectReference::TypeLibrary {
                    name: name.clone(),
                    guid: guid.clone(),
                    version_major: None,
                    version_minor: None,
                    lcid: None,
                    import_lib: None,
                });
                let (guid, name) = (guid.as_deref(), Some(name.as_str()));
                let known = crate::typelib_table::is_implemented_library(guid, name);
                if crate::typelib_table::is_portable_catalog_library(guid, name)
                    || (registered && !known)
                {
                    out.libraries.extend(name.map(str::to_owned));
                } else if !known {
                    out.unavailable.extend(name.map(str::to_owned));
                }
            }
        }
        out
    }
}

pub fn load_project(
    modules: &[ProjectModule],
    max_steps: u64,
    backend: Option<Backend>,
) -> Result<LoadedProject, String> {
    load_project_with_references(&LoadContext::default(), modules, &ProjectReferences::none(), max_steps, backend)
}

/// [`load_project`] for a source project that names type-library references.
pub fn load_project_with_references(
    context: &LoadContext,
    modules: &[ProjectModule],
    references: &ProjectReferences,
    max_steps: u64,
    backend: Option<Backend>,
) -> Result<LoadedProject, String> {
    // Every Excel workbook has a `ThisWorkbook` document; a project that names it (DnaExamples'
    // DnaBook) compiles. With no file behind the project nothing is attached, so reaching the
    // document refuses at run time instead of failing the whole load (dc-tey4.2).
    let mut with_book;
    let modules = if modules.iter().any(|m| m.kind == ModuleKind::Workbook) {
        modules
    } else {
        with_book = modules.to_vec();
        with_book.push(ProjectModule {
            name: "ThisWorkbook".into(),
            source: String::new(),
            kind: ModuleKind::Workbook,
        });
        &with_book[..]
    };
    load_project_impl(
        context,
        modules,
        references,
        max_steps,
        backend,
        false,
        DocumentEvents::All,
        crate::Profile::Full,
        None,
        false,
    )
}

/// [`load_project`] backed by a host-supplied `ObjectModel` (`WorkbookAutomation`).
pub fn load_project_with_model(
    context: &LoadContext,
    modules: &[ProjectModule],
    references: &ProjectReferences,
    max_steps: u64,
    backend: Option<Backend>,
    model: Rc<dyn calc_object_model::ObjectModel>,
) -> Result<LoadedProject, String> {
    load_project_impl(
        context,
        modules,
        references,
        max_steps,
        backend,
        false,
        DocumentEvents::All,
        crate::Profile::Full,
        Some(model),
        false,
    )
}

/// [`load_project_with_model`], or with `file` [`load_file_project_with_model`], compiled for the
/// debugger (dc-jz14k.16): the project runs on VM3, every call in frames, and its session takes
/// the host's debug agent ([`LoadedProject::debugger`]).
pub fn load_project_for_debugging(
    context: &LoadContext,
    modules: &[ProjectModule],
    references: &ProjectReferences,
    max_steps: u64,
    file: bool,
    events: DocumentEvents,
    model: Rc<dyn calc_object_model::ObjectModel>,
) -> Result<LoadedProject, String> {
    load_project_impl(
        context,
        modules,
        references,
        max_steps,
        Some(Backend::Interpreter),
        file,
        events,
        crate::Profile::Full,
        Some(model),
        true,
    )
}

/// An opened workbook's worksheet lookup also admits its private standard-module
/// functions, as recorded by dc-snz.7. VBA-to-VBA visibility stays unchanged.
pub fn load_file_project(
    modules: &[ProjectModule],
    max_steps: u64,
    backend: Option<Backend>,
) -> Result<LoadedProject, String> {
    load_file_project_with_events(modules, max_steps, backend, true)
}

pub fn load_file_project_with_events(
    modules: &[ProjectModule],
    max_steps: u64,
    backend: Option<Backend>,
    automatic_events: bool,
) -> Result<LoadedProject, String> {
    load_file_project_with(
        &LoadContext::default(),
        modules,
        &ProjectReferences::none(),
        max_steps,
        backend,
        if automatic_events {
            DocumentEvents::All
        } else {
            DocumentEvents::None
        },
    )
}

/// A file's project with its type-library references and the document events its handlers
/// receive.
pub fn load_file_project_with(
    context: &LoadContext,
    modules: &[ProjectModule],
    references: &ProjectReferences,
    max_steps: u64,
    backend: Option<Backend>,
    events: DocumentEvents,
) -> Result<LoadedProject, String> {
    load_project_impl(
        context,
        modules,
        references,
        max_steps,
        backend,
        true,
        events,
        crate::Profile::Full,
        None,
        false,
    )
}

/// [`load_file_project_with`] backed by a host-supplied `ObjectModel` (`WorkbookAutomation`).
pub fn load_file_project_with_model(
    context: &LoadContext,
    modules: &[ProjectModule],
    references: &ProjectReferences,
    max_steps: u64,
    backend: Option<Backend>,
    events: DocumentEvents,
    model: Rc<dyn calc_object_model::ObjectModel>,
) -> Result<LoadedProject, String> {
    load_project_impl(
        context,
        modules,
        references,
        max_steps,
        backend,
        true,
        events,
        crate::Profile::Full,
        Some(model),
        false,
    )
}

/// The most text a project has, with the procedures that DNA Calc adds for the controls on its sheets.
const MOST_SOURCE: usize = 32 * 1_048_576;

#[allow(clippy::too_many_arguments)]
fn load_project_impl(
    context: &LoadContext,
    modules: &[ProjectModule],
    references: &ProjectReferences,
    max_steps: u64,
    backend: Option<Backend>,
    private_worksheet_lookup: bool,
    events: DocumentEvents,
    profile: crate::Profile,
    model: Option<Rc<dyn calc_object_model::ObjectModel>>,
    debug: bool,
) -> Result<LoadedProject, String> {
    if modules.is_empty()
        || modules.len() > 1024
        || modules.iter().map(|m| m.source.len()).sum::<usize>() > MOST_SOURCE
    {
        return Err("VBA project exceeds its source/module limits (dc-hsa5.12)".into());
    }
    let backend = backend.unwrap_or_else(crate::default_backend);
    let module = Module::load_event_project(context, modules, references, private_worksheet_lookup, events, debug, backend)
        .map_err(|e| {
            if references.unavailable.is_empty() {
                format!("document project (dc-hsa5.12): {e}")
            } else {
                format!("document project (dc-hsa5.12): {e}; VBA references {} cannot be resolved on this platform (dc-0f1k.4)", references.unavailable.join(", "))
            }
        })?;
    let hidden_lines = hidden_lines(
        modules.iter().map(|module| (module.name.as_ref(), module.source.as_ref())),
    );
    if let Some(report) = context.jit_report() {
        let mut declines = module.jit_declines();
        for decline in declines.iter_mut().flatten() {
            if let (Some(module), Some(line)) = (&decline.module, &mut decline.line) {
                *line = editor_line(&hidden_lines, module, *line);
            }
        }
        report.set(declines);
    }
    let mut project = match crate::prepare_project(module, max_steps, backend, profile, model.clone()) {
        Ok(project) => project,
        // The JIT leaves out some code. The interpreter runs all of it, only slower.
        Err(failed) if failed.beyond_backend && backend == Backend::Jit => {
            return load_project_impl(
                context,
                modules,
                references,
                max_steps,
                Some(Backend::Interpreter),
                private_worksheet_lookup,
                events,
                profile,
                model,
                debug,
            );
        }
        Err(failed) => return Err(format!("document project (dc-hsa5.12): {}", failed.why)),
    };
    project.hidden_lines = hidden_lines;
    if private_worksheet_lookup {
        for procedure in calcvba_host_api::Session::procedures(&*project.session) {
            if procedure.kind == calcvba_host_api::ProcedureKind::PropertyGet
                && modules.iter().any(|module| {
                    module.kind == ModuleKind::Standard
                        && module.name.eq_ignore_ascii_case(&procedure.module)
                })
            {
                project.functions.declare_non_function(&procedure.name);
            }
        }
    }
    Ok(project)
}

/// An Office project compiled for an application that has the project's workbook (an add-in or
/// a session file) but no workbook engine: its worksheet functions, and the workbook document
/// whose own events the application raises (theory 5a, dc-0f1k.4).
pub struct OfficeLoad {
    pub project: LoadedProject,
    /// The workbook document (`ThisWorkbook`), attached, when the project has one.
    pub workbook: Option<EventSource>,
    /// Document event handlers the project declares that this route does not deliver (sheet
    /// events, workbook events other than Open, AddinInstall and BeforeSave), by name.
    pub undelivered: Vec<String>,
}

const DELIVERED_WORKBOOK_EVENTS: [&str; 3] = ["Open", "AddinInstall", "BeforeSave"];

/// Compiles `project` with its type-library references, as the file named `workbook_name`
/// (what `ThisWorkbook.Name` gives). Document modules bind by their kind; a designer
/// (UserForm) or chart module with code is refused, since neither is modelled. Nothing runs:
/// the caller raises `Workbook_Open` (and `Workbook_AddinInstall`) through [`OfficeLoad::workbook`].
pub fn load_office_project(
    context: &LoadContext,
    project: &crate::office::OfficeProject,
    workbook_name: &str,
    max_steps: u64,
    backend: Option<Backend>,
    profile: crate::Profile,
) -> Result<OfficeLoad, String> {
    use crate::office::OfficeModuleKind as K;
    let references = ProjectReferences::of(project)?;
    let mut modules = Vec::new();
    let mut undelivered = Vec::new();
    let mut workbook_module = None;
    for module in project.modules() {
        let kind = match (module.kind, module.document.as_deref()) {
            (K::Standard, _) => ModuleKind::Standard,
            (K::Class, _) => ModuleKind::Class,
            (K::Document, Some("Excel.Workbook")) if workbook_module.is_none() => {
                workbook_module = Some(module.name.clone());
                ModuleKind::Workbook
            }
            (K::Document, Some("Excel.Worksheet")) => ModuleKind::Worksheet,
            _ if !has_code(&module.source) => continue,
            _ => {
                return Err(format!(
                    "the module {} ({}) is not modelled: OneCalc runs standard, class, workbook and worksheet modules (dc-0f1k.4)",
                    module.name,
                    module.document.as_deref().unwrap_or("UserForm")
                ));
            }
        };
        if module.kind == K::Document {
            let prefix = if kind == ModuleKind::Workbook {
                "Workbook_"
            } else {
                "Worksheet_"
            };
            for handler in event_handlers(&module.source, prefix) {
                let delivered = kind == ModuleKind::Workbook
                    && DELIVERED_WORKBOOK_EVENTS
                        .iter()
                        .any(|event| handler.eq_ignore_ascii_case(event));
                if !delivered {
                    undelivered.push(format!("{}.{prefix}{handler}", module.name));
                }
            }
        }
        modules.push(ProjectModule {
            name: module.name.clone(),
            source: module.source.clone(),
            kind,
        });
    }
    let loaded = load_project_impl(
        context,
        &modules,
        &references,
        max_steps,
        backend,
        true,
        DocumentEvents::Workbook,
        profile,
        None,
        false,
    )?;
    let workbook = match workbook_module {
        Some(module) => {
            let source = EventSource::workbook(workbook_name);
            loaded.attach_document(&module, &source)?;
            Some(source)
        }
        None => None,
    };
    Ok(OfficeLoad {
        project: loaded,
        workbook,
        undelivered,
    })
}

/// Whether a module's source holds more than `Attribute` lines, `Option` statements, comments
/// and blank lines.
fn has_code(source: &str) -> bool {
    source.lines().map(str::trim).any(|line| {
        let lower = line.to_ascii_lowercase();
        !(line.is_empty()
            || line.starts_with('\'')
            || lower.starts_with("attribute ")
            || lower.starts_with("option ")
            || lower.starts_with("rem "))
    })
}

/// The event names of the `Sub <prefix><Event>` procedures a document module declares.
fn event_handlers(source: &str, prefix: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let mut word = words.next()?;
            if word.eq_ignore_ascii_case("Private") || word.eq_ignore_ascii_case("Public") {
                word = words.next()?;
            }
            if !word.eq_ignore_ascii_case("Sub") {
                return None;
            }
            let name = words.next()?.split('(').next()?;
            (name.len() > prefix.len() && name[..prefix.len()].eq_ignore_ascii_case(prefix))
                .then(|| name[prefix.len()..].to_owned())
        })
        .collect()
}
