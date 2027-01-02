//! Commands of rebuilt C API add-ins, run on a workbook that a page shows (dc-4oxcr).

use crate::{AddinDesk, SkinHost};
use calc_host::automation::{
    Actor, AutomationHost, CallerContext, FileOrigin, Grant, HostRuntime, WorkbookAutomation,
};
use calc_host::HostSession;
use calc_host::c_api_macros::{AddinWorkbook, MacroWorkbook};
use calc_object_model::addin_calls::AddinObjects;
use calc_object_model::addin_events::{AddinEvents, RunNow};
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue, ObjectModel};
use calc_skin::{MacroSecurity, WorkbookId};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What the commands of a program's add-ins keep between their runs: the objects they hold, of the workbook the
/// last one ran on.
#[derive(Default)]
pub struct AddinMacros {
    last: RefCell<Option<(WorkbookId, Rc<WorkbookAutomation>)>>,
    objects: Rc<AddinObjects>,
    /// Whether the last workbook's events reach the add-ins, once they do.
    hears: RefCell<Option<Rc<Cell<bool>>>>,
    /// The workbooks that were open when an add-in first listened, and those it was told of since.
    known: RefCell<Vec<WorkbookId>>,
    now: RefCell<Option<RunCommand>>,
}

/// Runs a command of an add-in on a workbook: `(add-in, command, workbook)`.
pub type RunCommand = Rc<dyn Fn(&str, &str, Rc<dyn MacroWorkbook>) -> Result<(), String>>;

impl AddinMacros {
    /// Give the way to run a command while an event waits for it. Then add-ins can listen to the events that ask whether
    /// to go on, such as `WorkbookBeforeClose`. The command shows no pane.
    pub fn runs_at_once(&self, run: RunCommand) {
        self.objects.can_ask(true);
        self.now.replace(Some(run));
    }

    /// Give the way to show an add-in's message box. `show` waits for the person, while the workbook is held.
    pub fn shows_messages(&self, show: calc_object_model::addin_calls::ShowMessage) {
        self.objects.shows_messages(show);
    }

    /// The workbook whose VBA macro or function runs, for an add-in's library that it calls with a `Declare`. The add-in has
    /// it as that VBA has, and its objects have the numbers that its commands know.
    pub fn vba_workbook(&self, runtime: &Rc<HostRuntime>) -> Rc<dyn Fn() -> Option<Rc<dyn MacroWorkbook>>> {
        let (objects, runtime) = (self.objects.clone(), Rc::downgrade(runtime));
        Rc::new(move || {
            let model = runtime.upgrade()?.lent_automation()?;
            Some(Rc::new(AddinWorkbook::new(model, objects.clone(), None)))
        })
    }

    /// Run `command`, which `name` calls, on the workbook of `host`: `run` enters the add-in's code with it. All
    /// it changes is one step of the workbook's history, as a VBA macro's changes are. `addin` is the add-in's
    /// number in the program's list, whose panes the command may show.
    pub fn run(
        &self,
        host: &SkinHost,
        addin: Option<&str>,
        name: &str,
        run: impl FnOnce(Rc<dyn MacroWorkbook>) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut state = host.state.borrow_mut();
        if state.runtime.macro_waits() {
            return Err("A macro is waiting. Run the command when it has ended.".into());
        }
        let level = state.addin_level(addin);
        if level == MacroSecurity::Off {
            return Err("Macro security is Off. Open Macros, choose Guarded, then run the command.".into());
        }
        let before = state.stamp();
        let panes = addin.map(|addin| state.addin_panes(addin));
        let model = self.model(&state.runtime, state.session().workbook_events_switch(), before.workbook, level);
        let workbook = Rc::new(AddinWorkbook::new(model.clone(), self.objects.clone(), panes.clone()));
        self.objects.runs(addin.unwrap_or_default());
        let ran = state.session_mut().with_addin_history(name, |session| {
            model.with_event_session(session, false, || run(workbook))
        });
        self.hear(&mut state, &model);
        state.record_macro_changes(before, name);
        if let Some(desk) = &state.addins {
            desk.tell_missing(addin, state.runtime.take_missing_commands());
        }
        drop(state);
        if let Some((addin, panes)) = addin.zip(panes) {
            host.show_form_panes(addin, &panes);
        }
        host.show_waiting_prompt();
        ran
    }

    /// [`Self::run`] on a workbook that no page shows, as the command line opens one. `runtime` holds it, and the
    /// command can show no pane.
    pub fn run_unseen(
        &self,
        runtime: &Rc<HostRuntime>,
        session: &mut HostSession,
        level: MacroSecurity,
        name: &str,
        run: impl FnOnce(Rc<dyn MacroWorkbook>) -> Result<(), String>,
    ) -> Result<(), String> {
        let model = self.model(runtime, session.workbook_events_switch(), session.host().skin_stamp().workbook, level);
        let workbook = Rc::new(AddinWorkbook::new(model.clone(), self.objects.clone(), None));
        self.objects.runs("");
        session.with_addin_history(name, |session| {
            model.with_event_session(session, false, || {
                let ran = run(workbook);
                // Cells call the functions that it wrote into the workbook's macros.
                model.run_changed_code();
                ran
            })
        })
    }

    /// Ask `desk` to run the commands that wait to hear of an event in the workbook of `host`. The program calls
    /// this between its other work, before [`AddinDesk::serve`].
    pub fn tell_events(&self, host: &SkinHost, desk: &AddinDesk) {
        // Those of an add-in that opened.
        desk.tell_missing(None, host.state.borrow().runtime.take_missing_commands());
        if !self.objects.listens() {
            return;
        }
        let mut state = host.state.borrow_mut();
        let level = desk.highest_level().unwrap_or_else(|| state.macros.policy().level());
        // What happens while a macro waits is told when it has ended.
        if state.runtime.macro_waits() || level == MacroSecurity::Off {
            return;
        }
        let workbook = state.stamp().workbook;
        let model = self.model(&state.runtime, state.session().workbook_events_switch(), workbook, level);
        self.hear(&mut state, &model);
        for (addin, command) in self.objects.commands_due() {
            if let Err(why) = desk.ask_run(addin.clone(), command, workbook) {
                self.objects.forget(model.as_ref(), &addin);
                desk.report(&addin, format!("The add-in listens to events: {why}"));
            }
        }
    }

    /// Closes the workbooks that commands closed while they ran on them, now that they have ended. The program calls this
    /// between its other work, where it lets them wait ([`HostRuntime::close_for_programs_later`]). What stays open, and why.
    pub fn close_for_programs(&self) -> Vec<AutoError> {
        // Closing runs macros and other commands, which may need `last`.
        let model = self.last.borrow().as_ref().map(|(_, model)| model.clone());
        model.map_or_else(Vec::new, |model| model.close_for_programs())
    }

    /// `addin` is unloaded.
    pub fn forget(&self, addin: &str) {
        if let Some((_, model)) = &*self.last.borrow() {
            self.objects.forget(model.as_ref(), addin);
        }
    }

    /// Bring the workbook's events to the add-ins, from the first time that one listens.
    fn hear(&self, state: &mut crate::State, model: &Rc<WorkbookAutomation>) {
        let mut hears = self.hears.borrow_mut();
        if hears.is_some() || !self.objects.listens() {
            return;
        }
        let on = Rc::new(Cell::new(true));
        let plain: Rc<dyn ObjectModel> = model.clone();
        let now = self.now.borrow().clone().map(|run| {
            let (objects, model) = (self.objects.clone(), Rc::downgrade(model));
            let now: RunNow = Rc::new(move |addin, command| {
                let model = model.upgrade().ok_or("The workbook is closed.")?;
                run(addin, command, Rc::new(AddinWorkbook::new(model, objects.clone(), None)))
            });
            now
        });
        let events = Rc::new(AddinEvents::new(self.objects.clone(), Rc::downgrade(&plain), on.clone(), now));
        let observer = model.observer(events.clone());
        let workbook = state.stamp().workbook;
        let mut known = self.known.borrow_mut();
        let first = known.is_empty();
        if !known.contains(&workbook) {
            known.push(workbook);
            // The one that is there when an add-in begins to listen was opened before.
            if !first {
                let active = calc_host::DocumentEvent::WorkbookActivation { active: true, told: true };
                let mut session = state.session_mut();
                let told = model.announce(&mut session, events.as_ref()).map_err(|why| why.description())
                    .and_then(|()| observer.document_event(&mut session, &active, &mut false));
                if let Err(why) = told {
                    eprintln!("An add-in could not be told of the workbook: {why}");
                }
            }
        }
        state.session_mut().add_workbook_event_observer(observer);
        *hears = Some(on);
    }

    fn model(
        &self,
        runtime: &Rc<HostRuntime>,
        events: Rc<Cell<bool>>,
        workbook: WorkbookId,
        level: MacroSecurity,
    ) -> Rc<WorkbookAutomation> {
        let context = CallerContext::new(Actor::Face, Grant::new(level, FileOrigin::Local));
        let mut last = self.last.borrow_mut();
        if let Some((held, model)) = &*last {
            if *held == workbook {
                model.set_context(context);
                return model.clone();
            }
            self.objects.release_all(model.as_ref());
            if let Some(on) = self.hears.take() {
                on.set(false);
            }
        }
        let model = Application::model(events, None, runtime, context);
        *last = Some((workbook, model.clone()));
        model
    }
}

/// The application's switches belong to the runtime, and the session comes with each run.
pub(crate) struct Application {
    events: Rc<Cell<bool>>,
    /// `None` for commands: no cell calculates while they run.
    lend: Option<LendInvocation>,
    /// The model that it belongs to, which knows the open workbooks.
    model: RefCell<Weak<WorkbookAutomation>>,
}

/// Gives the call of the worksheet function that runs to its argument, once. `Ok(false)` when none runs.
pub type LendInvocation = Rc<dyn Fn(&mut dyn FnMut(&mut dyn calc_func::UserFunctionContext)) -> Result<bool, String>>;

impl Application {
    pub(crate) fn model(
        events: Rc<Cell<bool>>,
        lend: Option<LendInvocation>,
        runtime: &Rc<HostRuntime>,
        context: CallerContext,
    ) -> Rc<WorkbookAutomation> {
        let application = Rc::new(Self { events, lend, model: RefCell::default() });
        let model = Rc::new(WorkbookAutomation::with_caller(application.clone(), runtime, context));
        application.model.replace(Rc::downgrade(&model));
        model
    }
}

impl ApplicationHost for Application {
    fn hwnd(&self) -> isize {
        0
    }

    fn run(&self, name: &str, arguments: &[AutoValue]) -> Result<AutoValue, AutoError> {
        let model = self.model.borrow().upgrade().ok_or(AutoError::Disconnected)?;
        model.run_macro(name, arguments)
    }

    fn events_enabled(&self) -> bool {
        self.events.get()
    }

    fn set_events_enabled(&self, enabled: bool) {
        self.events.set(enabled);
    }
}

impl AutomationHost for Application {
    /// A native add-in is a program of this computer, with the person's rights. A page has no files, and neither has a
    /// worksheet function.
    #[cfg(not(target_arch = "wasm32"))]
    fn workbook_files(&self) -> Option<&dyn calc_host::automation::WorkbookFiles> {
        self.lend.is_none().then_some(&crate::ComputerFiles as _)
    }

    #[cfg(not(any(windows, target_arch = "wasm32")))]
    fn path_separator(&self) -> &'static str {
        "/"
    }

    fn with_invocation(
        &self,
        call: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Result<AutoValue, AutoError>,
    ) -> Option<Result<AutoValue, AutoError>> {
        let mut answer = None;
        match self.lend.as_ref()?(&mut |context| answer = Some(call(context))) {
            Err(why) => Some(Err(AutoError::not_modelled(why, "dc-4oxcr"))),
            Ok(_) => answer,
        }
    }

    fn date_from_text(&self, text: &str) -> Option<f64> {
        calc_vba::files::date_from_text(text)
    }

    fn with_session(
        &self,
        _: &mut dyn FnMut(&HostSession) -> Result<AutoValue, AutoError>,
    ) -> Result<AutoValue, AutoError> {
        Err(AutoError::Disconnected)
    }
}
