//! What COM clients and COM add-ins have of the program. `no_com.rs` stands in for it where there is no COM.
use super::App;
use crate::addins::{ComAdmission, ComEntry, XllComRibbon};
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
    /// Which COM add-ins were admitted, and the object model's revision, when their ribbons were shown.
    ribbons_shown: RefCell<Option<(ComAdmission, u64)>>,
    /// The ribbon of each add-in as the page shows it, by its programmatic id.
    ribbons: RefCell<BTreeMap<String, calc_host_vba::RibbonDocument>>,
    registered_revision: Cell<u64>,
    /// The object model COM clients and add-ins reach: bound to the provisional workbook at start,
    /// and to Classic's workbook once Classic's page connects (dc-7e5b6).
    pub(super) automation: RefCell<Rc<WorkbookAutomation>>,
    pub(super) observer: RefCell<Rc<dyn calc_host::WorkbookEventObserver>>,
    /// The object models of the open workbooks that are not on show, by the runtime's identity: a COM client may hold
    /// objects of any of them, and hears their events.
    pub(super) kept: RefCell<BTreeMap<u64, (Rc<WorkbookAutomation>, Rc<dyn calc_host::WorkbookEventObserver>)>>,
    /// What the object models last saw of each open workbook (what it shows and its sheets), by the runtime's identity, to
    /// follow an open or a renamed sheet.
    pub(super) seen: RefCell<BTreeMap<u64, (calc_skin::WorkbookId, Vec<String>)>>,
    /// The objects that add-ins keep from one command to the next, where they use no COM.
    pub(super) objects: Rc<calc_object_model::addin_calls::AddinObjects>,
    /// Which COM add-ins were admitted, and the object model's revision, when their list was read.
    listed: RefCell<Option<(ComAdmission, u64)>>,
    /// How many connections COM clients had made when the program last found none left
    /// (dc-4ov5z): it acts again only after a new one.
    clients_answered: Cell<usize>,
    pub(super) panes: Rc<super::native_panes::NativePanes>,
    pub(super) sheet_controls: Rc<super::sheet_controls::SheetControlPanes>,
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
        let sheet_controls = Rc::new(super::sheet_controls::SheetControlPanes::new(window));
        runtime.set_sheet_control_host(Some(addins.projection_handle().sheet_controls(sheet_controls.clone())));
        let access = SessionAccess::Session(Rc::downgrade(session));
        runtime.close_for_programs_later();
        let (automation, observer) = crate::automation::bind_automation(addins, access, runtime, book)?;
        session.borrow_mut().set_workbook_event_observer(Some(observer.clone()));
        Ok(Self {
            server: RefCell::default(),
            publish: Cell::new(publish),
            start_addins: Cell::new(true),
            ribbon_busy: Cell::new(false),
            ribbons_shown: RefCell::default(),
            ribbons: RefCell::default(),
            registered_revision: Cell::new(0),
            automation: RefCell::new(automation),
            observer: RefCell::new(observer),
            kept: RefCell::default(),
            seen: RefCell::default(),
            objects: Rc::default(),
            listed: RefCell::new(None),
            clients_answered: Cell::new(0),
            panes,
            sheet_controls,
        })
    }

    /// A page connects, which has no sheet control's place yet.
    pub(super) fn page_connects(&self) {
        self.sheet_controls.page_connects();
    }

    /// Whether a COM client waits for the page to connect.
    pub(super) fn waits_for_page(&self) -> bool {
        self.publish.get()
    }

    /// The workbook has another name or place: [`App::sync_classic_automation`] reads it again.
    pub(super) fn workbook_renamed(&self) {
        self.seen.borrow_mut().clear();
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

    /// Closes the workbooks that a program closed in an event of theirs, now that the event has ended.
    pub(super) fn close_for_programs(&self) {
        let model = self.com.automation.borrow().clone();
        for why in model.close_for_programs() {
            eprintln!("dna-calc-desktop: a workbook that a program closed stays open: {}", why.description());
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

    /// Whether they started now.
    pub(super) fn start_com_addins_when_workbook_ready(&self) -> bool {
        if self.opening.borrow().is_some() || !self.com.start_addins.get() {
            return false;
        }
        // An add-in that is loading asks again at a later tick.
        let Ok(projection) = self.addins.try_borrow().map(|addins| addins.projection_handle()) else { return false };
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
        true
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

    /// Give the page what the COM add-ins have on the ribbon and in its context menus, where that changed.
    pub(super) fn update_ribbon(&self) {
        // Each belongs to an add-in on the list.
        self.list_com_addins();
        let listed = self.com.listed.borrow().clone();
        if listed.is_none() || *self.com.ribbons_shown.borrow() == listed || self.com.ribbon_busy.replace(true) {
            return;
        }
        if let Ok(projection) = self.addins.try_borrow().map(|addins| addins.projection_handle()) {
            self.com.ribbons_shown.replace(listed);
            match projection.com_ribbons() {
                Ok(ribbons) => {
                    let (of_xlls, own): (Vec<_>, Vec<_>) = ribbons.iter().partition(|shown| shown.xll.is_some());
                    for shown in own {
                        self.addin_list.show_com_ribbon(&shown.progid, &shown.ribbon, &shown.errors);
                    }
                    self.addin_list.set_xll_com_ribbons(of_xlls.into_iter().filter_map(|shown| Some(XllComRibbon {
                        file: shown.xll.clone()?,
                        progid: shown.progid.clone(),
                        ribbon: shown.ribbon.clone(),
                        wrong: shown.errors.clone(),
                    })).collect());
                    self.com.ribbons.replace(ribbons.into_iter().map(|shown| (shown.progid, shown.ribbon)).collect());
                }
                Err(why) => eprintln!("dna-calc-desktop: COM ribbon: {why}"),
            }
        }
        self.com.ribbon_busy.set(false);
    }

    pub(super) fn press_com_ribbon(&self, progid: &str, press: &calc_skin_host::RibbonPress) -> Result<(), String> {
        let shown = self.com.ribbons.borrow().get(progid).cloned().ok_or("The add-in has no buttons.")?;
        let projection = self.addins.try_borrow().map_err(|_| super::manage_addins::BUSY)?.projection_handle();
        match calc_skin_host::live_press(&shown, press)? {
            calc_skin_host::LivePress::Opens(menu) => projection.ribbon_menu_opens(progid, &menu),
            calc_skin_host::LivePress::Used(id, input) => projection.use_ribbon(progid, &id, input),
        }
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

    /// A command of an XLL that a person chose, from its menu or in the Add-ins window.
    pub(super) fn run_addin_command(&self, _: &str, command: &str, workbook: calc_skin::WorkbookId) -> Result<(), String> {
        if self.with_shown_host(|host| host.workbook()) != Some(workbook) {
            return Err("The workbook it was asked for is closed.".into());
        }
        if HostRuntime::thread_default().macro_waits() {
            return Err("A macro is waiting. Run the command when it has ended.".into());
        }
        self.sync_classic_automation();
        let ran = self.run_xll_command(command);
        self.post_primary_packets();
        ran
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
