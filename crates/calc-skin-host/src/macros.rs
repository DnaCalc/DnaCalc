use crate::{Connection, SkinHost, State, invalid};
use calc_host::portability::{HostKind, Need};
use calc_host_vba::{FileOrigin, Outcome, ProjectGrant, WorkbookEvents};
use calc_skin::{FileMacros, MacroPolicy, WorkbookId};
use calc_skin::{
    Capability, MacroDenial, MacroReview, MacroRun, MacroSecurity, Origin, Refusal, SelectionCause, Stamp,
};
use std::rc::Rc;

#[derive(Default)]
pub(super) struct MacroSession {
    policy: MacroPolicy,
    desktop: bool,
    origin: FileOrigin,
    pending: Option<NativeFile>,
    has_project: bool,
    installed: bool,
    error: Option<String>,
    project: Option<Rc<WorkbookEvents>>,
    /// The grant the file's enabled project runs under, which Debug VBA compiles it again with.
    grant: Option<ProjectGrant>,
    /// The project is compiled for the VBA debugger ([`SkinHost::begin_vba_debugging`]).
    debugging: bool,
    /// The debugger edited the project since the file was opened or saved: it has changes to save.
    pub(super) edited: bool,
    pub(super) epoch: u64,
}

impl MacroSession {
    /// The connection's macro mode, which its workbook's formula policy follows.
    pub(super) fn mode(&self) -> MacroSecurity {
        self.policy.level()
    }

    pub(super) fn installed_functions(&self) -> Option<calc_host::CallableTable> {
        self.project.as_ref().filter(|_| self.installed).map(|p| p.functions())
    }

    pub(super) fn status(&self) -> Option<FileMacros> {
        (self.desktop && self.has_project).then(|| FileMacros {
            policy: self.policy,
            enabled: self.installed,
            blocked: self.origin.block().map(|block| block.origin_description()),
            error: self.error.clone(),
        })
    }

    pub(super) fn take_file(&mut self, name: &str, bytes: &[u8]) -> Option<(String, FileOrigin)> {
        self.pending.take().filter(|file| file.name == name && file.bytes == bytes)
            .map(|file| (file.path, file.origin))
    }

    fn reset_project(&mut self) {
        self.installed = false;
        self.error = None;
        self.project = None;
        self.grant = None;
        self.debugging = false;
        self.epoch += 1;
    }
}

struct NativeFile {
    name: String,
    path: String,
    bytes: Vec<u8>,
    origin: FileOrigin,
}

impl SkinHost {
    /// Called by the desktop carrier once, before the first page connection.
    pub fn start_desktop_macros(&self, policy: MacroPolicy, origin: FileOrigin) -> Result<(), Refusal> {
        let mut state = self.state.borrow_mut();
        if state.macros.desktop || state.read_only
            || !matches!(state.host_profile.kind(), HostKind::Windows | HostKind::Linux | HostKind::Macos)
        {
            return Err(Refusal::PolicyRefused);
        }
        state.macros.desktop = true;
        state.macros.policy = policy;
        state.session_mut().set_formula_policy(calc_host::FormulaPolicy::for_workbook_level(policy.level()));
        state.open_file_macros(origin);
        Ok(())
    }

    pub fn macro_policy(&self) -> MacroPolicy {
        self.state.borrow().macros.policy
    }

    /// The page may cancel or choose something else. Neither a matching name alone
    /// nor a page-supplied path confers the native file's origin.
    pub fn stage_desktop_file(&self, name: String, path: String, bytes: Vec<u8>, origin: FileOrigin) {
        self.state.borrow_mut().macros.pending = Some(NativeFile { name, path, bytes, origin });
    }
}

impl State {
    pub(super) fn open_file_macros(&mut self, origin: FileOrigin) {
        self.macros.reset_project();
        self.macros.edited = false;
        self.macros.origin = origin;
        let has_project = self.session().host().loaded().has_vba_project();
        self.macros.has_project = has_project;
        let policy = self.macros.policy;
        if self.macros.desktop && has_project && let Some(level) = policy.runs_on_open() {
            let grant = ProjectGrant::trust_all(policy.trust_source(), level);
            if let Err(why) = self.install_file_macros(grant) {
                self.macros.error = Some(why);
            }
        }
    }

    fn install_file_macros(&mut self, grant: ProjectGrant) -> Result<(), String> {
        let before = self.stamp();
        let project = {
            let session = self.session();
            let host = session.host();
            let name = host.model().definitions().workbook_name().unwrap_or("Book1");
            calc_host_vba::prepare_file_project_with_events(
                &calc_host_vba::Placement::in_runtime(&self.runtime, self.workbook),
                &grant, host, name, 150_000, None, session.workbook_events_enabled(),
            ).map_err(|why| why.to_string())?.ok_or("This workbook has no VBA project.")?
        };
        let mut functions = self.external_functions.clone().unwrap_or_default();
        functions.add_from(&project.functions())?;
        self.macros.project = Some(project.clone());
        self.macros.grant = Some(grant);
        self.macros.installed = true;
        self.macros.epoch += 1;
        let error = {
            let mut session = self.session_mut();
            project.install_with_registry(&mut session, functions);
            let prior = session.workbook_event_failures().failures.last().map(|failure| failure.sequence);
            session.notify_workbook_open();
            if session.calc_mode() != calc_host::CalcMode::Manual {
                session.dispatch(calc_host::SkinIntent::Recalculate);
            }
            session.workbook_event_failures().failures.last()
                .filter(|failure| Some(failure.sequence) != prior)
                .map(|failure| failure.reason.clone())
        };
        self.macros.error = error;
        if self.selection_moved() {
            self.update_selection(SelectionCause::Macro { procedure: "Workbook_Open".into() });
        }
        self.record_touch(before, None, Vec::new());
        self.record_calculation(before, None);
        Ok(())
    }
}

struct ApprovedProcedure {
    id: u64,
    stamp: Stamp,
    epoch: u64,
    procedure: String,
}

#[derive(Default)]
pub(super) struct PendingReview {
    next: u64,
    current: Option<ApprovedProcedure>,
}

fn modes(state: &State) -> Vec<MacroSecurity> {
    match state.host_profile.kind() {
        HostKind::WebWasm | HostKind::WebHosted | HostKind::Server | HostKind::Wasi => {
            vec![MacroSecurity::Off, MacroSecurity::Guarded]
        }
        _ => MacroSecurity::ALL.to_vec(),
    }
}

impl Connection {
    pub(super) fn choose_macro_mode(
        &self,
        state: &mut State,
        mode: MacroSecurity,
    ) -> Result<(), Refusal> {
        self.check_macro_operator(state)?;
        if !modes(state).contains(&mode) {
            return Err(invalid("Unguarded VBA is unavailable on this host."));
        }
        if state.macros.mode() != mode {
            state.macros.policy.choose(mode).map_err(invalid)?;
            if state.macros.installed {
                let mut session = state.session_mut();
                session.set_workbook_event_handler(None);
                session.set_project_functions(None);
                session.set_user_functions(state.external_functions.clone().unwrap_or_default());
            }
            state.macros.reset_project();
            // Formulas are code: the workbook's outside-reach routes follow the level before any
            // macro runs, as in the worker (GUARDED_EXECUTION 4.1).
            state
                .session_mut()
                .set_formula_policy(calc_host::FormulaPolicy::for_workbook_level(mode));
        }
        Ok(())
    }

    pub(super) fn enable_file_macros(&self, state: &mut State, workbook: WorkbookId) -> Result<(), Refusal> {
        self.check_macro_operator(state)?;
        if state.stamp().workbook != workbook || !state.macros.desktop || !state.macros.has_project
            || state.macros.mode() != MacroSecurity::Off || state.macros.policy.pinned().is_some()
        {
            return Err(Refusal::PolicyRefused);
        }
        if state.macros.installed {
            return Ok(());
        }
        let grant = ProjectGrant::person_enabled(state.macros.origin).map_err(|block| invalid(block.to_string()))?;
        state.install_file_macros(grant).map_err(invalid)
    }

    fn check_macro_operator(&self, state: &State) -> Result<(), Refusal> {
        if !matches!(self.origin, Origin::User { .. }) {
            return Err(Refusal::PolicyRefused);
        }
        self.check_write(state)
    }

    pub(super) fn review_macro(&self, procedure: Option<String>) -> Result<MacroReview, Refusal> {
        let state = self.host.borrow();
        if !matches!(self.origin, Origin::User { .. }) {
            return Err(Refusal::PolicyRefused);
        }
        let mut local = self.local.borrow_mut();
        let pending = &mut local.macro_review;
        pending.current = None;
        let mode = state.macros.mode();
        let reach = match mode {
            MacroSecurity::Off if state.macros.installed => vec!["Enabled for this file with full access under your account.".into()],
            MacroSecurity::Off => vec!["VBA execution is disabled.".into()],
            MacroSecurity::Guarded => vec![
                "Workbook data and supported Excel object-model operations".into(),
                "VBA file, process, environment, settings, native calls, keyboard and outside COM requests are subject to the Guarded runtime policy.".into(),
            ],
            MacroSecurity::Unguarded => vec![
                "Workbook data and supported Excel object-model operations".into(),
                "Available host services under your account, including outside effects".into(),
            ],
        };
        let mut review = MacroReview {
            mode,
            available_modes: if state.macros.policy.pinned().is_some() { vec![] } else { modes(&state) },
            procedure: procedure.clone(),
            module_source: None,
            reach,
            grants: Vec::new(),
            blocked: None,
            approval: None,
        };
        let Some(procedure) = procedure else {
            return Ok(review);
        };
        let (module, _) = procedure
            .split_once('.')
            .filter(|(module, name)| !module.is_empty() && !name.is_empty() && !name.contains('.'))
            .ok_or_else(|| invalid("Enter a procedure as Module.Procedure."))?;
        let held = state.session(); let host = held.host();
        review.module_source = calc_host_vba::file_module_source(host, module)
            .map_err(|error| invalid(error.to_string()))?;
        if review
            .module_source
            .as_ref()
            .is_some_and(|source| source.len() > 256 * 1024)
        {
            return Err(invalid(
                "This module exceeds the macro review source budget.",
            ));
        }
        review.blocked = if mode == MacroSecurity::Off && !state.macros.installed {
            Some("Macro security is Off.".into())
        } else if state.read_only {
            Some("This workbook is read-only.".into())
        } else if review.module_source.is_none() {
            Some(format!("Module {module} is unavailable in this workbook."))
        } else {
            None
        };
        if review.blocked.is_none() {
            self.check_macro_operator(&state)?;
            pending.next += 1;
            pending.current = Some(ApprovedProcedure {
                id: pending.next,
                stamp: state.stamp(),
                epoch: state.macros.epoch,
                procedure,
            });
            review.approval = Some(pending.next);
        }
        Ok(review)
    }

    pub(super) fn run_macro(&self, state: &mut State, id: u64) -> Result<MacroRun, Refusal> {
        self.check_macro_operator(state)?;
        let before = state.stamp();
        let approval = {
            let mut local = self.local.borrow_mut();
            let pending = &mut local.macro_review.current;
            let Some(review) = pending.as_ref().filter(|review| review.id == id) else {
                return Err(Refusal::PolicyRefused);
            };
            if review.epoch != state.macros.epoch
                || review.stamp.workbook != before.workbook
                || review.stamp.model != before.model
                || review.stamp.view != before.view
            {
                *pending = None;
                return Err(invalid(
                    "The workbook or macro policy changed. Review the macro again.",
                ));
            }
            pending.take().expect("the approval was present")
        };
        let project = if let Some(project) = &state.macros.project {
            project.clone()
        } else {
            let project = {
            let held = state.session(); let host = held.host();
            let name = host
                .model()
                .definitions()
                .workbook_name()
                .unwrap_or("Book1");
            let policy = state.macros.mode().vba_policy().ok_or(Refusal::PolicyRefused)?;
            let grant = ProjectGrant::trust_all("operator-approved macro invocation", policy);
            let project = calc_host_vba::prepare_file_project_with_events(
                &calc_host_vba::Placement::in_runtime(&state.runtime, state.workbook),
                &grant, host, name, 150_000, None, false,
            )
            .map_err(|error| invalid(error.to_string()))?
            .ok_or_else(|| invalid("This workbook has no VBA project."))?;
            project
            };
            state.macros.project = Some(project.clone());
            project
        };
        let (result, view_requests) = state.session_mut().with_macro_history(
            format!("{}:{id}", self.id),
            &approval.procedure,
            |session| project.run_procedure_with_views(session, &approval.procedure),
        );
        {
            let mut local = self.local.borrow_mut();
            local.macro_ended = true;
            local.macro_views.extend(view_requests);
        }
        // An output needs a carrier that can display and deliver the file. No export is
        // delivered by the skin carrier as a side effect of confirming a macro review.
        let outputs = project.take_output_files();
        if state.selection_moved() {
            state.update_selection(SelectionCause::Macro {
                procedure: result.entry.clone(),
            });
        }
        state.record_touch(before, None, Vec::new());
        state.record_calculation(before, None);
        let error = match result.outcome {
            Outcome::Success(_) if outputs.is_empty() => None,
            Outcome::Success(_) => {
                Some(crate::unavailable("dc-6gb1m", "macro output file delivery"))
            }
            Outcome::RuntimeError {
                number,
                description,
                ..
            } => Some(Refusal::Excel {
                reason: format!("VBA error {number} · {description}"),
            }),
            Outcome::Refused { member, owner, .. } => Some(Refusal::NotModelled {
                owner,
                what: member,
            }),
            Outcome::NotAvailableHere { capability, route, .. } => Some(Refusal::NotAvailableHere {
                capability: match capability {
                    Need::NativeLibrary | Need::Xll => Capability::NativeAddins,
                    Need::OsCom => Capability::ComRtd,
                    Need::FileDialog => Capability::NativeFileDialogs,
                    Need::Clipboard => Capability::ExcelClipboardFormats,
                    Need::Print => Capability::Printing,
                    _ => Capability::Vba,
                },
                route: route.map(str::to_owned),
            }),
            Outcome::NotCallable(reason) | Outcome::Failed(reason) => Some(invalid(reason)),
        };
        Ok(MacroRun {
            stamp: state.stamp(),
            procedure: result.entry,
            denials: result
                .denials
                .into_iter()
                .map(|denial| MacroDenial {
                    capability: denial.capability,
                    subject: denial.subject,
                })
                .collect(),
            error,
        })
    }
}

/// The step budget a file's project runs with in a window.
const PROJECT_STEPS: u64 = 150_000;

/// The file's project while it runs (dc-21icn): where VBA stopped in the debugger, as the program's
/// pump asks it.
#[derive(Clone)]
pub struct RunningProject(Rc<WorkbookEvents>);

impl RunningProject {
    /// Whether VBA stopped inside a calculation: the stopped macro or event lent nothing free (or
    /// nothing runs that could lend). Excel takes no typing there (dba1 D1 b) and rejects external
    /// COM calls (D1 a, dc-kimh9); stopped in a macro or event run it serves them.
    pub fn stopped_in_calculation(&self) -> bool {
        self.0.with_lent_session(|_| ()).is_none()
    }
}

impl State {
    /// The file's project as it now stands (with the edits the debugger took), compiled to run or,
    /// with `debug`, for the VBA debugger (VM3 with a source map).
    fn prepare_file_project(&self, grant: &ProjectGrant, debug: bool) -> Result<Rc<WorkbookEvents>, String> {
        let held = self.session();
        let host = held.host();
        let name = host.model().definitions().workbook_name().unwrap_or("Book1");
        let placement = calc_host_vba::Placement::in_runtime(&self.runtime, self.workbook);
        let events = held.workbook_events_enabled();
        let prepared = if debug {
            calc_host_vba::prepare_file_project_for_debugging(&placement, grant, host, name, PROJECT_STEPS, events)
        } else {
            calc_host_vba::prepare_file_project_with_events(&placement, grant, host, name, PROJECT_STEPS, None, events)
        };
        prepared.map_err(|why| why.to_string())?.ok_or_else(|| "This workbook has no VBA project.".to_owned())
    }

    /// Installs a prepared project in place of the running one, with the same functions beside the
    /// application's add-ins'. No event is raised and nothing recalculates.
    fn replace_file_project(&mut self, project: Rc<WorkbookEvents>) -> Result<(), String> {
        let mut functions = self.external_functions.clone().unwrap_or_default();
        functions.add_from(&project.functions())?;
        self.macros.project = Some(project.clone());
        self.macros.epoch += 1;
        project.install_with_registry(&mut self.session_mut(), functions);
        Ok(())
    }
}

/// Debug VBA (dc-21icn): the workbook's enabled project under CalcVBA's debugger. The native program
/// gives the session [`SkinHost::begin_vba_debugging`] returns to its debug agent (`calc-vba-debug`),
/// on the thread that owns this workbook.
impl SkinHost {
    /// Whether the file's own project runs: the person enabled its macros, or the level ran them at open.
    pub fn file_macros_enabled(&self) -> bool {
        self.state.try_borrow().is_ok_and(|state| state.macros.installed)
    }

    /// Whether the project is compiled for the VBA debugger.
    pub fn vba_debugging(&self) -> bool {
        self.state.try_borrow().is_ok_and(|state| state.macros.debugging)
    }

    /// Debug VBA on: the enabled project, as it now stands, is compiled again for the debugger and
    /// installed in place of the running one, with the same functions. Its module-level and Static
    /// variables start empty, as after the VBE's Reset; no event is raised and nothing recalculates.
    /// Refused unless the file's macros run, and while debugging.
    pub fn begin_vba_debugging(&self) -> Result<calc_vba::debug::DebugSession, String> {
        let mut state = self.state.try_borrow_mut().map_err(|_| "The workbook is busy".to_owned())?;
        if state.macros.debugging {
            return Err("VBA is already being debugged".into());
        }
        let grant = match (&state.macros.grant, state.macros.installed) {
            (Some(grant), true) => grant.clone(),
            _ => return Err("Enable the workbook's macros to debug them".into()),
        };
        let project = state.prepare_file_project(&grant, true)?;
        let session = project.debugger().ok_or("the project was not loaded for the debugger")?;
        state.replace_file_project(project)?;
        state.macros.debugging = true;
        Ok(session)
    }

    /// Debug VBA off, once the program dropped its debug agent: the project, as it now stands, is
    /// compiled to run again and installed, as [`Self::begin_vba_debugging`] installed it.
    pub fn end_vba_debugging(&self) -> Result<(), String> {
        let mut state = self.state.try_borrow_mut().map_err(|_| "The workbook is busy".to_owned())?;
        if !std::mem::take(&mut state.macros.debugging) {
            return Ok(());
        }
        let grant = state.macros.grant.clone().ok_or("the project has no grant")?;
        let project = state.prepare_file_project(&grant, false)?;
        state.replace_file_project(project)
    }

    /// Takes an edit the debugger's run took into the workbook's VBA project
    /// (`calc_host_vba::take_debugger_edit`): `code` is the module's code as the VBE shows it. The
    /// project read from now on (by Debug VBA on and off, and by Save) is the edited one, and the
    /// workbook has changes to save. Call it after the call into the workbook that ran the edit returned.
    pub fn take_debugger_edit(&self, module: &str, code: &str) -> Result<(), String> {
        let mut state = self.state.try_borrow_mut().map_err(|_| "The workbook is busy".to_owned())?;
        calc_host_vba::take_debugger_edit(&mut state.session_mut(), module, code).map_err(|why| why.to_string())?;
        state.macros.edited = true;
        Ok(())
    }

    /// The file's project, when one runs: the program asks it where VBA stopped.
    pub fn running_project(&self) -> Option<RunningProject> {
        let state = self.state.try_borrow().ok()?;
        state.macros.project.clone().map(RunningProject)
    }
}
