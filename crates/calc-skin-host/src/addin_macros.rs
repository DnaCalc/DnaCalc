//! Commands of rebuilt C API add-ins, run on a workbook that a page shows (dc-4oxcr).

use crate::SkinHost;
use calc_host::automation::{
    Actor, AutomationHost, CallerContext, FileOrigin, Grant, WorkbookAutomation,
};
use calc_host::HostSession;
use calc_host::c_api_macros::{AddinWorkbook, MacroWorkbook};
use calc_object_model::addin_calls::AddinObjects;
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue};
use calc_skin::{MacroSecurity, WorkbookId};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What the commands of a program's add-ins keep between their runs: the objects they hold, of the workbook the
/// last one ran on.
#[derive(Default)]
pub struct AddinMacros {
    last: RefCell<Option<(WorkbookId, Rc<WorkbookAutomation>)>>,
    objects: Rc<AddinObjects>,
}

impl AddinMacros {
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
        let level = state.macros.policy().level();
        if level == MacroSecurity::Off {
            return Err("Macro security is Off. Open Macros, choose Guarded, then run the command.".into());
        }
        let before = state.stamp();
        let panes = addin.map(|addin| state.addin_panes(addin));
        let model = self.model(&state, before.workbook, level);
        let workbook = Rc::new(AddinWorkbook::new(model.clone(), self.objects.clone(), panes.clone()));
        let ran = state.session_mut().with_macro_history(format!("add-in:{name}"), name, |session| {
            model.with_event_session(session, false, || run(workbook))
        });
        state.record_macro_changes(before, name);
        drop(state);
        if let Some((addin, panes)) = addin.zip(panes) {
            host.show_form_panes(addin, &panes);
        }
        host.show_waiting_prompt();
        ran
    }

    fn model(&self, state: &crate::State, workbook: WorkbookId, level: MacroSecurity) -> Rc<WorkbookAutomation> {
        let context = CallerContext::new(Actor::Face, Grant::new(level, FileOrigin::Local));
        let mut last = self.last.borrow_mut();
        if let Some((held, model)) = &*last {
            if *held == workbook {
                model.set_context(context);
                return model.clone();
            }
            self.objects.release_all(model.as_ref());
        }
        let events = state.session().workbook_events_switch();
        let model = Rc::new(WorkbookAutomation::with_caller(Rc::new(Application(events)), &state.runtime, context));
        *last = Some((workbook, model.clone()));
        model
    }
}

/// The application's switches belong to the runtime, and the session comes with each run.
struct Application(Rc<Cell<bool>>);

impl ApplicationHost for Application {
    fn hwnd(&self) -> isize {
        0
    }

    fn run(&self, name: &str, _: &[AutoValue]) -> Result<AutoValue, AutoError> {
        Err(AutoError::not_modelled(format!("Application.Run of {name} from an add-in"), "dc-4oxcr"))
    }

    fn events_enabled(&self) -> bool {
        self.0.get()
    }

    fn set_events_enabled(&self, enabled: bool) {
        self.0.set(enabled);
    }
}

impl AutomationHost for Application {
    fn with_invocation(
        &self,
        _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Result<AutoValue, AutoError>,
    ) -> Option<Result<AutoValue, AutoError>> {
        None
    }

    fn with_session(
        &self,
        _: &mut dyn FnMut(&HostSession) -> Result<AutoValue, AutoError>,
    ) -> Result<AutoValue, AutoError> {
        Err(AutoError::Disconnected)
    }
}
