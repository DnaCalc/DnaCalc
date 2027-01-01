//! The workbook object model add-ins see, bound to DNA Calc's session: one binding for both
//! modes. App mode binds the session of the workbook on show in the program's runtime (Classic's,
//! or the provisional one before Classic's page connects); the `--engine` harness holds its
//! `HostSession` directly. Member semantics live in `calc_host::automation`.
use calc_addin_host::AddinHost;
use calc_object_model::EventSource;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

/// Where the binding finds the session for a command-context call (outside a worksheet
/// invocation and outside an event, which carry their own access).
#[derive(Clone)]
pub(crate) enum SessionAccess {
    Session(Weak<RefCell<calc_host::HostSession>>),
}

impl SessionAccess {
    fn with<T>(
        &self,
        call: impl FnOnce(&calc_host::HostSession) -> T,
    ) -> Result<T, calc_object_model::AutoError> {
        match self {
            SessionAccess::Session(session) => {
                let session = session
                    .upgrade()
                    .ok_or(calc_object_model::AutoError::Disconnected)?;
                let session = session
                    .try_borrow()
                    .map_err(|_| calc_host::automation::busy())?;
                Ok(call(&session))
            }
        }
    }
}

/// Set by `Application.Quit` from any COM call; the desktop's message loop takes it, asks about a
/// changed workbook as closing the window does, and ends unless the person cancels.
pub(crate) static QUIT_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Application.UserControl as the program holds it (dc-4ov5z): True when the person started the
/// program or a client set it; a `-Embedding` start sets it False. It also reads True while the
/// window shows: Excel documents it as "True if the application is visible or if it was created
/// or started by the user". While it reads False the program ends when its last client lets go.
pub(crate) static USER_CONTROL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Whether the program's window holds a page that `Application.Visible = True` can show: False in
/// a `-Embedding` start of a build with no page, which has nothing to show (dc-j5c2s).
pub(crate) static PAGE_IN_WINDOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The outermost window of the active workbook, once a window beside the first has been active.
pub(crate) static ACTIVE_WINDOW: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Whether the program reads as under the person's control: see [`USER_CONTROL`].
pub(crate) fn user_control(window: usize) -> bool {
    USER_CONTROL.load(std::sync::atomic::Ordering::SeqCst) || calc_platform_desktop::window_visible(window)
}

/// Session access for the workbook profile.
struct DesktopAutomationHost {
    application: Rc<dyn calc_object_model::profile::ApplicationHost>,
    native: Weak<calc_xll_host::XllHost>,
    session: SessionAccess,
    events: RefCell<Rc<Cell<bool>>>,
    /// The model that it belongs to, which knows the macros of the open workbooks.
    model: RefCell<Weak<calc_host::automation::WorkbookAutomation>>,
}
impl calc_object_model::profile::ApplicationHost for DesktopAutomationHost {
    /// The window the person works in, as Excel gives it; the program's first until another is active.
    fn hwnd(&self) -> isize {
        match ACTIVE_WINDOW.load(std::sync::atomic::Ordering::SeqCst) {
            0 => self.application.hwnd(),
            window => window as isize,
        }
    }
    fn hinstance(&self) -> isize {
        calc_xll_host::program_instance() as isize
    }
    fn run(
        &self,
        name: &str,
        args: &[calc_object_model::AutoValue],
    ) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        // A macro of an open workbook comes before what an add-in registered.
        let model = self.model.borrow().upgrade();
        match model.map_or(Ok(None), |model| model.run_workbook_macro(name, args))? {
            Some(answer) => Ok(answer),
            None => self.application.run(name, args),
        }
    }
    fn events_enabled(&self) -> bool {
        self.events.borrow().get()
    }
    fn set_events_enabled(&self, enabled: bool) {
        self.events.borrow().set(enabled);
    }
    fn path(&self) -> Result<String, calc_object_model::AutoError> {
        self.application.path()
    }
    /// Application.Quit: the message loop sees the request once this call has returned, raises
    /// Workbook_BeforeClose, asks Save, Don't Save or Cancel about a changed workbook (unless
    /// DisplayAlerts is off, when the changes are discarded), and ends the process unless the
    /// person or the handler cancels (dc-aei0r, dc-4ov5z).
    fn quit(&self) -> Result<(), calc_object_model::AutoError> {
        QUIT_REQUESTED.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
    /// Application.Visible: whether the program's window shows. A `-Embedding` start is hidden
    /// until a client sets it True (dc-4ov5z).
    fn visible(&self) -> Result<bool, calc_object_model::AutoError> {
        Ok(calc_platform_desktop::window_visible(self.hwnd() as usize))
    }
    fn set_visible(&self, visible: bool) -> Result<(), calc_object_model::AutoError> {
        if visible && !PAGE_IN_WINDOW.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(calc_object_model::AutoError::not_modelled(
                "_Application.Visible = True in a COM start with no page to show",
                "dc-j5c2s",
            ));
        }
        calc_platform_desktop::show_window(self.hwnd() as usize, visible);
        Ok(())
    }
    fn user_control(&self) -> Result<bool, calc_object_model::AutoError> {
        Ok(user_control(self.hwnd() as usize))
    }
    fn set_user_control(&self, user: bool) -> Result<(), calc_object_model::AutoError> {
        USER_CONTROL.store(user, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
    fn write_file(&self, path: &str, bytes: &[u8]) -> Result<(), calc_object_model::AutoError> {
        std::fs::write(path, bytes).map_err(|error| {
            calc_object_model::AutoError::excel(1004, format!("Cannot write {path}: {error}"))
        })
    }
}
impl calc_host::automation::AutomationHost for DesktopAutomationHost {
    fn workbook_files(&self) -> Option<&dyn calc_host::automation::WorkbookFiles> {
        Some(&calc_skin_host::ComputerFiles)
    }
    fn with_invocation(
        &self,
        call: &mut dyn FnMut(
            &mut dyn calc_func::UserFunctionContext,
        )
            -> Result<calc_object_model::AutoValue, calc_object_model::AutoError>,
    ) -> Option<Result<calc_object_model::AutoValue, calc_object_model::AutoError>> {
        let native = self.native.upgrade()?;
        let mut answer = None;
        let status = native.try_with_workbook_context(|context| {
            answer = Some(call(context));
            Ok(())
        });
        if answer.is_some() {
            return answer;
        }
        match status {
            Ok(None) => None,
            Err(why) => Some(Err(calc_object_model::AutoError::not_modelled(
                why,
                "dc-17spk",
            ))),
            Ok(Some(())) => Some(Err(calc_host::automation::busy())),
        }
    }
    fn with_session(
        &self,
        call: &mut dyn FnMut(
            &calc_host::HostSession,
        )
            -> Result<calc_object_model::AutoValue, calc_object_model::AutoError>,
    ) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        self.session.with(call)?
    }
    fn with_session_mut(
        &self,
        call: &mut dyn FnMut(
            &mut calc_host::HostSession,
        )
            -> Result<calc_object_model::AutoValue, calc_object_model::AutoError>,
    ) -> Result<calc_object_model::AutoValue, calc_object_model::AutoError> {
        match &self.session {
            SessionAccess::Session(session) => {
                let session = session
                    .upgrade()
                    .ok_or(calc_object_model::AutoError::Disconnected)?;
                let mut session = session
                    .try_borrow_mut()
                    .map_err(|_| calc_host::automation::busy())?;
                call(&mut session)
            }
        }
    }
    fn context_changed(&self, session: &calc_host::HostSession) {
        self.events.replace(session.workbook_events_switch());
        if let Some(native) = self.native.upgrade() {
            let active = session
                .selection()
                .active
                .map(|at| at.sheet())
                .or_else(|| session.host().loaded().active_sheet())
                .or_else(|| session.host().sheets().first().map(|sheet| sheet.id()));
            let full = session.file_full_name();
            let name = full.rsplit(['/', '\\']).next().unwrap_or(full);
            for sheet in session.host().sheets() {
                native.set_sheet(
                    sheet.id(),
                    format!("[{name}]{}", sheet.name().text().to_string_lossy()),
                    Some(sheet.id()) == active,
                );
            }
        }
    }
}

fn heard(addins: &AddinHost) -> Rc<dyn EventSource> {
    addins.projection_handle().workbook_events()
}

type Bound = (Rc<calc_host::automation::WorkbookAutomation>, Rc<dyn calc_host::WorkbookEventObserver>);

/// Binds the workbook profile into the add-ins' projection, before any add-in is loaded. The
/// caller attaches the returned observer to its session: the session's one event source then
/// raises SheetChange (every committed input area, after the VBA handler) and AfterCalculate.
pub(crate) fn bind_automation(
    addins: &AddinHost,
    session: SessionAccess,
    runtime: &Rc<calc_host::automation::HostRuntime>,
    workbook: u64,
) -> Result<Bound, String> {
    let model = object_model(addins, session, runtime, workbook)?;
    attach_automation(addins, &model)?;
    let observer = model.observer(heard(addins));
    Ok((model, observer))
}

/// A workbook that `by` is making or opening: the add-ins hear its events from the first one on. Their calls go on to the
/// workbook they are bound to until the program binds this one.
pub(crate) fn hear_new_workbook(
    addins: &AddinHost,
    runtime: &Rc<calc_host::automation::HostRuntime>,
    workbook: u64,
    by: calc_host::automation::MadeBy,
) -> Result<Bound, String> {
    let session = runtime.session_of(workbook).ok_or("the workbook has closed")?;
    let model = object_model(addins, SessionAccess::Session(Rc::downgrade(&session)), runtime, workbook)?;
    let events = heard(addins);
    let person = by == calc_host::automation::MadeBy::Person;
    let observer = if person { model.observer_after_open(events.clone()) } else { model.observer_from_start(events.clone()) };
    let mut held = session.try_borrow_mut().map_err(|_| "the workbook is busy")?;
    held.set_workbook_event_observer(Some(observer.clone()));
    if person && held.workbook_events_enabled() && let Err(why) = model.announce(&mut held, events.as_ref()) {
        eprintln!("dna-calc-desktop: an add-in could not be told of the workbook: {}", why.description());
    }
    drop(held);
    Ok((model, observer))
}

/// A person opened the workbook or made it new, or the program started with it. It is not `active` when a window beside
/// the active one shows it.
pub(crate) fn announce_workbook(addins: &AddinHost, bound: &Bound, session: &mut calc_host::HostSession, active: bool) {
    let (model, observer) = bound;
    if !session.workbook_events_enabled() {
        return;
    }
    let events = addins.projection_handle();
    let opened = model.announce(session, events.as_ref()).map_err(|why| why.description());
    let activated = if active { model.announce_active(session, observer.as_ref()) } else { Ok(()) };
    if let Err(why) = opened.and(activated) {
        eprintln!("dna-calc-desktop: an add-in could not be told of the workbook: {why}");
    }
}

fn object_model(
    addins: &AddinHost,
    session: SessionAccess,
    runtime: &Rc<calc_host::automation::HostRuntime>,
    workbook: u64,
) -> Result<Rc<calc_host::automation::WorkbookAutomation>, String> {
    let projection = addins.projection_handle();
    let events = session
        .with(calc_host::HostSession::workbook_events_switch)
        .map_err(|error| error.description())?;
    crate::page_files::install();
    let session_host = session.clone();
    let host = Rc::new(DesktopAutomationHost {
        application: projection.application_host(),
        native: Rc::downgrade(&addins.native_handle()),
        session,
        events: RefCell::new(events),
        model: RefCell::default(),
    });
    // The model joins the app's runtime and the workbook id it issued for this session (dc-7gz86).
    let model = Rc::new(calc_host::automation::WorkbookAutomation::with_runtime(host.clone(), runtime));
    host.model.replace(Rc::downgrade(&model));
    session_host.with(|held| {
        model.context_changed_from_host_in(held.host(), held.file_full_name(), Some(workbook));
    })
    .map_err(|error| error.description())?;
    Ok(model)
}

/// COM clients and the add-ins' C API reach the workbook of `model` from now on.
pub(crate) fn attach_automation(
    addins: &AddinHost,
    model: &Rc<calc_host::automation::WorkbookAutomation>,
) -> Result<(), String> {
    addins.projection_handle().bind_model(model.clone())?;
    let shown = Rc::downgrade(model);
    let objects = Rc::default();
    addins.native().set_shown_workbook(Rc::new(move || {
        let model = shown.upgrade()?;
        Some(Rc::new(calc_host::c_api_macros::AddinWorkbook::new(model, Rc::clone(&objects), None)))
    }));
    let workbook = Rc::downgrade(model);
    // The workbook that a command of the add-in brought to the front. The sheets the add-in is told of are still those
    // of `model`, so that a write would go to the wrong workbook. The program binds the new one when the command ends.
    let moved = Rc::new(std::cell::Cell::new(None));
    let left = moved.clone();
    addins.native().set_xl_set_handler(Rc::new(move |destination, source| {
        let model = workbook.upgrade()
            .ok_or("dc-17spk.17: xlSet workbook disconnected")?;
        if left.get().is_some() && left.get() == model.runtime().active_workbook() {
            return Err("dc-17spk.17: xlSet after another workbook came to the front in one command is not modelled on Windows".into());
        }
        model.xl_set(destination, source).map_err(|error| error.description())
    }))?;
    let workbook = Rc::downgrade(model);
    addins.native().set_xlc_handler(Rc::new(move |function, operands| {
        let model = workbook.upgrade().ok_or_else(|| {
            (calc_xll_abi::FAILED, "dc-17spk.17: xlc workbook disconnected".into())
        })?;
        let front = model.runtime().active_workbook();
        let ran = calc_host::c_api_macros::workbook_xlc(model.as_ref(), function, operands);
        let now = model.runtime().active_workbook();
        if now != front {
            moved.set(now.filter(|now| model.workbook_identity().ok() != Some(*now)));
        }
        ran
    }))?;
    let workbook = Rc::downgrade(model);
    addins.native().set_worksheet_handler(Rc::new(move |name, operands| {
        let model = workbook.upgrade().ok_or("dc-snz.2: the workbook of the add-in's command is closed")?;
        model.xl_worksheet(name, operands).map_err(|why| why.description())
    }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_object_model::{AutoError, AutoValue, ObjectRef};

    fn blank() -> Rc<RefCell<calc_host::HostSession>> {
        Rc::new(RefCell::new(
            calc_host::HostSession::open(
                std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
                &calc_host::OpenPolicy::default(),
                calc_host::HostOptions::default(),
            )
            .unwrap(),
        ))
    }

    /// Native-only: the desktop host shares the session switch even while the session is borrowed.
    #[test]
    fn automation_host_enable_events_uses_the_session_switch_during_callbacks() {
        use calc_host::automation::AutomationHost;
        use calc_object_model::profile::ApplicationHost;
        let application =
            calc_com_host::Projection::new(1, Rc::new(calc_xll_host::XllHost::new(1))).unwrap();
        let application = application.application_host();
        application.set_events_enabled(true);
        let session = blank();
        let events = session.borrow().workbook_events_switch();
        let host = DesktopAutomationHost {
            application: application.clone(),
            native: std::rc::Weak::new(),
            session: SessionAccess::Session(Rc::downgrade(&session)),
            events: RefCell::new(events.clone()),
            model: RefCell::default(),
        };
        let callback = session.borrow_mut();
        callback.workbook_events_switch().set(false);
        assert!(!host.events_enabled());
        host.set_events_enabled(true);
        assert!(callback.workbook_events_enabled());
        assert!(application.events_enabled());
        host.set_events_enabled(false);
        assert!(!callback.workbook_events_enabled());
        assert!(
            application.events_enabled(),
            "DNA Calc never writes the values-only host switch"
        );
        drop(callback);
        let replacement = blank();
        let replacement = replacement.borrow();
        host.context_changed(&replacement);
        assert!(host.events_enabled());
        host.set_events_enabled(false);
        assert!(!replacement.workbook_events_enabled());
        assert!(!events.get());
    }

    /// An add-in or another program opens, saves and closes workbooks: the one on show, others, and one that another
    /// object model answers for, as after the window went to it.
    #[test]
    fn a_program_opens_saves_and_closes_workbooks() {
        use calc_host::automation::{HostRuntime, WorkbookAutomation};
        use calc_object_model::{AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectModel, ObjectRef};
        type Reply = Result<AutoValue, AutoError>;
        let application = calc_com_host::Projection::new(1, Rc::new(calc_xll_host::XllHost::new(1))).unwrap();
        let runtime = HostRuntime::thread_default();
        calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
            max_steps: calc_host_vba::MACRO_STEPS, backend: None, loader: None, saver: None, grant: None,
            context: Default::default(),
        });
        let model_of = |session: &Rc<RefCell<calc_host::HostSession>>, workbook: u64| {
            let events = session.borrow().workbook_events_switch();
            let model = WorkbookAutomation::with_runtime(Rc::new(DesktopAutomationHost {
                application: application.application_host(),
                native: std::rc::Weak::new(),
                session: SessionAccess::Session(Rc::downgrade(session)),
                events: RefCell::new(events),
                model: RefCell::default(),
            }), &runtime);
            let held = session.borrow();
            model.context_changed_from_host_in(held.host(), held.file_full_name(), Some(workbook));
            model
        };
        fn call(model: &WorkbookAutomation, on: &ObjectRef, name: &str, kind: InvokeKind, args: Vec<AutoValue>) -> Reply {
            let member = Descriptor::get().member(on.interface, name, kind).unwrap();
            model.invoke(on, &Call { interface: on.interface, member, args, lcid: 0 })
        }
        fn object(reply: Reply) -> ObjectRef {
            match reply {
                Ok(AutoValue::Object(object)) => object,
                other => panic!("{other:?}"),
            }
        }
        use InvokeKind::{Get, Method, Put};
        let folder = std::env::temp_dir().join(format!("dna-calc-program-files-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str| AutoValue::text(&folder.join(name).display().to_string());

        let first = blank();
        let first_id = runtime.adopt(first.clone());
        let model = Rc::new(model_of(&first, first_id));
        // The page does this for each workbook that it shows (`calc_skin_host`, macros.rs).
        model.register();
        let books = object(call(&model, &model.application(), "Workbooks", Get, vec![]));
        let made = object(call(&model, &books, "Add", Method, vec![]));
        let write = |model: &WorkbookAutomation, value: f64| {
            let cell = object(call(model, &model.application(), "Range", Get, vec![AutoValue::text("B2")]));
            call(model, &cell, "Value2", Put, vec![AutoValue::R8(value)]).unwrap();
        };
        let read = |model: &WorkbookAutomation| {
            let cell = object(call(model, &model.application(), "Range", Get, vec![AutoValue::text("B2")]));
            call(model, &cell, "Value2", Get, vec![]).unwrap()
        };
        write(&model, 5.0);
        call(&model, &made, "SaveAs", Method, vec![file("one.xlsx")]).unwrap();
        assert_eq!(format!("{:?}", call(&model, &made, "Name", Get, vec![]).unwrap()), format!("{:?}", AutoValue::text("one.xlsx")));
        call(&model, &made, "Close", Method, vec![AutoValue::Bool(false)]).unwrap();

        let opened = object(call(&model, &books, "Open", Method, vec![file("one.xlsx")]));
        assert_eq!(format!("{:?}", read(&model)), format!("{:?}", AutoValue::R8(5.0)));
        write(&model, 6.0);
        call(&model, &opened, "Close", Method, vec![AutoValue::Bool(true)]).unwrap();

        // The window went to the workbook: its own object model answers.
        let opened = object(call(&model, &books, "Open", Method, vec![file("one.xlsx")]));
        let shown = runtime.active_workbook().unwrap();
        let on_show = model_of(&runtime.session_of(shown).unwrap(), shown);
        assert_eq!(format!("{:?}", read(&on_show)), format!("{:?}", AutoValue::R8(6.0)));
        write(&on_show, 7.0);
        call(&on_show, &opened, "Close", Method, vec![AutoValue::Bool(true), file("two.xlsx")]).unwrap();
        assert_eq!(format!("{:?}", call(&on_show, &books, "Count", Get, vec![]).unwrap()), format!("{:?}", AutoValue::I4(1)));
        let opened = object(call(&on_show, &books, "Open", Method, vec![file("two.xlsx")]));
        assert_eq!(format!("{:?}", read(&on_show)), format!("{:?}", AutoValue::R8(7.0)));
        call(&on_show, &opened, "Close", Method, vec![AutoValue::Bool(false)]).unwrap();

        let gone = call(&model, &books, "Open", Method, vec![file("none.xlsx")]);
        assert!(matches!(&gone, Err(why) if why.description().contains("couldn't find")), "{gone:?}");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// `Application.Run` of a COM client or an add-in finds the macros of the open workbooks, as in Excel: of the
    /// workbook that its object model is bound to and of another one.
    #[test]
    fn a_program_runs_the_macros_of_open_workbooks() {
        use calc_host::automation::{HostRuntime, MadeBy};
        use calc_object_model::{Call, Descriptor, InvokeKind, ObjectModel};
        let shell = calc_platform_desktop::Shell::new("macro test").unwrap();
        let document = calc_addin_host::Document { workbook: "Book1", active_sheet: None, sheets: &[] };
        let addins = AddinHost::new(&shell, &document).unwrap();
        let runtime = HostRuntime::thread_default();
        let path = std::env::temp_dir().join(format!("dna-calc-program-macros-{}.xlsm", std::process::id()));
        let source = "Public Function Twice(x)\r\nTwice = x * 2\r\nEnd Function\r\n\
                      Public Sub Mark()\r\nThisWorkbook.Worksheets(1).Range(\"A1\").Value = 5\r\nEnd Sub\r\n";
        let module = calc_doc::SourceModule { name: "Ours", kind: calc_doc::SourceModuleKind::Standard, source };
        std::fs::write(&path, calc_doc::source_vba_package(&[module]).unwrap()).unwrap();
        let grant = calc_host_vba::ProjectGrant::trust_all("the test", calc_macro_security::VbaPolicy::Full);
        calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
            max_steps: calc_host_vba::MACRO_STEPS, backend: None, loader: None, saver: None, grant: Some(grant),
            context: Default::default(),
        });
        let first = blank();
        let id = runtime.adopt(first.clone());
        let bound = |id| hear_new_workbook(&addins, &runtime, id, MadeBy::Person).unwrap().0;
        let model = bound(id);
        model.register();
        let call = |model: &calc_host::automation::WorkbookAutomation, on: &ObjectRef, name: &str, kind, args: Vec<AutoValue>| {
            let member = Descriptor::get().member(on.interface, name, kind).unwrap();
            model.invoke(on, &Call { interface: on.interface, member, args, lcid: 0 })
        };
        let Ok(AutoValue::Object(books)) = call(&model, &model.application(), "Workbooks", InvokeKind::Get, vec![]) else { panic!() };
        call(&model, &books, "Open", InvokeKind::Method, vec![AutoValue::text(&path.display().to_string())]).unwrap();
        let opened = runtime.active_workbook().unwrap();
        assert_ne!(opened, id);
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let second = bound(opened);
        for model in [&model, &second] {
            let run = |name: &str, args: &[AutoValue]| {
                let args = [&[AutoValue::text(name)], args].concat();
                call(model, &model.application(), "Run", InvokeKind::Method, args)
            };
            for macro_name in ["Twice", "Ours.Twice", &format!("'{name}'!Twice")] {
                let answer = run(macro_name, &[AutoValue::R8(21.0)]);
                assert!(matches!(answer, Ok(AutoValue::R8(42.0))), "{macro_name}: {answer:?}");
            }
            run("Mark", &[]).unwrap();
            let none = run("Nowhere", &[]).unwrap_err();
            assert!(none.description().starts_with("Cannot run the macro 'Nowhere'."), "{none:?}");
        }
        // Excel 16.0.20729: a workbook behind the active one has to be named.
        runtime.activate_workbook(id);
        for (macro_name, found) in [("Twice", false), ("Ours.Twice", false), (&format!("'{name}'!Twice"), true)] {
            let answer = call(&model, &model.application(), "Run", InvokeKind::Method, vec![AutoValue::text(macro_name), AutoValue::R8(21.0)]);
            assert_eq!(matches!(answer, Ok(AutoValue::R8(42.0))), found, "{macro_name}: {answer:?}");
        }
        std::fs::remove_file(&path).unwrap();
    }

    /// Native-only: drives the page's session route (the session lent mutably by
    /// `with_session_mut`) with command-context writes, then reads the workbook state back, as
    /// the engine-route `dc_piw0__excel_answers_*` tests do.
    #[test]
    fn desktop_command_route_writes_range_table_shape_and_chart_through_the_session() {
        use calc_object_model::{AutoValue, Call, Descriptor, InvokeKind, ObjectModel, ObjectRef};
        let application =
            calc_com_host::Projection::new(1, Rc::new(calc_xll_host::XllHost::new(1))).unwrap();
        let session = blank();
        let events = session.borrow().workbook_events_switch();
        let host = Rc::new(DesktopAutomationHost {
            application: application.application_host(),
            native: std::rc::Weak::new(),
            session: SessionAccess::Session(Rc::downgrade(&session)),
            events: RefCell::new(events),
            model: RefCell::default(),
        });
        let model = calc_host::automation::WorkbookAutomation::new(host);
        let call = |object: &ObjectRef, name: &str, kind: InvokeKind, args: Vec<AutoValue>| {
            model.invoke(
                object,
                &Call {
                    interface: object.interface,
                    member: Descriptor::get().member(object.interface, name, kind).unwrap(),
                    args,
                    lcid: 0,
                },
            )
        };
        let get = |object: &ObjectRef, name: &str| call(object, name, InvokeKind::Get, vec![]).unwrap();
        let method = |object: &ObjectRef, name: &str, args: Vec<AutoValue>| {
            match call(object, name, InvokeKind::Method, args).unwrap() {
                AutoValue::Object(o) => o,
                other => panic!("{name}: {other:?}"),
            }
        };
        let object = |value: AutoValue| match value {
            AutoValue::Object(o) => o,
            other => panic!("object: {other:?}"),
        };
        let text = |o: &ObjectRef, name: &str| get(o, name).as_text().unwrap();
        let range = |address: &str| {
            object(call(&model.application(), "Range", InvokeKind::Get, vec![AutoValue::text(address)]).unwrap())
        };
        let opened = session.borrow().host().skin_stamp().model;

        // Range.Value put, cell by cell, through with_session_mut.
        let rows = [["Region", "Q1", "Q2"], ["North", "10", "20"], ["South", "30", "40"]];
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let at = range(&format!("{}{}", (b'A' + c as u8) as char, r + 1));
                let value = cell.parse::<f64>().map_or_else(|_| AutoValue::text(cell), AutoValue::R8);
                call(&at, "Value2", InvokeKind::Put, vec![value]).unwrap();
            }
        }
        assert!(session.borrow().host().skin_stamp().model != opened, "an authored write changes the workbook");
        assert_eq!(text(&range("A2"), "Text"), "North");
        assert_eq!(text(&range("C3"), "Text"), "40");

        // ListObjects.Add(1, Range("A1:C3"), , 1).
        let sheet = object(get(&model.application(), "ActiveSheet"));
        let tables = object(get(&sheet, "ListObjects"));
        let table = method(&tables, "Add", vec![
            AutoValue::I4(1), AutoValue::Object(range("A1:C3")), AutoValue::Missing, AutoValue::I4(1),
        ]);
        assert_eq!(text(&table, "Name"), "Table1");
        assert_eq!(text(&object(get(&table, "Range")), "Address"), "$A$1:$C$3");

        // Shapes.AddShape(1, 20, 120, 100, 50).
        let shapes = object(get(&sheet, "Shapes"));
        let rectangle = method(&shapes, "AddShape", vec![
            AutoValue::I4(1), AutoValue::R8(20.0), AutoValue::R8(120.0), AutoValue::R8(100.0), AutoValue::R8(50.0),
        ]);
        assert_eq!(text(&rectangle, "Name"), "Rectangle 1");

        // ChartObjects.Add(200, 20, 300, 200) then Chart.SetSourceData(table range).
        let charts = method(&sheet, "ChartObjects", vec![]);
        let frame = method(&charts, "Add", vec![
            AutoValue::R8(200.0), AutoValue::R8(20.0), AutoValue::R8(300.0), AutoValue::R8(200.0),
        ]);
        assert_eq!(text(&frame, "Name"), "Chart 2", "named after the shape count, as Excel does");
        let chart = object(get(&frame, "Chart"));
        call(&chart, "SetSourceData", InvokeKind::Method, vec![AutoValue::Object(range("A1:C3"))]).unwrap();
        let series = method(&chart, "SeriesCollection", vec![]);
        let count = match get(&series, "Count") {
            AutoValue::I4(n) => n,
            other => panic!("{other:?}"),
        };
        assert_eq!(count, 2);

        // The state is in the page's workbook, not a copy.
        let session = session.borrow();
        let sheet_id = session.host().sheets()[0].id();
        assert_eq!(session.host().shapes(sheet_id).len(), 1, "the rectangle");
        let (charts, _) = session.host().charts(sheet_id);
        assert_eq!(charts.len(), 1, "the chart frame");
        assert!(session.host().skin_stamp().model != opened);
    }
}
