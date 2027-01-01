//! The workbook that a native add-in reaches on Windows: Excel's objects over COM, and the commands of the C API that
//! change it. `apps/dna-calc-desktop/src/automation.rs` is the same for the program with windows.
use calc_addin_host::{AddinHost, XllHost};
use calc_host::HostSession;
use calc_host::automation::{AutomationHost, HostRuntime, WorkbookAutomation, WorkbookFiles, busy};
use calc_host::c_api_macros::{AddinWorkbook, workbook_xlc};
use calc_object_model::addin_calls::AddinObjects;
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

type Answer = Result<AutoValue, AutoError>;

struct EngineHost {
    application: Rc<dyn ApplicationHost>,
    native: Weak<XllHost>,
    session: Weak<RefCell<HostSession>>,
    events: Rc<Cell<bool>>,
    /// The model that it belongs to, which knows the macros of the open workbooks.
    model: RefCell<Weak<WorkbookAutomation>>,
}

impl ApplicationHost for EngineHost {
    fn hwnd(&self) -> isize {
        self.application.hwnd()
    }
    fn run(&self, name: &str, args: &[AutoValue]) -> Answer {
        // A macro of an open workbook comes before what an add-in registered.
        let model = self.model.borrow().upgrade();
        match model.map_or(Ok(None), |model| model.run_workbook_macro(name, args))? {
            Some(answer) => Ok(answer),
            None => self.application.run(name, args),
        }
    }
    fn events_enabled(&self) -> bool {
        self.events.get()
    }
    fn set_events_enabled(&self, enabled: bool) {
        self.events.set(enabled);
    }
    fn path(&self) -> Result<String, AutoError> {
        self.application.path()
    }
    /// The command line ends after the command anyway.
    fn quit(&self) -> Result<(), AutoError> {
        Ok(())
    }
    fn visible(&self) -> Result<bool, AutoError> {
        Ok(false)
    }
    fn user_control(&self) -> Result<bool, AutoError> {
        Ok(false)
    }
    fn write_file(&self, path: &str, bytes: &[u8]) -> Result<(), AutoError> {
        std::fs::write(path, bytes).map_err(|why| AutoError::excel(1004, format!("Cannot write {path}: {why}")))
    }
}

impl AutomationHost for EngineHost {
    fn workbook_files(&self) -> Option<&dyn WorkbookFiles> {
        Some(&calc_skin_host::ComputerFiles)
    }
    fn with_invocation(&self, call: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Answer) -> Option<Answer> {
        let mut answer = None;
        let status = self.native.upgrade()?.try_with_workbook_context(|context| {
            answer = Some(call(context));
            Ok(())
        });
        answer.or_else(|| match status {
            Ok(None) => None,
            Err(why) => Some(Err(AutoError::not_modelled(why, "dc-17spk"))),
            Ok(Some(())) => Some(Err(busy())),
        })
    }
    fn with_session(&self, call: &mut dyn FnMut(&HostSession) -> Answer) -> Answer {
        let session = self.session.upgrade().ok_or(AutoError::Disconnected)?;
        let session = session.try_borrow().map_err(|_| busy())?;
        call(&session)
    }
    fn with_session_mut(&self, call: &mut dyn FnMut(&mut HostSession) -> Answer) -> Answer {
        let session = self.session.upgrade().ok_or(AutoError::Disconnected)?;
        let mut session = session.try_borrow_mut().map_err(|_| busy())?;
        call(&mut session)
    }
    fn context_changed(&self, _: &HostSession) {}
}

/// The workbook that the add-ins reach, and the objects they keep from one command to the next.
#[derive(Clone)]
pub(crate) struct Bound {
    pub(crate) workbook: u64,
    pub(crate) model: Rc<WorkbookAutomation>,
    objects: Rc<AddinObjects>,
}

impl Bound {
    pub(crate) fn for_a_command(&self) -> Rc<AddinWorkbook> {
        Rc::new(AddinWorkbook::new(self.model.clone(), self.objects.clone(), None))
    }
}

/// Give the add-ins of `addins` the workbook of `session`, which `runtime` holds as `workbook`.
pub(crate) fn bind(
    addins: &AddinHost,
    runtime: &Rc<HostRuntime>,
    session: &Rc<RefCell<HostSession>>,
    workbook: u64,
) -> Result<Bound, String> {
    let projection = addins.projection_handle();
    let held = session.borrow();
    let host = Rc::new(EngineHost {
        application: projection.application_host(),
        native: Rc::downgrade(&addins.native_handle()),
        session: Rc::downgrade(session),
        events: held.workbook_events_switch(),
        model: RefCell::default(),
    });
    let model = Rc::new(WorkbookAutomation::with_runtime(host.clone(), runtime));
    host.model.replace(Rc::downgrade(&model));
    model.context_changed_from_host_in(held.host(), held.file_full_name(), Some(workbook));
    drop(held);
    projection.bind_model(model.clone())?;
    session.borrow_mut().set_workbook_event_observer(Some(model.observer(projection.workbook_events())));

    let native = addins.native();
    let objects = Rc::<AddinObjects>::default();
    let (shown, kept) = (Rc::downgrade(&model), objects.clone());
    native.set_shown_workbook(Rc::new(move || {
        Some(Rc::new(AddinWorkbook::new(shown.upgrade()?, kept.clone(), None)))
    }));
    let to = Rc::downgrade(&model);
    native.set_xl_set_handler(Rc::new(move |destination, source| {
        let model = to.upgrade().ok_or("the workbook of the add-in's command is closed")?;
        if model.runtime().active_workbook().is_some_and(|front| front != workbook) {
            return Err("dc-17spk.17: xlSet after another workbook came to the front is not modelled on Windows".into());
        }
        model.xl_set(destination, source).map_err(|why| why.description())
    }))?;
    let to = Rc::downgrade(&model);
    native.set_xlc_handler(Rc::new(move |function, operands| match to.upgrade() {
        Some(model) => workbook_xlc(model.as_ref(), function, operands),
        // xlretFailed
        None => Err((32, "the workbook of the add-in's command is closed".into())),
    }))?;
    let to = Rc::downgrade(&model);
    native.set_worksheet_handler(Rc::new(move |name, operands| {
        let model = to.upgrade().ok_or("the workbook of the add-in's command is closed")?;
        model.xl_worksheet(name, operands).map_err(|why| why.description())
    }));
    Ok(Bound { workbook, model, objects })
}
