//! What a person chose for one workbook on this computer (dc-15dk, dc-hsa5.12): how far its macros reach, and Windows
//! compatibility in a program off Windows. The program keeps both by the workbook's file, and a file never chooses for
//! itself. The level holds for the file as it was: when something other than DNA Calc has changed it, the level is no
//! longer the person's word on what is in it.

use crate::{Connection, MacroCarrier, SkinHost, State, invalid};
use calc_host::FileWritten;
use calc_host_vba::{FileOrigin, MacroBlock};
use calc_skin::{MacroPolicy, MacroSecurity, Refusal, WorkbookId};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What is kept for one workbook's file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkbookChoice {
    /// `None`: the default holds.
    pub security: Option<MacroSecurity>,
    /// [`file_fingerprint`] of the file that `security` was chosen for, or as DNA Calc saved it since.
    pub fingerprint: Option<String>,
    pub windows_compatibility: bool,
    /// The file was saved with what a Guarded macro put in it, and the person has not decided about that
    /// ([`calc_host::HostSession::formulas_limited`]).
    pub formulas_limited: bool,
}

impl WorkbookChoice {
    /// Whether there is nothing to keep.
    pub fn is_empty(&self) -> bool {
        self.security.is_none() && !self.windows_compatibility && !self.formulas_limited
    }
}

/// Whether a person has Windows compatibility to choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowsCompatibility {
    /// The program runs on Windows.
    NoChoice,
    PerWorkbook,
    /// `--windows-compatibility`: on for every workbook of this run.
    Always,
}

/// Where the program keeps the choices, by the workbook's full path.
pub trait WorkbookChoices {
    fn windows_compatibility(&self) -> WindowsCompatibility;
    fn read(&self, workbook: &str) -> WorkbookChoice;
    /// A choice that says nothing leaves nothing behind.
    fn keep(&self, workbook: &str, choice: &WorkbookChoice) -> Result<(), String>;
    /// Where the file of a workbook that a macro opened came from, and what it holds. A program that cannot tell
    /// leaves the default macro security away from the file's VBA code.
    fn file(&self, _workbook: &str) -> (FileOrigin, Option<Vec<u8>>) {
        (FileOrigin::Unknown, None)
    }
}

/// SHA-256 of a whole file, as the choice for it is kept with.
pub fn file_fingerprint(file: &[u8]) -> String {
    Sha256::digest(file).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The person's level for a file that holds `now`, and the level that no longer holds because the file changed. A change
/// never raises the level: one that is no higher than what the file gets by default stays.
pub fn level_of_changed_file(
    kept: Option<MacroSecurity>,
    fingerprint: Option<&str>,
    now: &str,
    default: MacroSecurity,
) -> (Option<MacroSecurity>, Option<MacroSecurity>) {
    match kept {
        Some(level) if level > default && fingerprint != Some(now) => (None, Some(level)),
        kept => (kept, None),
    }
}

/// The choice for the open workbook, which goes on being kept as its file is written.
#[derive(Default)]
struct Kept {
    record: Option<Rc<dyn WorkbookChoices>>,
    choice: WorkbookChoice,
    /// The default does not reach this file because of where it came from. Saving loses that mark, so the file that
    /// DNA Calc writes is kept as Off.
    held: bool,
}

impl Kept {
    fn keep(&self, place: &str) -> Result<(), String> {
        self.record.as_ref().map_or(Ok(()), |record| record.keep(place, &self.choice))
    }

    fn written(&mut self, place: &str, file: &[u8], formulas_held: bool) {
        self.choice.formulas_limited = formulas_held;
        if self.held && self.choice.security.is_none() {
            self.choice.security = Some(MacroSecurity::Off);
        }
        self.choice.fingerprint = self.choice.security.map(|_| file_fingerprint(file));
        if let Err(why) = self.keep(place) {
            eprintln!("What was chosen for {place} is not remembered: {why}");
        }
    }
}

/// The part of the macro session that holds the person's choices.
#[derive(Default)]
pub(crate) struct Choices {
    kept: Rc<RefCell<Kept>>,
    /// The fingerprint of the open workbook's file, when it has VBA code.
    pub(crate) file: Option<String>,
    /// The level that a change of the file ended.
    pub(crate) changed: Option<MacroSecurity>,
    /// Windows compatibility of the open workbook.
    pub(crate) windows: bool,
    /// The program's default macro security now, for the files that macros open. `None` before it is known.
    pub(crate) default: Rc<Cell<Option<MacroPolicy>>>,
}

/// What [`State::choice_for`] found out about a file before it becomes the open workbook.
pub(crate) struct ChoiceForFile {
    pub(crate) policy: MacroPolicy,
    choice: WorkbookChoice,
    file: Option<String>,
    changed: Option<MacroSecurity>,
    windows: bool,
}

impl ChoiceForFile {
    /// Gives the session of this file the reach that its formulas may have.
    pub(crate) fn limit_formulas(&self, session: &mut calc_host::HostSession) {
        session.set_formula_policy(calc_host::FormulaPolicy::for_workbook_level(self.policy.level()));
        if self.choice.formulas_limited {
            session.limit_formulas();
        }
    }
}

impl Choices {
    /// For a workbook that has no choices yet, kept where this one's are.
    pub(crate) fn beside(&self) -> Self {
        let kept = Kept { record: self.kept.borrow().record.clone(), ..Kept::default() };
        Self { kept: Rc::new(RefCell::new(kept)), default: self.default.clone(), ..Self::default() }
    }

    /// The place and content of a file that a macro opened, as the program finds them.
    pub(crate) fn opened_file(&self, place: &str) -> (FileOrigin, Option<Vec<u8>>) {
        let record = self.kept.borrow().record.clone();
        record.map_or((FileOrigin::Unknown, None), |record| record.file(place))
    }

    /// What the macros of a file that a macro opens may do: what they may when a person opens it.
    #[cfg(not(target_arch = "wasm32"))]
    fn opened_macros(&self) -> Rc<calc_host_vba::OpenedMacros> {
        let (record, default) = (self.kept.borrow().record.clone(), self.default.clone());
        Rc::new(move |place| {
            let (origin, file) = record.as_ref().map_or((FileOrigin::Unknown, None), |record| record.file(place));
            let file = file.map(|file| file_fingerprint(&file));
            let choice = choice_in(default.get()?, true, record.as_deref(), Some(place), origin, true, file);
            let level = choice.policy.runs_on_open()?;
            let files = own_files(Some(place), choice.windows).ok()?;
            let grant = calc_host_vba::ProjectGrant::trust_all(choice.policy.trust_source(), level);
            Some((grant, calc_vba::LoadContext::default().with_files(files)))
        })
    }

    pub(crate) fn windows_offered(&self) -> bool {
        let kept = self.kept.borrow();
        kept.record.as_ref().is_some_and(|record| record.windows_compatibility() != WindowsCompatibility::NoChoice)
    }

    /// Hears of the files that DNA Calc writes for the open workbook.
    pub(crate) fn listener(&self) -> FileWritten {
        let kept = self.kept.clone();
        Rc::new(move |place, file, held| kept.borrow_mut().written(place, file, held))
    }
}

impl SkinHost {
    /// Where the program keeps what the person chooses for a workbook, and the open workbook's file as it was read.
    /// Called before [`SkinHost::start_file_macros`].
    pub fn remember_choices(&self, record: Rc<dyn WorkbookChoices>, file: Option<&[u8]>) {
        let choices = &mut self.state.borrow_mut().macros.choices;
        choices.kept.borrow_mut().record = Some(record);
        choices.file = file.map(file_fingerprint);
    }
}

/// See [`State::choice_for`]: `default` is the program's macro security, and `record` where it keeps the choices.
fn choice_in(
    default: MacroPolicy, desktop: bool, record: Option<&dyn WorkbookChoices>, place: Option<&str>, origin: FileOrigin,
    has_project: bool, file: Option<String>,
) -> ChoiceForFile {
    let mut choice = record.zip(place).map(|(record, place)| record.read(place)).unwrap_or_default();
    let windows = match record.map(|record| record.windows_compatibility()) {
        Some(WindowsCompatibility::Always) => true,
        Some(WindowsCompatibility::PerWorkbook) => choice.windows_compatibility,
        Some(WindowsCompatibility::NoChoice) | None => false,
    };
    let now = file.as_deref().unwrap_or_default();
    // Formulas alone reach outside a workbook too, at Unguarded.
    let held = desktop && match origin.block() {
        None => false,
        Some(MacroBlock::Unknown) => has_project,
        Some(_) => true,
    };
    // What this file gets without a choice: a new download in the place of a trusted file does not start either.
    let undecided = default.for_file(None, held).level();
    let (own, changed) = level_of_changed_file(choice.security, choice.fingerprint.as_deref(), now, undecided);
    choice.security = own;
    ChoiceForFile { policy: default.for_file(own, held), choice, file, changed, windows }
}

/// The files that the macros of the workbook at `place` reach.
#[cfg(not(target_arch = "wasm32"))]
fn own_files(place: Option<&str>, windows_compatibility: bool) -> Result<calc_host_vba::files::FileSession, String> {
    let workbook = place.map(std::path::Path::new).filter(|path| path.is_absolute());
    let files = calc_host_vba::macro_files::MacroFiles { workbook, windows_compatibility, ..Default::default() };
    files.plan().and_then(|plan| plan.open_for_program())
}

impl State {
    /// The level of a file that is about to be the open workbook. `file` is its fingerprint, when the file is known.
    pub(crate) fn choice_for(&self, place: Option<&str>, origin: FileOrigin, has_project: bool, file: Option<String>) -> ChoiceForFile {
        let default = self.macros.policy().for_any_file();
        choice_in(default, self.macros.desktop(), self.macros.choices.kept.borrow().record.as_deref(), place, origin, has_project, file)
    }

    /// The file is the open workbook now.
    pub(crate) fn take_choice(&mut self, of: ChoiceForFile) {
        of.limit_formulas(&mut self.session_mut());
        self.macros.set_policy(of.policy);
        let choices = &mut self.macros.choices;
        let record = choices.kept.borrow_mut().record.take();
        // A new cell: what the workbook before it writes no longer counts for this one.
        choices.kept = Rc::new(RefCell::new(Kept { record, choice: of.choice, held: false }));
        choices.file = of.file;
        choices.changed = of.changed;
        choices.windows = of.windows;
        let listener = choices.listener();
        self.session_mut().on_file_written(Some(listener));
    }

    /// Whether the file that DNA Calc writes for this workbook has to be kept as Off.
    pub(crate) fn hold_what_is_saved(&self) {
        let matters = self.macro_status().is_some();
        self.macros.choices.kept.borrow_mut().held = self.macros.policy().held() && matters;
    }

    /// Keeps the person's level for the open workbook. One that has no file yet is kept when it is saved.
    pub(crate) fn keep_level(&mut self, level: Option<MacroSecurity>) -> Result<(), String> {
        let place = self.session().file_location().map(str::to_owned);
        self.hold_what_is_saved();
        let choices = &mut self.macros.choices;
        choices.changed = None;
        let mut kept = choices.kept.borrow_mut();
        kept.choice.security = level;
        kept.choice.formulas_limited = false;
        kept.choice.fingerprint = level.and(choices.file.clone());
        place.map_or(Ok(()), |place| kept.keep(&place))
    }

    /// The files of the workbook's macros in a program on this computer, as the person's choice names them.
    pub(crate) fn prepare_own_files(&mut self) {
        self.prepare_file_session();
        #[cfg(not(target_arch = "wasm32"))]
        if self.macros.desktop() {
            if let Some(Ok(files)) = &self.macros.own_files {
                let folder = files.default_directory();
                self.session_mut().set_default_file_path(folder);
            }
        }
        if self.macros.desktop() || self.shelf.knows_others() {
            // Macros make and open further workbooks. The files of these are read and written with the rights of the
            // macro that names them; an add-in's own code gets no files here. An opened file's own macros run at that
            // file's level, on a page not before its person read them.
            #[cfg(target_arch = "wasm32")]
            let opened = None;
            #[cfg(not(target_arch = "wasm32"))]
            let opened = self.macros.desktop().then(|| self.macros.choices.opened_macros());
            calc_host_vba::install_application_with(&self.runtime, calc_host_vba::ApplicationOptions {
                max_steps: calc_host_vba::MACRO_STEPS,
                backend: None,
                loader: None,
                saver: None,
                grant: None,
                context: self.placement().context().clone(),
            }, opened);
        }
    }

    /// The files that the macros of the workbook on show reach.
    pub(crate) fn prepare_file_session(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.macros.desktop() {
            let location = self.session().file_location().map(str::to_owned);
            self.macros.own_files = Some(own_files(location.as_deref(), self.macros.choices.windows));
        }
    }
}

impl Connection {
    /// The person's choice. Macros that run start again, because the paths they hold would no longer be right.
    pub(crate) fn choose_windows_compatibility(&self, state: &mut State, workbook: WorkbookId, on: bool) -> Result<(), Refusal> {
        self.check_macro_operator(state)?;
        let offered = state.macros.choices.kept.borrow().record.as_ref().map(|record| record.windows_compatibility());
        match offered {
            Some(WindowsCompatibility::PerWorkbook) => {}
            Some(WindowsCompatibility::Always) => {
                return Err(invalid("DNA Calc was started with --windows-compatibility, which holds for every workbook of this run."));
            }
            _ => return Err(invalid("Windows compatibility is a choice of the DNA Calc programs for Linux and macOS.")),
        }
        if state.stamp().workbook != workbook {
            return Err(Refusal::PolicyRefused);
        }
        if state.macros.choices.windows == on {
            return Ok(());
        }
        let place = state.session().file_location().map(str::to_owned)
            .ok_or_else(|| invalid("Save the workbook first: the choice is kept for its file."))?;
        {
            let mut kept = state.macros.choices.kept.borrow_mut();
            kept.choice.windows_compatibility = on;
            if let Err(why) = kept.keep(&place) {
                kept.choice.windows_compatibility = !on;
                return Err(invalid(why));
            }
        }
        state.macros.choices.windows = on;
        state.restart_file_macros().map_err(invalid)
    }
}
