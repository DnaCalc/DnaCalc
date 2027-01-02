//! The macros that Excel runs at a key, at a time or after a calculation. Each is a name, looked up when it is to run:
//! first in the workbook that registered it, then among the commands of the loaded add-ins (dc-17spk.17).
//! VBA's `Application.OnKey`, `OnTime` and `OnCalculate` and the C API's `xlcOnKey`, `xlcOnTime` and `xlcOnRecalc` all
//! come here.
use super::{HostRuntime, Reply, WorkbookAutomation, book_name};
use super::shortcut::canonical_key;
use crate::{HostSession, WorkbookEventObserver};
use calc_object_model::{AutoError, AutoValue, Call, ObjectRef, geometry};
use calc_value::{CalcValue, SheetId, workbook_names_equal};
use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

/// The commands that the program's loaded add-ins registered.
pub trait AddinCommands {
    /// Whether an add-in registered `name`, in any case.
    fn knows(&self, name: &str) -> bool;
    /// Run it on the active workbook, now or as soon as the program has time.
    fn run(&self, name: &str) -> Result<(), String>;
}

/// Calls what a loaded add-in registered under a name, a command or a function, now. `None` when none has that name.
pub type CallAddin = Rc<dyn Fn(&str, &[CalcValue]) -> Option<Result<CalcValue, String>>>;

/// The owner of a macro that belongs to no workbook: an add-in's command.
pub(super) use calc_object_model::command_bars::NO_WORKBOOK;

/// Loads the XLL at a path as far as its macro security allows, and says whether it is loaded.
pub type LoadAddin = Rc<dyn Fn(&str) -> Result<bool, String>>;

#[derive(Default)]
pub(super) struct RegisteredMacros {
    commands: RefCell<Option<Rc<dyn AddinCommands>>>,
    call: RefCell<Option<CallAddin>>,
    load: RefCell<Option<LoadAddin>>,
    after_calculation: RefCell<Vec<AfterCalculation>>,
    /// The macros that wait to run because of what the person did. For a calculation Excel runs one.
    due: RefCell<VecDeque<(Moment, u64, String)>>,
    /// Keys and command bar buttons that the person pressed, until the program runs their macros.
    pressed: RefCell<VecDeque<Pressed>>,
    dialog_box: RefCell<Option<crate::c_api_macros::DialogScreen>>,
    message_box: RefCell<Option<calc_object_model::addin_calls::ShowMessage>>,
    missing: RefCell<Missing>,
}

/// What a person pressed to run a macro.
pub(super) enum Pressed {
    Key(String),
    /// A command bar's button, and the opening of the shortcut menu that it was in.
    Button { token: u64, opening: Option<u64> },
    /// A button or a drawing on a sheet, whose macro is this command of an add-in.
    Object(String),
}

/// Excel's commands that an add-in called and DNA Calc does not have: all, and those nobody was told of yet.
#[derive(Default)]
struct Missing {
    all: BTreeSet<String>,
    new: Vec<String>,
}

/// What a macro waits for that a property of the application, a workbook or a sheet names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Moment {
    Calculation,
    SheetActivate,
    SheetDeactivate,
    /// The person typed into a cell.
    Entry,
    /// The person double-clicked a cell. The macro runs in the place of the editing.
    DoubleClick,
}

struct AfterCalculation {
    moment: Moment,
    /// A sheet, with or without its workbook, or a workbook. `None`: any sheet that no other entry names.
    sheet: Option<String>,
    owner: u64,
    procedure: String,
}

impl RegisteredMacros {
    pub(super) fn detach(&self, workbook: u64) {
        self.after_calculation.borrow_mut().retain(|entry| entry.owner != workbook);
        self.due.borrow_mut().retain(|(_, owner, _)| *owner != workbook);
    }

    pub(super) fn take_pressed(&self) -> Option<Pressed> {
        self.pressed.borrow_mut().pop_front()
    }

    pub(super) fn take_due(&self) -> Option<(u64, String)> {
        self.due.borrow_mut().pop_front().map(|(_, owner, procedure)| (owner, procedure))
    }
}

/// Hears which sheets of one workbook calculated, by the same events as `Application.SheetCalculate`.
struct Calculations(Weak<HostRuntime>);

impl Calculations {
    /// Puts the macro in the queue that is to run at `moment` on `sheet`: the sheet's own, or its workbook's, or that for
    /// all. Whether there is one.
    fn met(&self, session: &HostSession, sheet: SheetId, moment: Moment) -> bool {
        // Microsoft's reference: "is not run by actions taken by other macros". Else one that writes cells would run
        // without end. Excel 16.0.20729 runs none for the sheets that a macro shows either.
        // A click comes from the person alone.
        if moment != Moment::DoubleClick && (session.program_edited || session.macro_history_running()) {
            return false;
        }
        let Some(runtime) = self.0.upgrade() else { return false };
        let Some(name) = session.host().model().sheet_by_id(sheet).map(|sheet| sheet.name().text().to_string_lossy()) else {
            return false;
        };
        let book = book_name(session.file_full_name()).to_owned();
        let macros = &runtime.registered_macros;
        let entries = macros.after_calculation.borrow();
        let of = |wanted: &str| entries.iter().find(|entry| entry.moment == moment && entry.sheet.as_deref().is_some_and(|asked| workbook_names_equal(asked, wanted)));
        let own = of(&format!("[{book}]{name}")).or_else(|| of(&name)).or_else(|| of(&book));
        let Some(entry) = own.or_else(|| entries.iter().find(|entry| entry.moment == moment && entry.sheet.is_none())) else { return false };
        let mut due = macros.due.borrow_mut();
        if moment != Moment::Calculation || !due.iter().any(|(waits, ..)| *waits == moment) {
            due.push_back((moment, entry.owner, entry.procedure.clone()));
        }
        true
    }
}

impl WorkbookEventObserver for Calculations {
    fn worksheet_calculate(&self, session: &mut HostSession, sheet: SheetId) -> Result<(), String> {
        self.met(session, sheet, Moment::Calculation);
        Ok(())
    }

    fn worksheet_change(&self, session: &mut HostSession, sheet: SheetId, _target: &[calc_value::GridArea]) -> Result<(), String> {
        if session.typed_entry() {
            self.met(session, sheet, Moment::Entry);
        }
        Ok(())
    }

    fn hears_clicks(&self, right: bool) -> bool {
        !right && self.0.upgrade().is_some_and(|runtime| {
            runtime.registered_macros.after_calculation.borrow().iter().any(|entry| entry.moment == Moment::DoubleClick)
        })
    }

    fn document_event(&self, session: &mut HostSession, event: &crate::DocumentEvent, cancel: &mut bool) -> Result<(), String> {
        match *event {
            crate::DocumentEvent::SheetActivate { sheet } => drop(self.met(session, sheet, Moment::SheetActivate)),
            crate::DocumentEvent::SheetDeactivate { sheet } => drop(self.met(session, sheet, Moment::SheetDeactivate)),
            crate::DocumentEvent::BeforeDoubleClick { at } if !*cancel => *cancel = self.met(session, at.sheet(), Moment::DoubleClick),
            _ => {}
        }
        Ok(())
    }
}

impl HostRuntime {
    /// Install the commands of the program's add-ins, which a key, a time or a calculation can run.
    pub fn set_addin_commands(&self, commands: Rc<dyn AddinCommands>) {
        self.registered_macros.commands.replace(Some(commands));
    }

    /// Give the way for an add-in's command to call another, or a function, with `Application.Run`.
    pub fn set_addin_calls(&self, call: CallAddin) {
        self.registered_macros.call.replace(Some(call));
    }

    /// Give the way to load an XLL for `Application.RegisterXLL`.
    pub fn set_addin_loader(&self, load: LoadAddin) {
        self.registered_macros.load.replace(Some(load));
    }

    pub(super) fn addin_loader(&self) -> Option<LoadAddin> {
        self.registered_macros.load.borrow().clone()
    }

    pub(super) fn call_addin(&self, name: &str, arguments: &[CalcValue]) -> Option<Result<CalcValue, String>> {
        let call = self.registered_macros.call.borrow().clone()?;
        call(name, arguments)
    }

    /// Give the way to show an add-in's message box: its text, its title and `MsgBox`'s number for the buttons.
    pub fn set_message_box(&self, show: calc_object_model::addin_calls::ShowMessage) {
        self.registered_macros.message_box.replace(Some(show));
    }

    /// Give the way to show a dialog box of an add-in (`DIALOG.BOX`).
    pub fn set_dialog_box(&self, screen: crate::c_api_macros::DialogScreen) {
        self.registered_macros.dialog_box.replace(Some(screen));
    }

    pub(crate) fn dialog_box(&self) -> Option<crate::c_api_macros::DialogScreen> {
        self.registered_macros.dialog_box.borrow().clone()
    }

    /// Show a message box and wait for its answer. `None` in a program without a window.
    pub fn show_message(&self, text: &str, title: &str, buttons: i32) -> Option<i32> {
        let show = self.registered_macros.message_box.borrow().clone()?;
        show(text, title, buttons)
    }

    /// An add-in called one of Excel's commands that DNA Calc does not have.
    pub fn note_missing_command(&self, name: &str) {
        let mut missing = self.registered_macros.missing.borrow_mut();
        if missing.all.insert(name.to_owned()) {
            missing.new.push(name.to_owned());
        }
    }

    /// The missing commands that were met since the last time. Each comes once in the life of the program.
    pub fn take_missing_commands(&self) -> Vec<String> {
        std::mem::take(&mut self.registered_macros.missing.borrow_mut().new)
    }

    fn addin_command(&self, name: &str) -> Option<Rc<dyn AddinCommands>> {
        self.registered_macros.commands.borrow().clone().filter(|commands| commands.knows(name))
    }

    fn project_knows(&self, workbook: u64, procedure: &str) -> bool {
        let bare = calc_doc_model::split_macro(procedure).1.trim().trim_matches('\'');
        self.registered_macro_runner(workbook).is_some_and(|runner| runner.knows(bare))
    }

    /// Whose `procedure` is when `workbook` registers it: an add-in's command stays when the workbook closes.
    fn macro_owner(&self, workbook: u64, procedure: &str) -> u64 {
        if !self.project_knows(workbook, procedure) && self.addin_command(procedure).is_some() && !self.registers_guarded(workbook) {
            NO_WORKBOOK
        } else {
            workbook
        }
    }

    /// Whether Guarded macros of `workbook` register. Like `Application.Run` from them, that starts no add-in's command.
    fn registers_guarded(&self, workbook: u64) -> bool {
        self.registered_macro_runner(workbook).is_some_and(|runner| runner.runs_guarded())
    }

    /// Run a macro that `workbook` registered.
    pub(super) fn run_registered(&self, workbook: u64, procedure: &str) -> Result<(), AutoError> {
        if !self.project_knows(workbook, procedure)
            && let Some(commands) = self.addin_command(procedure)
        {
            if self.registers_guarded(workbook) {
                return Err(AutoError::excel(1004, format!("A Guarded macro cannot start the add-in's command '{procedure}'.")));
            }
            return commands.run(procedure).map_err(|why| AutoError::excel(1004, why));
        }
        // An add-in can name a macro of the workbook that is in front.
        let workbook = if workbook == NO_WORKBOOK { self.active_workbook().unwrap_or(workbook) } else { workbook };
        let runner = self.registered_macro_runner(workbook).ok_or(AutoError::Disconnected)?;
        runner.run_registered_macro(procedure).map(drop)
    }

    /// `Application.OnKey`: run `procedure` at `key`. An empty name makes the key do nothing, and none gives the key back
    /// what it did before.
    pub fn set_key(&self, workbook: u64, key: &str, procedure: Option<String>) -> Result<(), AutoError> {
        let key = canonical_key(key).ok_or_else(|| AutoError::not_modelled(format!("Application.OnKey {key}"), "dc-l35x4"))?;
        let workbook = procedure.as_deref().map_or(workbook, |procedure| self.macro_owner(workbook, procedure));
        self.bind_key(workbook, key, procedure);
        Ok(())
    }

    /// Press `key`, one of [`Self::shortcuts`], as soon as the program has time ([`Self::run_due_scheduled_macro`]).
    /// False when nothing has that key.
    pub fn ask_shortcut(&self, key: &str) -> bool {
        let known = canonical_key(key).filter(|key| self.app.shortcut_bindings.borrow().contains_key(key));
        known.map(|key| self.registered_macros.pressed.borrow_mut().push_back(Pressed::Key(key))).is_some()
    }

    /// Press the button `token` of a command bar as soon as the program has time.
    pub fn ask_command_bar_button(&self, token: u64, opening: Option<u64>) {
        self.registered_macros.pressed.borrow_mut().push_back(Pressed::Button { token, opening });
    }

    /// Run what the pressed object of `workbook` is assigned to as soon as the program has time, when that is an add-in's
    /// command. False when the workbook's own project has the macro, or nobody.
    pub fn ask_object_command(&self, workbook: u64, assignment: &str) -> bool {
        let name = calc_doc_model::split_macro(assignment).1;
        let asked = !self.project_knows(workbook, assignment) && self.addin_command(name).is_some();
        if asked {
            self.registered_macros.pressed.borrow_mut().push_back(Pressed::Object(name.to_owned()));
        }
        asked
    }

    /// Whether what `key` ran is gone for good: a command of an add-in that is no longer loaded.
    pub(super) fn key_is_orphaned(&self, workbook: u64, procedure: &str) -> bool {
        workbook == NO_WORKBOOK
            && self.addin_command(procedure).is_none()
            && !self.active_workbook().is_some_and(|active| self.project_knows(active, procedure))
    }

    /// `Application.OnTime`: run `procedure` at `time` (a 1900-system serial; without a date the next one of that time),
    /// unless the application is still busy at `latest`. With `schedule` false, no longer run it.
    pub fn set_time(
        &self,
        workbook: u64,
        procedure: String,
        time: f64,
        latest: Option<f64>,
        schedule: bool,
    ) -> Result<(), AutoError> {
        let workbook = self.macro_owner(workbook, &procedure);
        self.scheduled_macros.set(workbook, procedure, time, latest, schedule)
    }

    /// Run `procedure` after a calculation of `sheet`, or of any sheet that has no macro of its own. Without a
    /// procedure the sheet has none any more, and without a sheet too, none has.
    pub fn set_after_calculation(&self, workbook: u64, sheet: Option<String>, procedure: Option<String>) {
        self.set_moment(Moment::Calculation, workbook, sheet, procedure);
    }

    fn set_moment(&self, moment: Moment, workbook: u64, sheet: Option<String>, procedure: Option<String>) {
        let mut entries = self.registered_macros.after_calculation.borrow_mut();
        let Some(procedure) = procedure.filter(|procedure| !procedure.is_empty()) else {
            entries.retain(|entry| entry.moment != moment || sheet.is_some() && entry.sheet != sheet);
            return;
        };
        entries.retain(|entry| entry.moment != moment || entry.sheet != sheet);
        let owner = self.macro_owner(workbook, &procedure);
        entries.push(AfterCalculation { moment, sheet, owner, procedure });
    }

    fn at_moment(&self, moment: Moment, sheet: Option<&str>) -> Option<String> {
        let entries = self.registered_macros.after_calculation.borrow();
        let entry = entries.iter().find(|entry| entry.moment == moment && entry.sheet.as_deref() == sheet);
        entry.map(|entry| entry.procedure.clone())
    }

    /// Listen to the calculations of the workbooks that have come since the last time, once a macro asks for them.
    pub(super) fn watch_calculations(self: &Rc<Self>) {
        if self.registered_macros.after_calculation.borrow().is_empty() {
            return;
        }
        for session in self.sessions() {
            if let Ok(mut session) = session.try_borrow_mut()
                && !std::mem::replace(&mut session.tells_calculations, true)
            {
                session.add_workbook_event_observer(Rc::new(Calculations(Rc::downgrade(self))));
            }
        }
    }
}

impl WorkbookAutomation {
    /// The object model of the open workbook `workbook`, for the caller that this one has. A workbook that no macro has
    /// reached has none yet.
    pub(crate) fn model_beside(&self, workbook: u64) -> Option<Rc<Self>> {
        let runtime = self.runtime();
        runtime.automation_of(workbook).or_else(|| {
            let session = runtime.session_of(workbook)?;
            let model = Self::with_caller(self.host.clone(), &runtime, self.context());
            model.context_changed(&*session.try_borrow().ok()?);
            Some(Rc::new(model))
        })
    }

    /// A date or a time in a text, as VBA reads one, where the program has VBA.
    pub(crate) fn date_from_text(&self, text: &str) -> Option<f64> {
        self.host.date_from_text(text)
    }

    pub(super) fn on_key(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !(1..=2).contains(&call.args.len()) {
            return Err(geometry::bad_count());
        }
        let key = call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
        let procedure = if call.arg(1).is_missing() {
            None
        } else {
            Some(call.arg(1).as_text().ok_or_else(geometry::type_mismatch)?)
        };
        let meta = self.metadata()?;
        self.validate(target, &meta)?;
        self.runtime().set_key(meta.workbook, &key, procedure)?;
        Ok(AutoValue::Empty)
    }

    /// `OnCalculate`, `OnSheetActivate`, `OnSheetDeactivate`, `OnEntry` and `OnDoubleClick` of the application, a
    /// workbook or a sheet: the macro that runs then. Without one the property is Empty (Excel 16.0.20729).
    pub(super) fn on_moment(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let moment = match call.member.name.as_str() {
            "OnSheetActivate" => Moment::SheetActivate,
            "OnSheetDeactivate" => Moment::SheetDeactivate,
            "OnEntry" => Moment::Entry,
            "OnDoubleClick" => Moment::DoubleClick,
            _ => Moment::Calculation,
        };
        let meta = self.metadata()?;
        self.validate(target, &meta)?;
        let sheet = match &target.key {
            calc_object_model::ObjectKey::Worksheet { sheet, .. } => Some(self.sheet_with_book(*sheet)?),
            calc_object_model::ObjectKey::Workbook(_) => Some(book_name(&self.book_full_name(&meta)).to_owned()),
            _ => None,
        };
        let runtime = self.runtime();
        match call.args.as_slice() {
            [] => Ok(runtime.at_moment(moment, sheet.as_deref()).map_or(AutoValue::Empty, |procedure| AutoValue::text(&procedure))),
            [procedure] => {
                let procedure = procedure.as_text().ok_or_else(geometry::type_mismatch)?;
                let own = Some(procedure).filter(|procedure| !procedure.is_empty());
                if own.is_none() && sheet.is_none() {
                    // An empty text on the application leaves the sheets what they have.
                    runtime.registered_macros.after_calculation.borrow_mut().retain(|entry| entry.moment != moment || entry.sheet.is_some());
                } else {
                    runtime.set_moment(moment, meta.workbook, sheet, own);
                }
                Ok(AutoValue::Empty)
            }
            _ => Err(geometry::bad_count()),
        }
    }
}
