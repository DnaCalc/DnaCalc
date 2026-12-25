//! What COM clients and COM add-ins have of the program. `no_com.rs` stands in for it where there is no COM.
use super::App;
use crate::addins::{ComAdmission, ComEntry};
use crate::automation::SessionAccess;
use calc_addin_host::AddinHost;
use calc_host::automation::{HostRuntime, WorkbookAutomation};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    sync::atomic::Ordering,
};

pub(super) struct Com {
    pub(super) server: RefCell<Option<calc_com_host::LocalAutomation>>,
    /// The server is wanted and waits for Classic's page.
    pub(super) publish: Cell<bool>,
    pub(super) start_addins: Cell<bool>,
    ribbon_busy: Cell<bool>,
    ribbon_revision: Cell<Option<u64>>,
    ribbon_view: RefCell<Vec<calc_com_host::RibbonButton>>,
    ribbon_error: RefCell<Option<String>>,
    registered_revision: Cell<u64>,
    /// The object model COM clients and add-ins reach: bound to the provisional workbook at start,
    /// and to Classic's workbook once Classic's page connects (dc-7e5b6).
    pub(super) automation: RefCell<Rc<WorkbookAutomation>>,
    pub(super) observer: RefCell<Rc<dyn calc_host::WorkbookEventObserver>>,
    /// The object models of the open workbooks that are not on show, by the runtime's identity: a COM client may hold
    /// objects of any of them, and hears their events.
    pub(super) kept: RefCell<BTreeMap<u64, (Rc<WorkbookAutomation>, Rc<dyn calc_host::WorkbookEventObserver>)>>,
    /// What the object model last saw of Classic's workbook (the workbook on show and its sheets), to follow an open
    /// or a renamed sheet.
    pub(super) seen: RefCell<Option<(calc_skin::WorkbookId, Vec<String>)>>,
    /// The objects that add-ins keep from one command to the next, where they use no COM.
    pub(super) objects: Rc<calc_object_model::addin_calls::AddinObjects>,
    /// Which COM add-ins were admitted, and the object model's revision, when their list was read.
    listed: RefCell<Option<(ComAdmission, u64)>>,
    /// How many connections COM clients had made when the program last found none left
    /// (dc-4ov5z): it acts again only after a new one.
    clients_answered: Cell<usize>,
    pub(super) panes: Rc<super::native_panes::NativePanes>,
}

impl Com {
    /// Binds the object model to the workbook `book` of `runtime`, whose session is `session`. The COM scope binds to
    /// the id the runtime issued for the workbook (dc-7gz86): the page and the COM client then share one window table,
    /// ScreenUpdating and feed.
    pub(super) fn bind(
        addins: &AddinHost,
        session: &Rc<RefCell<calc_host::HostSession>>,
        runtime: &Rc<HostRuntime>,
        book: u64,
        publish: bool,
        window: usize,
    ) -> Result<Self, String> {
        let panes = Rc::new(super::native_panes::NativePanes::new(window));
        addins.projection_handle().set_task_panes(panes.clone());
        let access = SessionAccess::Session(Rc::downgrade(session));
        let (automation, observer) = crate::automation::bind_automation(addins, access, runtime, book)?;
        session.borrow_mut().set_workbook_event_observer(Some(observer.clone()));
        Ok(Self {
            server: RefCell::default(),
            publish: Cell::new(publish),
            start_addins: Cell::new(true),
            ribbon_busy: Cell::new(false),
            ribbon_revision: Cell::new(None),
            ribbon_view: RefCell::default(),
            ribbon_error: RefCell::default(),
            registered_revision: Cell::new(0),
            automation: RefCell::new(automation),
            observer: RefCell::new(observer),
            kept: RefCell::default(),
            seen: RefCell::default(),
            objects: Rc::default(),
            listed: RefCell::new(None),
            clients_answered: Cell::new(0),
            panes,
        })
    }

    /// A page connects, which has none of the COM ribbon yet.
    pub(super) fn page_connects(&self) {
        self.ribbon_revision.set(None);
    }

    /// Whether a COM client waits for the page to connect.
    pub(super) fn waits_for_page(&self) -> bool {
        self.publish.get()
    }

    /// The workbook has another name or place: [`App::sync_classic_automation`] reads it again.
    pub(super) fn workbook_renamed(&self) {
        self.seen.replace(None);
    }
}

/// Records how the program started: by the person, and with a page to show.
pub(super) fn started(by_person: bool, page: bool) {
    crate::automation::USER_CONTROL.store(by_person, Ordering::SeqCst);
    crate::automation::PAGE_IN_WINDOW.store(page, Ordering::SeqCst);
}

/// Whether a COM call of `Application.Quit` waits for its answer; asking takes it.
pub(super) fn quit_asked() -> bool {
    crate::automation::QUIT_REQUESTED.swap(false, Ordering::SeqCst)
}

/// Which registered COM add-ins may load.
pub(super) fn admit(addins: &AddinHost, admission: &ComAdmission) -> Result<(), String> {
    let projection = addins.projection_handle();
    match admission {
        ComAdmission::Nothing => projection.set_registered_com_addins(false),
        ComAdmission::Chosen { others, except } => projection.admit_com_addins(*others, except.clone()),
    }
}

/// While VBA is stopped inside a calculation, external COM calls are turned down until the answer drops.
pub(super) fn refuse_calls(stopped: crate::vba_debug::Stopped, told: &mut bool) -> Option<calc_com_host::RefusingCalls> {
    match stopped {
        crate::vba_debug::Stopped::InCalculation => {
            match calc_com_host::RefusingCalls::register() {
                Ok(refusing) => Some(refusing),
                Err(why) => {
                    if !std::mem::replace(told, true) {
                        eprintln!(
                            "dna-calc-desktop: external COM calls are served while VBA is \
                             stopped in a calculation: {why}"
                        );
                    }
                    None
                }
            }
        }
        crate::vba_debug::Stopped::InRun => None,
    }
}

impl App {
    /// Publishes the program to COM clients.
    pub(super) fn publish_automation(&self) -> Result<(), String> {
        let projection = self.addins.try_borrow().map_err(|_| "an add-in is loading")?.projection_handle();
        self.com.publish.set(false);
        *self.com.server.borrow_mut() = Some(calc_com_host::LocalAutomation::publish(projection)?);
        Ok(())
    }

    /// The person chose another macro security, as the default or for one COM add-in.
    pub(super) fn admit_com_addins(&self) {
        // While an add-in loads the set is busy; `list_com_addins` admits them at a later tick.
        if let Ok(addins) = self.addins.try_borrow()
            && let Err(why) = admit(&addins, &self.addin_list.com_admission(self.macro_policy.get()))
        {
            eprintln!("dna-calc-desktop: cannot change COM add-in admission: {why}");
        }
    }

    pub(super) fn publish_workbook(&self) {
        let Ok(mut registration) = self.com.server.try_borrow_mut() else {
            return;
        };
        let Some(registration) = registration.as_mut() else {
            return;
        };
        // Classic's workbook when Classic's page is connected (dc-7e5b6), else the provisional one.
        let Some((id, path)) = self.shown_registration() else {
            return;
        };
        if let Err(why) = registration.set_workbook(id, &path) {
            eprintln!("dna-calc-desktop: workbook COM registration: {why}");
        }
    }

    /// The object model's view of the workbook on show: its sheets and its events switch.
    pub(super) fn bind_sheets(&self) {
        let Ok(workbook) = self.com.automation.borrow().workbook_identity() else {
            return;
        };
        let Some(session) = calc_host::automation::HostRuntime::thread_default().session_of(workbook) else {
            return;
        };
        if let Ok(session) = session.try_borrow() {
            self.com.automation.borrow().context_changed(&session);
        }
    }

    pub(super) fn start_com_addins_when_workbook_ready(&self) {
        if self.opening.borrow().is_some() || !self.com.start_addins.get() {
            return;
        }
        // An add-in that is loading asks again at a later tick.
        let Ok(projection) = self.addins.try_borrow().map(|addins| addins.projection_handle()) else { return };
        self.com.start_addins.set(false);
        self.admit_com_addins();
        self.com.ribbon_busy.set(true);
        match projection.start_registered_com_addins() {
            Ok(failures) => {
                for (progid, why) in failures {
                    eprintln!("dna-calc-desktop: COM add-in {progid}: {why}");
                }
            }
            Err(why) => eprintln!("dna-calc-desktop: COM add-in discovery: {why}"),
        }
        self.com.ribbon_busy.set(false);
    }

    /// Once per tick: the workbooks get the functions that a macro of an add-in registered, as PyXLL's Reload does.
    pub(super) fn follow_registrations(&self) {
        let Ok(addins) = self.addins.try_borrow() else { return };
        let revision = addins.native().registered_revision();
        drop(addins);
        let calculating = || self.with_shown_host(|host| host.has_pending_calculation()).unwrap_or(true);
        if revision == self.com.registered_revision.get() || calculating() {
            return;
        }
        match self.addin_list.registered_again(self) {
            Ok(()) => self.com.registered_revision.set(revision),
            Err(why) => eprintln!("dna-calc-desktop: {why}"),
        }
    }

    pub(super) fn update_ribbon(&self, action: Option<u64>) {
        if self.com.start_addins.get() || self.com.ribbon_busy.replace(true) {
            return;
        }
        let Ok(addins) = self.addins.try_borrow() else {
            self.com.ribbon_busy.set(false);
            return;
        };
        let projection = addins.projection_handle();
        drop(addins);
        let previous_revision = self.com.ribbon_revision.get();
        if action.is_none() && previous_revision == Some(projection.ribbon_revision()) {
            self.com.ribbon_busy.set(false);
            return;
        }
        if let Some(token) = action
            && let Err(why) = projection.click_ribbon(token)
        {
            eprintln!("dna-calc-desktop: COM ribbon action: {why}");
        }
        self.com.ribbon_revision.set(Some(projection.ribbon_revision()));
        match projection.ribbon_buttons() {
            Ok(buttons) => {
                self.com.ribbon_error.take();
                let buttons: Vec<_> = buttons
                    .into_iter()
                    .filter(|button| button.visible)
                    .collect();
                if previous_revision.is_none()
                    || self.com.ribbon_view.borrow().as_slice() != buttons.as_slice()
                {
                    let wire: Vec<_> = buttons
                        .iter()
                        .map(|button| {
                            serde_json::json!({
                                "token": button.token.to_string(),
                                "tab": button.tab,
                                "group": button.group,
                                "label": button.label,
                                "enabled": button.enabled,
                            })
                        })
                        .collect();
                    self.com.ribbon_view.replace(buttons);
                    self.post(&format!("ribbon:{}", serde_json::Value::Array(wire)), None);
                }
            }
            Err(why) if self.com.ribbon_error.borrow().as_ref() != Some(&why) => {
                eprintln!("dna-calc-desktop: COM ribbon: {why}");
                self.com.ribbon_error.replace(Some(why));
            }
            Err(_) => {}
        }
        self.com.ribbon_busy.set(false);
    }

    /// What the list says of the COM add-ins.
    pub(super) fn list_com_addins(&self) {
        if self.com.start_addins.get() {
            return;
        }
        let Ok(projection) = self.addins.try_borrow().map(|addins| addins.projection_handle()) else { return };
        let admission = self.addin_list.com_admission(self.macro_policy.get());
        let now = Some((admission.clone(), projection.ribbon_revision()));
        if *self.com.listed.borrow() == now {
            return;
        }
        // The choices can have changed while an add-in was loading, when the object model was not told.
        self.admit_com_addins();
        let entries = (admission != ComAdmission::Nothing).then(|| match projection.com_addins() {
            Ok(entries) => entries
                .into_iter()
                .map(|entry| ComEntry {
                    progid: entry.progid,
                    name: entry.name,
                    connected: entry.connected,
                    error: entry.error,
                })
                .collect(),
            Err(why) => {
                eprintln!("dna-calc-desktop: COM add-in list: {why}");
                Vec::new()
            }
        });
        self.addin_list.list_com(entries, self.macro_policy.get());
        self.com.listed.replace(Some((admission, projection.ribbon_revision())));
    }

    /// No XLL's commands are on the list here, so none is asked for.
    pub(super) fn run_addin_command(&self, _: &str, command: &str, _: calc_skin::WorkbookId) -> Result<(), String> {
        Err(format!("This program cannot run {command} from the Add-ins window."))
    }

    pub(super) fn forget_addin(&self, _: &str) {}

    pub(super) fn connect_com_addin(&self, progid: &str, connect: bool) -> Result<(), String> {
        let projection = self.addins.try_borrow().map_err(|_| super::manage_addins::BUSY)?.projection_handle();
        self.admit_com_addins();
        let done = projection.connect_com_addin(progid, connect);
        self.com.listed.replace(None);
        done
    }

    /// Whether a COM-started program nobody made visible should end now, its last client having
    /// let go (dc-4ov5z). Excel documents that when `UserControl` is False "Microsoft Excel quits
    /// when the last object in the session is released". Nobody can be asked: changes are
    /// discarded, after `Workbook_BeforeClose`, whose Cancel keeps it running for the next client.
    pub(super) fn nobody_left(&self) -> bool {
        let (held, ever) = calc_com_host::external_clients();
        if held > 0 || ever == self.com.clients_answered.get() {
            return false;
        }
        self.com.clients_answered.set(ever);
        !crate::automation::user_control(self.window().shell.hwnd()) && self.closes(false)
    }
}
