//! The browser carrier for level-one workbook serving: the runtime is built first and the page attaches
//! to it as a face (HOST_LAYERS 4.9, 8.2). The wasm entry point is in `bin/`; this part is portable.
use calc_host::automation::HostRuntime;
use calc_host::portability::{HostKind, HostProfile};
use calc_host::{
    FormatProfile, HostOptions, HostSession, MemorySource, OpenPolicy, WorkBudget, blank_package,
};
use calc_skin::{AddinKind, AddinRoute, AddinWay, MacroPolicy};
use calc_host_vba::{ADDIN_STEPS, Placement, VbaAddins};
use calc_skin_host::{AddinDesk, AddinMacros, FileOrigin, MacroCarrier, PageAddins, SkinHost, page_addin_routes};
use std::{cell::RefCell, rc::Rc, sync::Arc};

mod office;
mod provider;
mod xll;
pub use office::{Engine, OfficeAddins};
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
    macros: AddinMacros,
}

impl Hosted {
    /// The browser's local date and time (a 1900-system serial), for VBA's Now and for `Application.OnTime`.
    pub fn set_local_clock(&self, clock: fn() -> f64) {
        calc_host_vba::files::set_local_clock(clock);
        self.runtime.set_scheduled_macro_clock(move || Some(clock()));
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
            page: PageAddins {
                vba: &mut self.vba.borrow_mut(),
                placement: Placement::new_book_in(&self.runtime),
                base,
                steps: ADDIN_STEPS,
                publish: &mut |functions| self.host.set_external_functions(functions),
            },
        })
    }

    /// Hand over what asynchronous add-in functions have answered since. Returns whether the workbook has
    /// something to calculate with it. A result whose formula no longer waits is dropped.
    /// So is one of several values that a streaming function gave since, but the last.
    pub fn deliver_addin_results(&self) -> bool {
        let mut settled = self.office.borrow().take_settled();
        settled.extend(self.xll.borrow().take_settled());
        let full = self.host.with_session(calc_skin::SelectionCause::Open, |session| session.host().calculates_everything());
        let news = self.office.borrow().streams.take_news(full);
        settled.extend(news.answers);
        if settled.is_empty() && news.updates.is_empty() {
            return false;
        }
        self.host.with_session(calc_skin::SelectionCause::Open, |session| {
            for (request, value) in settled {
                if let Some(token) = session.host().pending_async().into_iter().find(|token| token.request == request) {
                    session.complete_async(&token, value);
                }
            }
            for (topic, lease, sequence, value) in news.updates {
                session.update_rtd(topic, lease, sequence, value);
            }
        });
        self.host.has_pending_calculation()
    }

    /// End the streaming functions whose values no formula reads any more, once nothing calculates, and hand
    /// over what a calculation of every formula held up. Returns whether there is something to calculate.
    pub fn tend_streams(&self) -> bool {
        self.release_streams();
        let news = self.office.borrow().streams.has_news();
        news && self.deliver_addin_results()
    }

    fn release_streams(&self) {
        if self.host.has_pending_calculation() || self.runtime.macro_waits() {
            return;
        }
        let office = self.office.borrow();
        if office.streams.is_empty() {
            return;
        }
        self.host.with_session(calc_skin::SelectionCause::Open, |session| {
            // A formula may have read a stream and wait for another function before it shows anything.
            if !session.host().pending_async().is_empty() {
                return;
            }
            for (topic, lease) in office.streams.release(|topic, lease| session.host().reads_rtd_topic(topic, lease)) {
                session.retire_rtd(topic, lease);
            }
        });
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
        macros: AddinMacros::default(),
    })
}

#[cfg(test)]
mod addin_tests;

#[cfg(test)]
mod tests {
    use super::*;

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
        use calc_skin::{Envelope, MacroSecurity, Message, Operation, Packet, WorkbookReply, WorkbookRequest as R};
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
            assert!(matches!(&ran, Message::WorkbookReply(WorkbookReply::MacroRun(run)) if run.error.is_none()), "{ran:?}");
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
        ask(R::Open { name: "Callbacks.xlsm".into() }, Some(BOOK.to_vec()));
        arm();
        ask(R::Run(Operation::SetMacroSecurity(MacroSecurity::Off)), None);
        NOW.set(45_000.5);
        assert!(!hosted.run_due_macro() && !rang(), "macros are Off");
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
