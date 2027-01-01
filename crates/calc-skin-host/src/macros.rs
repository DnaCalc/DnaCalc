use crate::waiting_macro::MacroStart;
use crate::{Connection, SkinHost, State, invalid};
use calc_host::portability::{HostKind, Need};
use calc_host_vba::{FileOrigin, InvocationRecord, MACRO_STEPS, MacroBlock, Outcome, ProjectGrant, VbaPolicy, WorkbookEvents};
use calc_skin::{FileMacros, MacroPolicy, WorkbookId};
use calc_skin::{
    Capability, MacroDenial, MacroReview, MacroRun, MacroSecurity, Origin, Refusal, SURFACES, SelectionCause, Stamp,
};
use std::{cell::RefCell, rc::Rc};

/// Who carries the workbook, which decides how far its page may let the file's VBA reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroCarrier {
    /// The desktop program: it reads the file itself, and the person may choose any level.
    Desktop,
    /// A browser page (the worker, `dnacalc serve`): the file comes from the page, so the person may choose at
    /// most Guarded. A file whose origin is not verified waits until they say Guarded for this one file, or runs what
    /// they review. Unguarded needs the operator's pin.
    Page,
}

#[derive(Default)]
pub(super) struct MacroSession {
    policy: MacroPolicy,
    /// Set once by the carrier ([`SkinHost::start_file_macros`]); without it no file project is offered.
    carrier: Option<MacroCarrier>,
    origin: FileOrigin,
    pending: Option<NativeFile>,
    has_project: bool,
    installed: bool,
    error: Option<String>,
    pub(super) project: Option<Rc<WorkbookEvents>>,
    /// On a page carrier, what the runtime knows the workbook by for other workbooks' VBA (`ActiveWorkbook`,
    /// `Workbooks(...)`, OnKey, OnTime and OnUndo): the file's project, or an empty one when none runs.
    scope: Option<Rc<WorkbookEvents>>,
    /// On a page carrier, the files its person granted the workbook's macros.
    pub(super) files: Option<crate::file_grants::GrantedFiles>,
    /// In a program on this computer, the files its macros reach, or why there are none.
    pub(super) own_files: Option<Result<calc_host_vba::files::FileSession, String>>,
    /// What the person chose for the open workbook, and where the program keeps it.
    pub(super) choices: crate::workbook_choices::Choices,
    /// The grant the file's enabled project runs under, which Debug VBA compiles it again with.
    grant: Option<ProjectGrant>,
    /// The project is compiled for the VBA debugger ([`SkinHost::begin_vba_debugging`]).
    debugging: bool,
    /// The debugger edited the project since the file was opened or saved: it has changes to save.
    pub(super) edited: bool,
    /// The calculation after opening waits for the project's own code to end.
    pub(super) recalculate: bool,
    /// Whether the file's project starts at once, or waits for the page of its workbook's new window.
    start: Start,
    pub(super) epoch: u64,
    /// How often macros had changed this workbook's macros when its project was last prepared.
    pub(super) code_revision: u64,
}

/// When the project of a workbook that comes on show starts.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Start {
    #[default]
    AtOnce,
    /// The window's page is not there yet, and could show no form or question of the workbook's opening macros.
    WithPage,
    /// The same, and nobody told the add-ins of the workbook, which its project does as it starts.
    WithPageAndTells,
}

impl MacroSession {
    /// The connection's macro mode, which its workbook's formula policy follows.
    pub(super) fn mode(&self) -> MacroSecurity {
        self.policy.level()
    }

    pub(super) fn policy(&self) -> MacroPolicy {
        self.policy
    }

    pub(super) fn set_policy(&mut self, policy: MacroPolicy) {
        self.policy = policy;
        self.choices.default.set(Some(policy.for_any_file()));
    }

    pub(super) fn carrier(&self) -> Option<MacroCarrier> {
        self.carrier
    }

    pub(super) fn installed_functions(&self) -> Option<calc_host::CallableTable> {
        self.project.as_ref().filter(|_| self.installed).map(|p| p.functions())
    }

    /// `held_formulas`: see [`FileMacros::held_formulas`].
    fn status(&self, held_formulas: Vec<String>) -> Option<FileMacros> {
        let held = !held_formulas.is_empty();
        let formulas_only = !self.has_project && (held || !self.own_levels().is_empty()
            && (self.policy.own().is_some() || self.policy.held() && self.policy.default_level() == MacroSecurity::Unguarded));
        (self.carrier.is_some() && self.has_project || formulas_only).then(|| FileMacros {
            formulas_only,
            policy: self.policy,
            enabled: self.installed,
            blocked: self.origin.block().map(|block| block.origin_description()),
            error: self.error.clone(),
            windows_compatibility: self.choices.windows_offered().then_some(self.choices.windows),
            levels: self.own_levels(),
            changed: self.choices.changed,
            held_formulas,
        })
    }

    pub(super) fn take_file(&mut self, name: &str, bytes: &[u8]) -> Option<(String, FileOrigin)> {
        self.pending.take().filter(|file| file.name == name && file.bytes == bytes)
            .map(|file| (file.path, file.origin))
    }

    /// Where the file is that the program read for this opening, when it did.
    pub(super) fn file_place(&self, name: &str, bytes: &[u8]) -> Option<&str> {
        self.pending.as_ref().filter(|file| file.name == name && file.bytes == bytes).map(|file| file.path.as_str())
    }

    pub(super) fn desktop(&self) -> bool {
        self.carrier == Some(MacroCarrier::Desktop)
    }

    /// The levels the person can choose for the open workbook alone. A page never goes above Guarded, and offers nothing
    /// for a file that its host knows to be from the internet or the network.
    fn own_levels(&self) -> Vec<MacroSecurity> {
        match self.carrier {
            _ if self.policy.pinned().is_some() => Vec::new(),
            Some(MacroCarrier::Desktop) => MacroSecurity::ALL.to_vec(),
            Some(MacroCarrier::Page) if self.denied_origin().is_none() => vec![MacroSecurity::Off, MacroSecurity::Guarded],
            _ => Vec::new(),
        }
    }

    fn page(&self) -> bool {
        self.carrier == Some(MacroCarrier::Page)
    }

    /// Why a page may not run any of this file's VBA, reviewed or not: the host knows the file came from the
    /// internet or the network. An origin it could not verify (every file a browser hands over) is not a denial.
    fn denied_origin(&self) -> Option<String> {
        self.origin
            .block()
            .filter(|block| self.page() && self.policy.pinned().is_none() && *block != MacroBlock::Unknown)
            .map(|block| block.origin_description())
    }

    /// Whether the file's project runs as it opens. On a page carrier a file whose origin is blocked runs by the
    /// operator's pin or the person's own word on this file; the page's default level does not start it.
    fn runs_on_open(&self) -> Option<VbaPolicy> {
        let held = self.page() && self.policy.pinned().is_none() && self.policy.own().is_none() && self.origin.block().is_some();
        self.policy.runs_on_open().filter(|_| self.carrier.is_some() && !held)
    }

    /// Changes to what this window knows of the macros of the workbook it shows next: `held` from when it last showed it.
    /// The program's default macro security stays. Answers what it knew of the workbook that leaves.
    pub(super) fn change_workbook(&mut self, held: Option<Self>) -> Self {
        let mut now = held.unwrap_or_else(|| self.beside());
        now.carrier = self.carrier;
        now.policy = now.policy.under(self.policy);
        now.pending = self.pending.take();
        now.epoch = self.epoch.max(now.epoch) + 1;
        std::mem::replace(self, now)
    }

    /// For another open workbook, of which nothing is known yet.
    /// A window's macros before its page is there: the workbook's own start with it ([`SkinHost::start_with_page`]).
    pub(super) fn beside_without_page(&self) -> Self {
        Self { start: Start::WithPage, ..self.beside() }
    }

    /// Whether the open workbook's project waits for the page.
    fn waits_for_page(&self) -> bool {
        self.start != Start::AtOnce && self.has_project && self.project.is_none() && self.runs_on_open().is_some()
    }

    pub(super) fn beside(&self) -> Self {
        Self {
            carrier: self.carrier,
            policy: self.policy.for_any_file(),
            choices: self.choices.beside(),
            ..Self::default()
        }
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
    /// Called by the carrier once, before the first page connection: the macro policy of this workbook and of every
    /// file opened in its place, and where the workbook now open came from.
    pub fn start_file_macros(&self, carrier: MacroCarrier, policy: MacroPolicy, origin: FileOrigin) -> Result<(), Refusal> {
        let mut state = self.state.borrow_mut();
        let desktop = matches!(state.host_profile.kind(), HostKind::Windows | HostKind::Linux | HostKind::Macos);
        if state.macros.carrier.is_some() || state.read_only || (carrier == MacroCarrier::Desktop && !desktop) {
            return Err(Refusal::PolicyRefused);
        }
        state.macros.carrier = Some(carrier);
        state.macros.set_policy(policy);
        let choice = {
            let session = state.session();
            let has_project = session.host().has_vba_project();
            state.choice_for(session.file_location(), origin, has_project, state.macros.choices.file.clone())
        };
        state.take_choice(choice);
        state.focus_scope();
        state.open_file_macros(origin);
        Ok(())
    }

    /// The level of the open workbook, and the default beside it.
    pub fn macro_policy(&self) -> MacroPolicy {
        self.state.borrow().macros.policy
    }

    /// The page may cancel or choose something else. Neither a matching name alone
    /// nor a page-supplied path confers the native file's origin.
    pub fn stage_desktop_file(&self, name: String, path: String, bytes: Vec<u8>, origin: FileOrigin) {
        self.state.borrow_mut().macros.pending = Some(NativeFile { name, path, bytes, origin });
    }

    /// The page of a window made with [`SkinHost::beside`] is there: the macros start that its workbook runs as it opens.
    /// They wait until no other macro does, so the program calls this once per tick, and its workbook becomes the active one. Whether they started now.
    pub fn start_with_page(&self) -> bool {
        {
            let Ok(mut state) = self.state.try_borrow_mut() else { return false };
            if state.macros.start == Start::AtOnce || state.runtime.macro_waits() || state.session.try_borrow_mut().is_err() {
                return false;
            }
            let waited = state.macros.waits_for_page();
            let start = std::mem::take(&mut state.macros.start);
            if !waited {
                return false;
            }
            // A workbook is the active one while it opens, also when a macro opened another after it.
            state.runtime.switch_workbook(state.workbook);
            state.run_as_opened();
            if start == Start::WithPageAndTells {
                state.announce_workbook();
            }
        }
        self.show_waiting_prompt();
        true
    }
}

impl State {
    /// What the pages know of the open workbook's macros and of what its formulas may reach.
    pub(super) fn macro_status(&self) -> Option<FileMacros> {
        let session = self.session();
        self.macros.status(if session.formulas_held() { session.host().formula_denials() } else { Vec::new() })
    }

    pub(super) fn open_file_macros(&mut self, origin: FileOrigin) {
        self.stop_project();
        self.macros.edited = false;
        self.macros.origin = origin;
        let has_project = self.session().host().has_vba_project();
        self.macros.has_project = has_project;
        self.hold_what_is_saved();
        self.macros.files = self.macros.page().then(Default::default);
        self.prepare_own_files();
        self.open_scope();
        self.session_mut().set_macros_disabled(true);
        self.run_as_opened();
        if self.macros.waits_for_page() {
            self.macros.start = Start::WithPageAndTells;
        } else {
            self.announce_workbook();
        }
    }

    /// A workbook that a macro opened or made comes on show for the first time. Its own level holds from now on, and its
    /// file's macros run as when a person opens it.
    pub(super) fn take_in_opened_by_macro(&mut self, project: Option<Rc<WorkbookEvents>>) {
        let place = self.session().file_location().map(str::to_owned);
        let has_project = self.session().host().has_vba_project();
        // A new workbook that was made from a file comes from where that file came from.
        let template = self.session().template_location().filter(|_| place.is_none()).map(str::to_owned);
        let (origin, file) = place.as_deref().or(template.as_deref())
            .map_or((FileOrigin::Local, None), |place| self.macros.choices.opened_file(place));
        let file = file.filter(|_| has_project && place.is_some()).map(|file| crate::file_fingerprint(&file));
        let choice = self.choice_for(place.as_deref(), origin, has_project, file);
        self.take_choice(choice);
        self.macros.origin = origin;
        self.macros.has_project = has_project;
        self.hold_what_is_saved();
        self.macros.files = self.macros.page().then(Default::default);
        self.prepare_file_session();
        if let Some(project) = project.filter(|project| project.runs_file_project()) {
            self.macros.installed = true;
            self.macros.grant = project.grant().cloned();
            self.macros.project = Some(project);
        } else if has_project {
            self.session_mut().set_macros_disabled(true);
            // A macro may open a workbook with its macros off (`Application.AutomationSecurity`). A person can still run them.
            if !self.runtime.was_opened_without_macros(self.workbook) {
                self.run_as_opened();
            }
        }
    }

    /// This workbook is not on show, and the default macro security went below what it runs at: its macros end now. What
    /// it may run at the new level starts when it comes on show.
    pub(super) fn end_macros_above_level(&mut self) {
        let level = self.macros.mode();
        self.end_project_for(level);
    }

    /// Runs the file's project when the level in force says so. What goes wrong is in the workbook's macro status.
    fn run_as_opened(&mut self) {
        if self.macros.start == Start::AtOnce && self.macros.has_project && let Some(level) = self.macros.runs_on_open() {
            let grant = ProjectGrant::trust_all(self.macros.policy.trust_source(), level);
            if let Err(why) = self.install_file_macros(grant) {
                self.macros.error = Some(why);
            }
        }
    }

    /// Tell the add-ins of this program that the workbook is open. A file's own project, when it runs, told them
    /// after its Workbook_Open.
    fn announce_workbook(&mut self) {
        if !self.macros.page() || self.macros.project.is_some() {
            return;
        }
        let mut session = self.session_mut();
        // A new workbook has a name such as Book1, without a folder or an extension.
        if std::path::Path::new(session.file_full_name()).extension().is_some() {
            session.notify_workbook_open();
        } else {
            session.notify_new_workbook();
        }
    }

    /// The level in force is another one than `before`: the project that ran ends, and at the new level it starts as when
    /// the workbook opens. In a page only the person's word on this file starts it: under the page's default level its
    /// macros run one by one, after the person read them.
    pub(super) fn follow_level(&mut self, before: MacroSecurity) {
        let level = self.macros.mode();
        let chosen_in_page = self.macros.page() && self.macros.policy.own().is_some();
        let starts = chosen_in_page && !self.macros.installed && self.macros.runs_on_open().is_some();
        if level == before && !starts {
            // The pages show another choice, and a macro reviewed before it is reviewed again.
            self.macros.epoch += 1;
            return;
        }
        self.end_project_for(level);
        if self.macros.desktop() || chosen_in_page {
            self.run_as_opened();
        }
    }

    /// The person decided about the workbook as it is now: its formulas reach what its level allows.
    fn allow_formulas(&mut self) {
        let mut session = self.session_mut();
        if session.lift_formula_limit() {
            session.dispatch(calc_host::SkinIntent::Calculate {
                scope: calc_host::CalcScope::Workbook,
                selection: calc_host::EvalSelection::ForceAll,
            });
        }
        drop(session);
        self.macros.epoch += 1;
    }

    /// The project that ran ends, and the workbook's formulas reach what `level` allows.
    fn end_project_for(&mut self, level: MacroSecurity) {
        self.session_mut().set_macros_disabled(true);
        if self.macros.installed {
            let functions = self.external_functions.clone().unwrap_or_default();
            let mut session = self.session_mut();
            session.set_workbook_event_handler(None);
            session.set_project_functions(None);
            session.set_user_functions(functions);
        }
        self.stop_project();
        self.open_scope();
        // Formulas are code: the workbook's outside-reach routes follow the level before any
        // macro runs, as in the worker (GUARDED_EXECUTION 4.1).
        let mut session = self.session_mut();
        session.set_formula_policy(calc_host::FormulaPolicy::for_workbook_level(level));
        session.lift_formula_limit();
    }

    /// Starts the running project anew under the same grant, with the files as the person now chose them.
    pub(super) fn restart_file_macros(&mut self) -> Result<(), String> {
        let grant = self.macros.grant.clone();
        self.prepare_own_files();
        self.stop_project();
        self.open_scope();
        grant.map_or(Ok(()), |grant| self.install_file_macros(grant))
    }

    /// Forget the running project and what it registered with the application.
    fn stop_project(&mut self) {
        self.macros.reset_project();
        if self.macros.scope.take().is_some() {
            self.runtime.retire_project(self.workbook);
        }
    }

    /// Whether other workbooks' macros reach this one through the runtime: in a page, and in a program whose window
    /// shows one of several.
    fn has_scope(&self) -> bool {
        self.macros.page() || self.macros.desktop() && self.shelf.knows_others()
    }

    /// Give the workbook a VBA scope of its own in the runtime, before any project of its file runs, so the macros of an
    /// add-in or of another workbook find it (dc-5rokn). The scope holds none of the file's code.
    fn open_scope(&mut self) {
        if !self.has_scope() {
            return;
        }
        let plain = {
            let held = self.session();
            let name = held.file_full_name().to_owned();
            let placement = self.placement();
            calc_host_vba::prepare_plain_workbook(&placement, held.host(), &name, MACRO_STEPS, None)
        };
        match plain {
            Ok(plain) => self.set_scope(plain),
            Err(why) => self.macros.error = Some(why),
        }
    }

    /// [`Self::open_scope`] for workbook `id`, which a person opened and which isn't on show yet. Then it gets one of its
    /// own in this one's place.
    pub(crate) fn scope_of_opened(&self, id: u64, session: &Rc<RefCell<calc_host::HostSession>>) {
        if !self.has_scope() {
            return;
        }
        let plain = {
            let held = session.borrow();
            let placement = calc_host_vba::Placement::in_runtime(&self.runtime, id);
            calc_host_vba::prepare_plain_workbook(&placement, held.host(), held.file_full_name(), MACRO_STEPS, None)
        };
        if let Ok(plain) = plain {
            plain.adopt_shared(session.clone(), false);
            plain.wait_for_page();
        }
    }

    /// The runtime reaches this workbook through `project` from now on.
    fn set_scope(&mut self, project: Rc<WorkbookEvents>) {
        if self.has_scope() {
            project.adopt_shared(self.session.clone(), false);
            project.wait_for_page();
            self.macros.scope = Some(project);
        }
    }

    /// The person acts in this workbook's page: its workbook is the application's active one.
    pub(super) fn focus_scope(&self) {
        if self.macros.page() && !self.shelf.follows() {
            self.runtime.activate_workbook(self.workbook);
        }
    }

    /// Runs the file's project. When DNA Calc can't, its functions exist all the same, so their calls are refused
    /// and not #NAME?.
    fn install_file_macros(&mut self, grant: ProjectGrant) -> Result<(), String> {
        self.session_mut().set_macros_disabled(false);
        self.run_file_project(grant)
    }

    fn run_file_project(&mut self, grant: ProjectGrant) -> Result<(), String> {
        if let Some(Err(why)) = &self.macros.own_files {
            return Err(why.clone());
        }
        let before = self.stamp();
        let project = {
            let session = self.session();
            let host = session.host();
            let name = host.model().definitions().workbook_name().unwrap_or("Book1");
            calc_host_vba::prepare_file_project_with_events(
                &self.placement(),
                &grant, host, name, MACRO_STEPS, None, session.workbook_events_enabled(),
            ).map_err(|why| why.to_string())?.ok_or("This workbook has no VBA project.")?
        };
        let mut functions = self.external_functions.clone().unwrap_or_default();
        functions.put_over(&project.functions())?;
        // The prompts of its events go to the page, the first of them as it opens.
        project.wait_for_page();
        self.macros.project = Some(project.clone());
        self.macros.grant = Some(grant);
        self.macros.installed = true;
        self.macros.epoch += 1;
        self.set_scope(project.clone());
        let mut recalculate = false;
        let error = {
            let mut session = self.session_mut();
            project.install_with_registry(&mut session, functions);
            let prior = session.workbook_event_failures().failures.last().map(|failure| failure.sequence);
            session.notify_workbook_open();
            if session.calc_mode() != calc_host::CalcMode::Manual {
                // The project's functions cannot run while its code waits at a prompt.
                recalculate = self.runtime.macro_waits();
                if !recalculate {
                    session.dispatch(calc_host::SkinIntent::Recalculate);
                }
            }
            session.workbook_event_failures().failures.last()
                .filter(|failure| Some(failure.sequence) != prior)
                .map(|failure| failure.reason.clone())
        };
        self.macros.error = error;
        self.macros.recalculate = recalculate;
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
    if state.macros.page() {
        return vec![MacroSecurity::Off, MacroSecurity::Guarded];
    }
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
        if state.macros.policy.default_level() != mode {
            let before = state.macros.mode();
            state.macros.policy.choose(mode).map_err(invalid)?;
            state.hold_what_is_saved();
            state.follow_level(before);
            state.lower_other_workbooks();
        }
        Ok(())
    }

    /// The person's own level for the open workbook, or `None` for the default.
    pub(super) fn choose_workbook_macros(
        &self,
        state: &mut State,
        workbook: WorkbookId,
        level: Option<MacroSecurity>,
        unblock: bool,
    ) -> Result<(), Refusal> {
        self.check_macro_operator(state)?;
        if state.stamp().workbook != workbook {
            return Err(Refusal::PolicyRefused);
        }
        let Some(status) = state.macro_status() else { return Err(Refusal::PolicyRefused) };
        // The level stays as it is: the person allows what a Guarded macro put in the formulas.
        let allows = !status.held_formulas.is_empty() && level == state.macros.policy.own();
        let levels = state.macros.own_levels();
        if allows && levels.is_empty() {
            state.allow_formulas();
            return Ok(());
        }
        if levels.is_empty() || level.is_some_and(|level| !levels.contains(&level)) {
            return Err(invalid("This program does not take a level for one workbook."));
        }
        // An unblocked file can do everything its person can, so the person has to hear where it came from first.
        if let Some(block) = state.macros.origin.block().filter(|_| level == Some(MacroSecurity::Unguarded) && !unblock) {
            return Err(invalid(block.to_string()));
        }
        let before = state.macros.mode();
        state.macros.policy.choose_own(level).map_err(invalid)?;
        let kept = state.keep_level(level);
        state.follow_level(before);
        state.allow_formulas();
        if let Err(why) = kept {
            state.macros.error = Some(format!("The choice holds until you close the workbook. {why}"));
        }
        Ok(())
    }

    pub(super) fn enable_file_macros(&self, state: &mut State, workbook: WorkbookId) -> Result<(), Refusal> {
        self.check_macro_operator(state)?;
        let Some(carrier) = state.macros.carrier else { return Err(Refusal::PolicyRefused) };
        let level = match carrier {
            MacroCarrier::Desktop => MacroSecurity::Unguarded,
            MacroCarrier::Page => MacroSecurity::Guarded,
        };
        if state.stamp().workbook != workbook || !state.macros.has_project || state.macros.policy.pinned().is_some() {
            return Err(Refusal::PolicyRefused);
        }
        if state.macros.installed {
            return Ok(());
        }
        if carrier == MacroCarrier::Desktop && state.macros.mode() != MacroSecurity::Off {
            return Err(Refusal::PolicyRefused);
        }
        self.choose_workbook_macros(state, workbook, Some(level), false)
    }

    pub(super) fn check_macro_operator(&self, state: &State) -> Result<(), Refusal> {
        if !matches!(self.origin, Origin::User { .. }) {
            return Err(Refusal::PolicyRefused);
        }
        self.check_write(state)
    }

    /// The person's word on macros that read and change macro code.
    pub(super) fn allow_macro_code(&self, state: &State, allowed: bool) -> Result<(), Refusal> {
        if !matches!(self.origin, Origin::User { .. }) || !modes(state).contains(&MacroSecurity::Unguarded) {
            return Err(Refusal::PolicyRefused);
        }
        state.runtime.set_macro_code_access(allowed);
        Ok(())
    }

    pub(super) fn review_macro(&self, procedure: Option<String>) -> Result<MacroReview, Refusal> {
        self.host.borrow_mut().follow_changed_code();
        let state = self.host.borrow();
        if !matches!(self.origin, Origin::User { .. }) {
            return Err(Refusal::PolicyRefused);
        }
        let mut local = self.local.borrow_mut();
        let pending = &mut local.macro_review;
        pending.current = None;
        let mode = state.macros.mode();
        let reach = match mode {
            MacroSecurity::Off if !state.macros.installed => vec!["VBA execution is disabled.".into()],
            MacroSecurity::Off | MacroSecurity::Guarded => vec![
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
            policy: state.macros.policy,
            available_modes: if state.macros.policy.pinned().is_some() { vec![] } else { modes(&state) },
            procedure: procedure.clone(),
            module_source: None,
            reach,
            grants: Vec::new(),
            blocked: None,
            approval: None,
            code_access: modes(&state).contains(&MacroSecurity::Unguarded).then(|| state.runtime.macro_code_access()),
            macros: calc_host_vba::file_macro_names(state.session().host()).unwrap_or_default(),
        };
        let Some(mut procedure) = procedure else {
            return Ok(review);
        };
        // Excel takes the macro's name alone where only one has it.
        if !procedure.contains('.') {
            let mut named = review.macros.iter().filter(|name| name.split_once('.').is_some_and(|(_, own)| own.eq_ignore_ascii_case(&procedure)));
            if let (Some(one), None) = (named.next(), named.next()) {
                procedure = one.clone();
                review.procedure = Some(procedure.clone());
            }
        }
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
        } else if let Some(origin) = state.macros.denied_origin() {
            Some(format!("{origin}."))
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

    /// Whether the person's Undo is a macro's `Application.OnUndo` command: one is registered and nothing the
    /// person did since is waiting to be undone first. The run that registered it may have left its own step.
    pub(super) fn custom_undo_is_next(&self, state: &State) -> bool {
        if !matches!(self.origin, Origin::User { .. }) || state.runtime.custom_undo_label().is_none() {
            return false;
        }
        let session = state.session();
        session.history_depth().0 == 0
            || session.skin_entry_for_restore(false).is_some_and(|entry| matches!(entry.origin, Origin::Macro { .. }))
    }

    /// Run the registered Undo command once. What it wrote before a failure stays, as in Excel.
    pub(super) fn run_custom_undo(&self, state: &mut State) -> Result<Stamp, Refusal> {
        let before = state.stamp();
        let outcome = state.runtime.run_custom_undo();
        self.local.borrow_mut().macro_ended = true;
        if state.selection_moved() {
            state.update_selection(SelectionCause::History);
        }
        state.record_touch(before, None, Vec::new());
        state.record_calculation(before, None);
        outcome.map(|_| state.stamp()).map_err(|error| invalid(error.description().to_string()))
    }

    /// Run the reviewed macro. With `later`, the number of a request whose reply can come later, the run may pause
    /// at a prompt: `None` then, and [`Connection::next_packets`] has the reply when it ends.
    pub(super) fn run_macro(&self, state: &mut State, id: u64, later: Option<u64>) -> Result<Option<MacroRun>, Refusal> {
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
                &state.placement(),
                &grant, host, name, MACRO_STEPS, None, false,
            )
            .map_err(|error| invalid(error.to_string()))?
            .ok_or_else(|| invalid("This workbook has no VBA project."))?;
            project
            };
            state.macros.project = Some(project.clone());
            state.set_scope(project.clone());
            project
        };
        let run = format!("{}:{id}", self.id);
        let later = later.filter(|_| self.agreement.borrow().as_ref().is_some_and(|agreed| agreed.has(SURFACES)));
        let (receipt, view_requests) = if let Some(request) = later {
            let application = state.runtime.begin_pausable_macro();
            let history = state.session_mut().begin_macro_history();
            let progress = project.run_procedure_waiting(&mut state.session_mut(), &approval.procedure);
            let start = MacroStart {
                state: Rc::downgrade(&self.host),
                connection: Some(self.id),
                request: Some(request),
                project,
                run,
                procedure: approval.procedure,
                history,
                application,
                application_input: false,
                asked_at: before,
                turns: Default::default(),
            };
            match state.advance_macro(start, progress, before) {
                Some(finished) => finished,
                None => return Ok(None),
            }
        } else {
            let (record, views) = state.session_mut().with_macro_history(run, &approval.procedure, |session| {
                project.run_procedure_with_views(session, &approval.procedure)
            });
            (state.macro_receipt(&project, record, before), views)
        };
        {
            let mut local = self.local.borrow_mut();
            local.macro_ended = true;
            local.macro_views.extend(view_requests);
        }
        Ok(Some(receipt))
    }
}

impl State {
    /// What a finished run is reported as, with the page brought up to what it did since `before`.
    pub(super) fn macro_receipt(&mut self, project: &WorkbookEvents, result: InvocationRecord, before: Stamp) -> MacroRun {
        // An output needs a carrier that can display and deliver the file. No export is
        // delivered by the skin carrier as a side effect of confirming a macro review.
        let outputs = project.take_output_files();
        self.record_macro_changes(before, &result.entry);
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
        MacroRun {
            stamp: self.stamp(),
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
            missing: result.missing,
            explanation: result.outside_failure.map(|call| call.to_string()),
        }
    }
}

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
    /// Runs the workbook's macros as they are now, after a macro changed them (`Workbook.VBProject`).
    pub(super) fn follow_changed_code(&mut self) {
        let revision = self.runtime.code_revision(self.workbook);
        if revision == self.macros.code_revision || self.macros.debugging || self.runtime.macro_waits() {
            return;
        }
        self.macros.code_revision = revision;
        // The new project makes the controls on the sheets again, from what they keep.
        self.session_mut().keep_controls();
        let has_project = self.session().host().has_vba_project();
        self.macros.has_project = has_project;
        self.macros.epoch += 1;
        let grant = match &self.macros.grant {
            Some(grant) if self.macros.installed => grant.clone(),
            None if self.macros.has_project && self.runtime.code_is_written(self.workbook) => {
                let Some(policy) = self.macros.runs_on_open().filter(|_| !self.macros.page()) else { return };
                ProjectGrant::trust_all(self.macros.policy.trust_source(), policy)
            }
            _ => {
                // The page runs one macro at a time, each from the project as it is.
                self.macros.project = None;
                return;
            }
        };
        let started = self.prepare_file_project(&grant, false).and_then(|project| self.replace_file_project(project));
        self.macros.error = started.err();
        if self.macros.error.is_none() {
            self.macros.grant = Some(grant);
            self.macros.installed = true;
            self.runtime.code_renewed(self.workbook);
        }
    }

    /// The file's project as it now stands (with the edits the debugger took), compiled to run or,
    /// with `debug`, for the VBA debugger (VM3 with a source map).
    fn prepare_file_project(&self, grant: &ProjectGrant, debug: bool) -> Result<Rc<WorkbookEvents>, String> {
        let held = self.session();
        let host = held.host();
        let name = host.model().definitions().workbook_name().unwrap_or("Book1");
        let placement = self.placement();
        let events = held.workbook_events_enabled();
        let prepared = if debug {
            calc_host_vba::prepare_file_project_for_debugging(&placement, grant, host, name, MACRO_STEPS, events)
        } else {
            calc_host_vba::prepare_file_project_with_events(&placement, grant, host, name, MACRO_STEPS, None, events)
        };
        prepared.map_err(|why| why.to_string())?.ok_or_else(|| "This workbook has no VBA project.".to_owned())
    }

    /// Installs a prepared project in place of the running one, with the same functions beside the
    /// application's add-ins'. No event is raised and nothing recalculates.
    fn replace_file_project(&mut self, project: Rc<WorkbookEvents>) -> Result<(), String> {
        let mut functions = self.external_functions.clone().unwrap_or_default();
        functions.put_over(&project.functions())?;
        project.wait_for_page();
        self.macros.project = Some(project.clone());
        self.set_scope(project.clone());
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

    /// Writes the workbook's VBA project as it now stands to the new folder `folder`, for an editor:
    /// its `.basproj` file, or `None` without a project. It reads the project only, so it needs no
    /// permission to run macros.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_macros(&self, folder: &std::path::Path) -> Result<Option<std::path::PathBuf>, String> {
        let state = self.state.try_borrow().map_err(|_| "The workbook is busy".to_owned())?;
        let held = state.session();
        calc_host_vba::export_file_project(held.host(), folder).map_err(|why| why.to_string())
    }

    /// Takes the text an editor gives a module's file in the folder [`Self::export_macros`] wrote
    /// into the workbook's VBA project (`calc_host_vba::take_editor_text`). The workbook has changes
    /// to save; the running macros are the old ones until [`Self::restart_macros`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn take_macro_text(&self, module: &str, text: &str) -> Result<(), String> {
        let mut state = self.state.try_borrow_mut().map_err(|_| "The workbook is busy".to_owned())?;
        calc_host_vba::take_editor_text(&mut state.session_mut(), module, text).map_err(|why| why.to_string())?;
        state.macros.edited = true;
        Ok(())
    }

    /// Takes the whole project in that folder, by its `.basproj` file, after an editor changed which
    /// modules it has (`calc_host_vba::take_project_folder`).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn take_macro_folder(&self, basproj: &std::path::Path) -> Result<(), String> {
        let mut state = self.state.try_borrow_mut().map_err(|_| "The workbook is busy".to_owned())?;
        calc_host_vba::take_project_folder(&mut state.session_mut(), basproj).map_err(|why| why.to_string())?;
        state.macros.edited = true;
        Ok(())
    }

    /// After an editor's edits ([`Self::take_macro_text`]): the project is compiled again and
    /// installed, when the person let the file's macros run. It gives no permission itself. As after
    /// the VBE's Reset, module-level and Static variables start empty; no event is raised and
    /// nothing recalculates. Not while debugging, where the debugger takes edits.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn restart_macros(&self) -> Result<(), String> {
        let mut state = self.state.try_borrow_mut().map_err(|_| "The workbook is busy".to_owned())?;
        if state.macros.debugging || !state.macros.installed {
            return Ok(());
        }
        let grant = state.macros.grant.clone().ok_or("the project has no grant")?;
        let project = state.prepare_file_project(&grant, false)?;
        state.replace_file_project(project)
    }

    /// The file's project, when one runs: the program asks it where VBA stopped.
    pub fn running_project(&self) -> Option<RunningProject> {
        let state = self.state.try_borrow().ok()?;
        state.macros.project.clone().map(RunningProject)
    }
}
