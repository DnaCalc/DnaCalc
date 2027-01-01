//! The browser carrier for level-one workbook serving: the runtime is built first and the page attaches
//! to it as a face (HOST_LAYERS 4.9, 8.2). The wasm entry point is in `bin/`; this part is portable.
use calc_host::automation::HostRuntime;
use calc_host::c_api_macros::{DialogScreen, DialogStep};
use calc_host::dialog_page::{self, DialogPage};
use calc_host::portability::{HostKind, HostProfile};
use calc_host::{
    FormatProfile, HostOptions, HostSession, MemorySource, OpenPolicy, WorkBudget, blank_package,
};
use calc_skin::{AddinKind, AddinRoute, AddinWay, MacroPolicy};
use calc_host_vba::{MACRO_STEPS, Placement, VbaAddins, calcforms::MessageLink};
use calc_skin_host::{AddinDesk, AddinMacros, FileOrigin, MacroCarrier, PageAddins, SkinHost, page_addin_routes};
use std::{cell::RefCell, rc::Rc, sync::Arc};

mod provider;
mod xll;
pub use calc_skin_host::{OfficeAddins, OfficeEngine as Engine};
pub use xll::{StartXll, XllAddins};

/// The runtime of one worker and the skin host attached to its workbook.
pub struct Hosted {
    pub runtime: Rc<HostRuntime>,
    pub host: Rc<SkinHost>,
    pub workbook: u64,
    addins: Rc<AddinDesk>,
    vba: RefCell<VbaAddins>,
    office: RefCell<OfficeAddins>,
    xll: RefCell<XllAddins>,
    forms: RefCell<Option<Rc<MessageLink>>>,
    macros: AddinMacros,
}

impl Hosted {
    /// The browser's local date and time (a 1900-system serial), for VBA's Now and for `Application.OnTime`.
    pub fn set_local_clock(&self, clock: fn() -> f64) {
        calc_host_vba::files::set_local_clock(clock);
        self.runtime.set_scheduled_macro_clock(move || Some(clock()));
    }

    /// Show the UserForms of this worker's workbooks in the page, which `post` sends a message to.
    pub fn show_forms(&self, post: impl Fn(String) + 'static) {
        *self.forms.borrow_mut() = Some(MessageLink::start(post));
    }

    /// Show the dialog boxes and message boxes of add-ins in the page, which `page` waits for.
    pub fn show_addin_dialogs(&self, page: Rc<dyn DialogPage>) {
        let boxes = page.clone();
        // A page has no files of its own to list.
        let show = Rc::new(move |form: &str, hear: &mut dyn FnMut(&str) -> DialogStep| dialog_page::show(boxes.as_ref(), form, hear));
        self.runtime.set_dialog_box(DialogScreen { show, files: false });
        self.runtime.set_message_box(Rc::new(move |text, title, buttons| dialog_page::ask(page.as_ref(), text, title, buttons)));
    }

    /// Take a message of the page about its forms, and run what the person's input starts. Whether the page may
    /// have news of the workbook.
    pub fn take_form_message(&self, message: String) -> Result<bool, String> {
        let link = self.forms.borrow().clone().ok_or("this worker shows no forms")?;
        Ok(link.take(message)? && self.host.form_input_came()?)
    }

    /// Bring a form the input that came while its macro was not waiting for it yet. Whether the page may have news.
    pub fn take_waiting_form_input(&self) -> bool {
        let waits = self.forms.borrow().as_ref().is_some_and(|link| link.has_input());
        waits && self.host.form_input_came().unwrap_or(false)
    }

    /// Take the add-ins that run in Workers of their own: Office Add-ins, each script on an engine that
    /// `engine` makes, and C API add-ins rebuilt as `.wasm` files.
    pub fn run_worker_addins(&self, engine: Engine, xll: StartXll) {
        self.office.borrow_mut().engine = Some(engine);
        self.xll.borrow_mut().start = Some(xll);
        self.host.set_rtd_connector(self.office.borrow().streams.clone());
        self.worker_routes([(AddinKind::Office, AddinWay::Send), (AddinKind::Xll, AddinWay::Send)]);
    }

    /// Say why this page takes none of them: `reason` completes "because ...".
    pub fn refuse_worker_addins(&self, reason: &str) {
        let refused = |what: &str| AddinWay::Refused { reason: format!("{what} because {reason}.") };
        self.worker_routes([
            (AddinKind::Office, refused("Office Add-ins do not run here")),
            (
                AddinKind::Xll,
                refused(
                    "An XLL is a Windows program file, which a page cannot run. One rebuilt as a .wasm file does not \
                     run here",
                ),
            ),
        ]);
    }

    fn worker_routes(&self, ways: [(AddinKind, AddinWay); 2]) {
        let mut routes = page_addin_routes();
        routes.retain(|route| ways.iter().all(|(kind, _)| route.kind != *kind));
        routes.extend(ways.map(|(kind, way)| AddinRoute { kind, way }));
        self.addins.set_routes(routes);
    }

    /// Whether [`Self::serve_addins`] next loads an add-in that needs a started Worker.
    pub fn addin_worker_waits(&self) -> bool {
        matches!(self.addins.next_load(), Some(AddinKind::Office | AddinKind::Xll))
    }

    /// Load or unload the add-in the page asked for last. Returns whether the page has news of it.
    pub fn serve_addins(&self) -> bool {
        self.macros.tell_events(&self.host, &self.addins);
        // A macro that waits holds the workbook, and what is asked waits with it.
        if !self.addins.waits() || self.runtime.macro_waits() {
            return false;
        }
        let (mut office, mut xll) = (self.office.borrow_mut(), self.xll.borrow_mut());
        let base = provider::functions(&office, &xll);
        self.addins.serve(&mut provider::WorkerAddins {
            office: &mut office,
            xll: &mut xll,
            macros: &self.macros,
            host: &self.host,
            desk: &self.addins,
            page: PageAddins {
                vba: &mut self.vba.borrow_mut(),
                placement: Placement::new_book_in(&self.runtime),
                base,
                steps: MACRO_STEPS,
                publish: &mut |functions| self.host.set_external_functions(functions),
            },
        })
    }

    /// Hand over what asynchronous add-in functions have answered since: [`OfficeAddins::deliver`].
    pub fn deliver_addin_results(&self) -> bool {
        let settled = self.xll.borrow().take_settled();
        self.office.borrow().deliver(&self.host, settled)
    }

    /// End the streaming functions whose values no formula reads any more, once nothing calculates, and hand
    /// over what a calculation of every formula held up. Returns whether there is something to calculate.
    pub fn tend_streams(&self) -> bool {
        self.office.borrow().release_streams(&self.host);
        let news = self.office.borrow().streams.has_news();
        news && self.deliver_addin_results()
    }

    /// Run one `Application.OnTime` macro that is due, once the workbook has finished calculating. Returns
    /// whether one ran. A failure joins the workbook's event failures, as `dnacalc serve` reports it.
    pub fn run_due_macro(&self) -> bool {
        let ready = !self.host.has_pending_calculation();
        let Some(outcome) = self.runtime.run_due_scheduled_macro(ready) else { return false };
        self.host.with_session(calc_skin::SelectionCause::Macro { procedure: "Application.OnTime".into() }, |session| {
            if let Err(error) = outcome {
                session.record_scheduled_macro_failure(error.description());
            }
        });
        true
    }
}

/// Build the runtime, adopt a blank workbook with the interactive budget, then attach the page's skin host.
/// The workbook takes the regional settings of the browser's `language`, or en-US when it names no known
/// culture, as DNA Calc's worker does.
pub fn build(language: Option<&str>) -> Result<Hosted, String> {
    let locale = language
        .and_then(FormatProfile::for_culture)
        .or_else(|| FormatProfile::for_culture("en-US"));
    let runtime = HostRuntime::new();
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions { locale, ..HostOptions::default() },
    )
    .map_err(|error| format!("{error:?}"))?;
    session.set_calculation_budget(WorkBudget::evaluations(64));
    let workbook = runtime.adopt(Rc::new(RefCell::new(session)));
    let host = SkinHost::attach(runtime.clone(), workbook, false, HostProfile::new(HostKind::local()))
        .ok_or("the runtime did not hold the new workbook")?;
    host.follow_active_workbook();
    // The browser hands over a file's name and bytes and nothing on where it came from.
    host.start_file_macros(MacroCarrier::Page, MacroPolicy::default(), FileOrigin::Unknown)
        .map_err(|why| format!("macro policy: {why:?}"))?;
    let addins = AddinDesk::new(page_addin_routes());
    host.offer_addins(addins.clone());
    Ok(Hosted {
        runtime,
        host: Rc::new(host),
        workbook,
        addins,
        vba: RefCell::default(),
        office: RefCell::default(),
        xll: RefCell::default(),
        forms: RefCell::default(),
        macros: AddinMacros::default(),
    })
}

#[cfg(test)]
mod addin_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::{
        Envelope, MacroSecurity, Message, Operation, Packet, Prompt, SurfaceAnswer, SurfaceBody, SurfaceMessage, SurfaceRequest,
        WorkbookReply, WorkbookRequest as R,
    };
    use calc_skin_host::Connection;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_unknown_browser_language_reads_as_en_us() {
        for (language, culture) in [(None, "en-US"), (Some("tlh"), "en-US"), (Some("de-DE"), "de-DE")] {
            let hosted = build(language).unwrap();
            let session = hosted.runtime.session_of(hosted.workbook).unwrap();
            assert_eq!(session.borrow().host().options().locale, FormatProfile::for_culture(culture), "{language:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_page_host_attaches_to_the_runtime_session() {
        let hosted = build(None).unwrap();
        let held = hosted.runtime.session_of(hosted.workbook).expect("the runtime holds the workbook");
        let seen = hosted.host.with_session(calc_skin::SelectionCause::Open, |session| {
            std::ptr::eq(held.as_ptr(), session)
        });
        assert!(seen, "the skin host reads the runtime's own session, not a copy");
    }

    /// A reviewed macro's `Application.OnTime` procedure runs when the browser's clock reaches it, not before,
    /// and not after macros are turned off.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_reviewed_macros_timer_writes_the_workbook_when_it_is_due() {
        use calc_host::value::CellKey;
        use std::cell::Cell;
        thread_local!(static NOW: Cell<f64> = const { Cell::new(45_000.25) });
        const BOOK: &[u8] = include_bytes!("../../dna-calc-preview/tests/fixtures/macro-callbacks.xlsm");
        let hosted = build(None).unwrap();
        hosted.set_local_clock(|| NOW.get());
        let page = hosted.host.connect(
            calc_skin::Origin::User { view: calc_skin::ViewId("classic".into()) },
            calc_skin::WritePolicy::Commit,
        );
        page.welcome().unwrap();
        let ask = |request: R, bytes: Option<Vec<u8>>| {
            page.handle(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(request)), bytes }).envelope.message
        };
        let arm = || {
            ask(R::Run(Operation::SetMacroSecurity(MacroSecurity::Guarded)), None);
            let Message::WorkbookReply(WorkbookReply::MacroReview(review)) =
                ask(R::ReviewMacro { procedure: Some("Module1.ArmAt".into()) }, None) else { panic!("no review") };
            let ran = ask(R::Run(Operation::RunMacro { approval: review.approval.unwrap() }), None);
            assert!(matches!(&ran, Message::WorkbookReply(WorkbookReply::MacroRun(run)) if run.error.is_none() && run.denials.is_empty()), "{ran:?}");
        };
        let rang = || hosted.host.with_session(calc_skin::SelectionCause::Open, |session| {
            let sheet = session.host().sheets()[0].id();
            let at = CellKey::new(sheet, 3, 2).unwrap();
            session.host().input_cells(sheet).contains(&at)
        });
        ask(R::Open { name: "Callbacks.xlsm".into() }, Some(BOOK.to_vec()));
        arm();
        assert!(!hosted.run_due_macro() && !rang(), "it is not due yet");
        NOW.set(45_000.5);
        assert!(hosted.run_due_macro() && rang());
        assert!(!hosted.run_due_macro(), "it runs once");
        assert!(hosted.host.with_session(calc_skin::SelectionCause::Open, |session| session.screen_updating()));

        NOW.set(45_000.25);
        ask(R::Run(Operation::CloseWorkbook { workbook: hosted.host.file().unwrap().workbook }), None);
        ask(R::Open { name: "Callbacks.xlsm".into() }, Some(BOOK.to_vec()));
        arm();
        ask(R::Run(Operation::SetMacroSecurity(MacroSecurity::Off)), None);
        NOW.set(45_000.5);
        assert!(!hosted.run_due_macro() && !rang(), "macros are Off");
    }

    const ORDER_ENTRY: &[u8] = include_bytes!("../../../crates/calc-host-vba/tests/fixtures/calcforms/order-entry.xlsm");

    /// A worker whose page has opened the order form's workbook with `module` beside its own, and what the page
    /// was sent about forms.
    fn with_forms(module: &str, form: Option<&str>) -> (Hosted, Connection, Rc<RefCell<Vec<serde_json::Value>>>) {
        let hosted = build(None).unwrap();
        let sent = Rc::new(RefCell::new(Vec::new()));
        hosted.show_forms({
            let sent = sent.clone();
            move |message| sent.borrow_mut().push(serde_json::from_str(&message).unwrap())
        });
        let page = hosted.host.connect(
            calc_skin::Origin::User { view: calc_skin::ViewId("classic".into()) },
            calc_skin::WritePolicy::Commit,
        );
        page.welcome().unwrap();
        ask(&page, R::Open { name: "Orders.xlsm".into() }, Some(ORDER_ENTRY.to_vec()));
        hosted.host.with_session(calc_skin::SelectionCause::Open, |session| {
            let saved = session.host().vba_project(&Default::default()).unwrap().unwrap();
            let project = calc_vba::read_office_project(&saved.bytes)
                .and_then(|project| project.with_module("Steps", calc_vba::OfficeModuleKind::Standard, module))
                .and_then(|project| match form {
                    Some(code) => project.with_module("OrderEntryForm", calc_vba::OfficeModuleKind::Designer, code),
                    None => Ok(project),
                })
                .and_then(|project| project.to_blob())
                .unwrap();
            session.set_vba_project(project);
        });
        ask(&page, R::Run(Operation::SetMacroSecurity(MacroSecurity::Guarded)), None);
        (hosted, page, sent)
    }

    fn ask(page: &Connection, request: R, bytes: Option<Vec<u8>>) -> Option<Message> {
        page.handle_later(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(request)), bytes })
            .map(|reply| reply.envelope.message)
    }

    /// Run a macro as a person does. `None` when it waits for them.
    fn run_macro(page: &Connection, procedure: &str) -> Option<Message> {
        let review = ask(page, R::ReviewMacro { procedure: Some(procedure.into()) }, None);
        let Some(Message::WorkbookReply(WorkbookReply::MacroReview(review))) = review else { panic!("{review:?}") };
        ask(page, R::Run(Operation::RunMacro { approval: review.approval.expect("it may run") }), None)
    }

    fn cell(hosted: &Hosted, row: u32) -> String {
        hosted.host.with_session(calc_skin::SelectionCause::Open, |session| {
            let sheet = session.host().sheets()[0].id();
            match session.host().model().cell(calc_host::value::CellKey::new(sheet, row, 1).unwrap()) {
                Some(calc_host::CellInput::Text(text)) => text.text().to_string_lossy(),
                other => format!("{other:?}"),
            }
        })
    }

    /// A page's macros make workbooks, the page shows the active one, and View, Switch Windows leads back.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_o1yy3__a_page_shows_every_workbook_that_its_macros_make() {
        use calc_skin::{Budget, OpenWorkbooks, WorkbookPort, WorkbookQuery, query::{OpenWorkbooksOf, Query}};
        let (hosted, page, _) = with_forms(
            "Public Sub Books()\r\n Range(\"A1\").Value = \"first\"\r\n Workbooks.Add\r\n \
             Range(\"A1\").Value = \"second\"\r\n Workbooks.Add\r\nEnd Sub\r\n\
             Public Sub CloseOne()\r\n Workbooks(\"Book1\").Close False\r\nEnd Sub\r\n",
            None,
        );
        let frames = || while page.next_frame().unwrap().is_some() {};
        let open = || -> OpenWorkbooks {
            frames();
            let budget = Budget { cells: 1024, nodes: 1024, edges: 1024, bytes: 1 << 20, millis: 1000 };
            OpenWorkbooksOf::decode(page.ask(WorkbookQuery::OpenWorkbooks, budget).unwrap()).unwrap().body
        };
        let names = |open: &OpenWorkbooks| open.workbooks.iter().map(|book| (book.name.clone(), book.unsaved)).collect::<Vec<_>>();
        let shown = |open: &OpenWorkbooks| open.workbooks.iter().find(|book| book.workbook == open.shown).unwrap().name.clone();
        let switch = |name: &str| {
            let to = open().workbooks.into_iter().find(|book| book.name == name).unwrap().workbook;
            let done = ask(&page, R::Run(Operation::SwitchWorkbook { to }), None);
            assert!(matches!(done, Some(Message::WorkbookReply(WorkbookReply::Stamp(_)))), "{done:?}");
            assert_eq!(shown(&open()), name);
        };
        assert_eq!(names(&open()).len(), 1);
        let ran = run_macro(&page, "Steps.Books");
        assert!(matches!(ran, Some(Message::WorkbookReply(_))), "{ran:?}");
        let all = open();
        assert_eq!(names(&all), [("Orders.xlsm".into(), true), ("Book1".into(), true), ("Book2".into(), false)]);
        assert_eq!(shown(&all), "Book2");
        switch("Book1");
        assert_eq!(cell(&hosted, 1), "second");
        switch("Orders.xlsm");
        assert_eq!(cell(&hosted, 1), "first");
        run_macro(&page, "Steps.CloseOne");
        let left = open();
        assert_eq!((names(&left).len(), shown(&left)), (2, "Orders.xlsm".into()));
    }

    /// The macro waits at `Show` between two inputs, and goes on when the person has closed the form.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_modal_form_waits_for_the_person_while_the_worker_is_free() {
        let (hosted, page, sent) = with_forms(
            "Public Sub Ask()\r\n Range(\"A1\").Value = \"before\"\r\n OrderEntryForm.Show\r\n \
             Range(\"A2\").Value = OrderEntryForm.State()\r\nEnd Sub\r\n",
            None,
        );
        let started = run_macro(&page, "Steps.Ask");
        assert!(started.is_none(), "{started:?}");
        let open = sent.borrow()[0]["open"].clone();
        assert_eq!((&open["modal"], &open["caption"]), (&true.into(), &"CalcForms order entry".into()));
        assert!(hosted.runtime.macro_waits());
        assert_eq!(cell(&hosted, 1), "before");
        let turn = |turn: &str| {
            let message = serde_json::json!({ "form": open["form"], "turn": turn }).to_string();
            let taken = hosted.take_form_message(message);
            assert_eq!(taken, Ok(true), "{turn}: {:?} {:?}", hosted.runtime.macro_waits(), page.next_packets());
        };
        for letter in ["A", "d", "a"] {
            turn(&format!("char\t{letter}"));
        }
        turn("key\tkeydown\t13\t0");
        turn("key\tkeyup\t13\t0");
        assert!(hosted.runtime.macro_waits());
        // A step for a window that is not there leaves this one waiting.
        hosted.take_form_message(r#"{"form":999,"event":"close"}"#.into()).unwrap();
        assert!(hosted.runtime.macro_waits());
        turn("key\tkeydown\t27\t0");
        assert!(!hosted.runtime.macro_waits());
        assert_eq!(sent.borrow().last().unwrap()["close"], open["form"]);
        assert!(cell(&hosted, 2).starts_with("name=Ada;"), "{}", cell(&hosted, 2));
        assert!(cell(&hosted, 2).ends_with(";saved=1;status=Saved Ada: Bolt;visible=False"), "{}", cell(&hosted, 2));
        let ended = page.next_packets().unwrap().into_iter().any(|packet| {
            matches!(packet.envelope.message, Message::WorkbookReply(WorkbookReply::MacroRun(run)) if run.error.is_none() && run.denials.is_empty())
        });
        assert!(ended, "the page is told that the macro ended");
    }

    /// The page tells better letter widths some seconds after it has loaded. A form that is open then goes on working.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_form_takes_clicks_after_the_page_told_other_letter_widths() {
        let (hosted, page, sent) = with_forms("Public Sub Unused()\r\nEnd Sub\r\n", None);
        let greeter = include_bytes!("../../../crates/calc-host-vba/tests/fixtures/calcforms/workbook-greeter.xlsm");
        ask(&page, R::Open { name: "Greeter.xlsm".into() }, Some(greeter.to_vec()));
        ask(&page, R::Run(Operation::SetMacroSecurity(MacroSecurity::Guarded)), None);
        let letters = |width: u32| {
            let table = [vec![9000, 2000, 10000], vec![width; 95]].concat();
            let told = serde_json::json!({ "ranges": [[32, 126]], "tables": [table], "faces": [["Tahoma", [0, 0, 0, 0]]] });
            assert_eq!(hosted.take_form_message(format!("letters\t{told}")), Ok(false));
        };
        letters(5000);
        assert!(run_macro(&page, "GreeterEntry.ShowGreeter").is_some());
        let form = sent.borrow()[0]["open"]["form"].clone();
        letters(5500);
        for kind in ["mousedown", "mouseup"] {
            let message = serde_json::json!({ "form": form, "turn": format!("mouse\t{kind}\t234\t48\t1\t0") }).to_string();
            assert_eq!(hosted.take_form_message(message), Ok(true));
        }
        let failures = hosted.runtime.session_of(hosted.workbook).unwrap().borrow().workbook_event_failures().failures.clone();
        assert!(failures.is_empty(), "{failures:?}");
        let output = sent.borrow().iter().rev().find_map(|message| {
            let controls = message["state"]["controls"].as_array()?;
            controls.iter().find(|control| control["name"] == "Output").map(|control| control["caption"].clone())
        });
        assert_eq!(output, Some("Hello, Ada".into()));
    }

    /// As the Windows app opens a workbook whose `Workbook_Open` shows a form: the form comes, and opening goes on
    /// when the person has closed it.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_form_shown_while_a_workbook_opens_waits_in_the_windows_app() {
        for name in ["controls.xlsm", "pages.xlsm", "messages.xlsm"] {
            let file = format!("{}/../dnacalc/tests/fixtures/userforms/{name}", env!("CARGO_MANIFEST_DIR"));
            let runtime = HostRuntime::new();
            let blank = HostSession::open(
                Arc::new(MemorySource::new(blank_package())),
                &OpenPolicy::default(),
                HostOptions::default(),
            )
            .unwrap();
            let workbook = runtime.adopt(Rc::new(RefCell::new(blank)));
            let host = SkinHost::attach(runtime.clone(), workbook, false, HostProfile::new(HostKind::local())).unwrap();
            let policy = MacroPolicy::pinned_for_serve(MacroSecurity::Unguarded);
            host.start_file_macros(MacroCarrier::Desktop, policy, FileOrigin::Local).unwrap();
            let sent = Rc::new(RefCell::new(Vec::<serde_json::Value>::new()));
            let link = MessageLink::start({
                let sent = sent.clone();
                move |message| sent.borrow_mut().push(serde_json::from_str(&message).unwrap())
            });
            let page = host.connect(calc_skin::Origin::User { view: calc_skin::ViewId("classic".into()) }, calc_skin::WritePolicy::Commit);
            page.welcome().unwrap();
            let opened = ask(&page, R::Open { name: name.into() }, Some(std::fs::read(file).unwrap()));
            assert!(matches!(opened, Some(Message::WorkbookReply(_))), "{name}: {opened:?}");
            let failures = || runtime.session_of(workbook).unwrap().borrow().workbook_event_failures().failures.len();
            assert!(runtime.macro_waits() && failures() == 0, "{name}: {:?}", sent.borrow());
            let shown = || sent.borrow().iter().find_map(|message| message.get("open").map(|open| open["form"].clone()));
            if name == "messages.xlsm" {
                let packets = page.next_packets().unwrap();
                let prompt = packets.iter().find_map(|packet| match &packet.envelope.message {
                    Message::Surface(SurfaceMessage::Open(request)) => Some(request.clone()),
                    _ => None,
                });
                let SurfaceRequest { id, incarnation, revision, .. } = prompt.expect("the form's code asks first");
                let yes = SurfaceAnswer::Button(6);
                ask(&page, R::AnswerSurface { id, incarnation, revision, answer: yes }, None);
            }
            let form = shown().expect(name);
            assert!(link.take(serde_json::json!({ "form": form, "event": "close" }).to_string()).unwrap());
            host.form_input_came().unwrap();
            assert!(!runtime.macro_waits() && failures() == 0, "{name}: {:?}", page.next_packets());
            assert!(sent.borrow().iter().any(|message| message.get("close") == Some(&form)), "{name}");
        }
    }

    /// Messages of the form's own code wait too, a run that fails leaves no window, and forms go on working after it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_forms_messages_wait_and_forms_work_after_a_run_that_failed() {
        let (hosted, page, sent) = with_forms(
            "Public Sub Ask()\r\n OrderEntryForm.Show\r\n Range(\"A1\").Value = \"after\"\r\nEnd Sub\r\n\
             Public Sub Beside()\r\n OrderEntryForm.Show vbModeless\r\nEnd Sub\r\n",
            Some(
                "Private Sub UserForm_Activate()\r\n MsgBox \"Welcome\"\r\nEnd Sub\r\n\
                 Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)\r\n\
                 Select Case MsgBox(\"Leave?\", vbYesNoCancel)\r\n Case vbNo\r\n Cancel = 1\r\n\
                 Case vbCancel\r\n Do\r\n Loop\r\n End Select\r\nEnd Sub\r\n\
                 Private Sub UserForm_Click()\r\n Range(\"A2\").Value = Range(\"A2\").Value & \"x\"\r\nEnd Sub\r\n",
            ),
        );
        let answer = |text: &str, button: i32| {
            let packets = page.next_packets().unwrap();
            let prompt = packets.iter().find_map(|packet| match &packet.envelope.message {
                Message::Surface(SurfaceMessage::Open(request)) => Some(request.clone()),
                _ => None,
            });
            let prompt = prompt.unwrap_or_else(|| panic!("no {text}: {packets:?}"));
            assert!(matches!(&prompt.body, SurfaceBody::Prompt(Prompt::MsgBox { text: shown, .. }) if shown == text), "{prompt:?}");
            let SurfaceRequest { id, incarnation, revision, .. } = prompt;
            ask(&page, R::AnswerSurface { id, incarnation, revision, answer: SurfaceAnswer::Button(button) }, None);
        };
        let form = || sent.borrow().iter().rev().find_map(|message| message.get("open").map(|open| open["form"].clone())).unwrap();
        let tell = |mut message: serde_json::Value| {
            message["form"] = form();
            hosted.take_form_message(message.to_string()).unwrap()
        };
        let close = || tell(serde_json::json!({ "event": "close" }));
        let click = || for kind in ["mousedown", "mouseup"] {
            tell(serde_json::json!({ "turn": format!("mouse\t{kind}\t2\t2\t1\t0") }));
        };
        assert!(run_macro(&page, "Steps.Ask").is_none());
        answer("Welcome", 1);
        close();
        answer("Leave?", 7);
        assert!(hosted.runtime.macro_waits(), "No keeps it open");
        click();
        assert_eq!(cell(&hosted, 2), "x");
        close();
        // Its code never ends, until the person stops it: then the window goes too.
        thread_local!(static NOW: std::cell::Cell<f64> = const { std::cell::Cell::new(46_000.0) });
        hosted.set_local_clock(|| NOW.get());
        answer("Leave?", 2);
        assert!(hosted.host.advance() && hosted.runtime.macro_waits());
        NOW.set(46_001.0);
        assert!(hosted.host.advance());
        let packets = page.next_packets().unwrap();
        let stop = packets.iter().find_map(|packet| match &packet.envelope.message {
            Message::Surface(SurfaceMessage::Open(request)) => Some(request.clone()),
            _ => None,
        });
        let SurfaceRequest { id, incarnation, revision, body: SurfaceBody::Alert(alert), .. } = stop.expect("a box") else {
            panic!("{packets:?}")
        };
        ask(&page, R::AnswerSurface { id, incarnation, revision, answer: SurfaceAnswer::Choice(alert.default) }, None);
        assert!(!hosted.runtime.macro_waits());
        assert_eq!(sent.borrow().last().unwrap()["close"], form());
        assert_eq!((cell(&hosted, 1).as_str(), cell(&hosted, 2).as_str()), ("None", "x"));

        // Its macro ends at once. The form becomes active after it, and its message waits by itself.
        assert!(run_macro(&page, "Steps.Beside").is_some());
        answer("Welcome", 1);
        assert!(!hosted.runtime.macro_waits());
        click();
        assert_eq!(cell(&hosted, 2), "xx");
        close();
        answer("Leave?", 7);
        click();
        close();
        answer("Leave?", 6);
        assert_eq!(cell(&hosted, 2), "xxx");
        assert_eq!(sent.borrow().last().unwrap()["close"], form());
    }

    /// dc-6n34w remainder (dc-x13zl item 3): not only the same session, but the runtime's other scopes reach
    /// the page. An `Application.StatusBar` command and a macro's Select through the runtime (what the object
    /// model and a VBA project do) arrive on the page's connection.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_runtime_scope_reaches_the_page_connection() {
        use calc_host::automation::{Actor, AppCommand, ViewCommand};
        use calc_host::value::{CellKey, Selection};
        use calc_skin::{Event, SelectionCause, ViewId, WorkbookPort, WritePolicy};
        let hosted = build(None).unwrap();
        let page = hosted.host.connect(calc_skin::Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        while page.next_frame().unwrap().is_some() {}
        let held = hosted.runtime.session_of(hosted.workbook).unwrap();
        let sheet = held.borrow().host().sheets()[0].id();
        let at = CellKey::new(sheet, 3, 2).unwrap();
        hosted.runtime.execute_app(Actor::Macro, AppCommand::SetStatusBar(Some("From a macro".into()))).unwrap();
        hosted
            .runtime
            .execute_view(Actor::Macro, ViewCommand::Select { window: 1, workbook: hosted.workbook, selection: Selection::cell(at) })
            .unwrap();
        let mut events = Vec::new();
        while let Some(frame) = page.next_frame().unwrap() {
            events.extend(frame.events);
        }
        assert!(events.contains(&Event::StatusBar { text: Some("From a macro".into()) }), "{events:?}");
        assert!(
            events.iter().any(|e| matches!(e, Event::Selection { cause: SelectionCause::Macro { .. }, selection }
                if selection.active == Some(calc_skin::grid::Key::of(at)))),
            "{events:?}"
        );
    }
}
