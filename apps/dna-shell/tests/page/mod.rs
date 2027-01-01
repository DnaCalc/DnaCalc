//! The page core joined to the real workbook service by packets, as a carrier joins them.
//! Shared by the shell's native session tests.
#![allow(dead_code)]

use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, blank_package};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{WorkbookPort, query::Query};
use calc_skin::{Budget, Interest, Message, Origin, Packet, ViewId, WorkbookRequest, WritePolicy, query};
use calc_skin_host::{Connection, SkinHost};
use dna_kit::{Focus, KeyInput, Live, Registry, Session};
use leptos::prelude::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

/// The page's budget with a minute of wall clock. These tests check what the reads answer, and a
/// busy host needs longer than the page's 100 ms; the counts and the product's budget are unchanged
/// (dc-8vk22, as dc-gj96n).
pub const BUDGET: Budget = Budget { millis: 60_000, ..dna_kit::PAGE_BUDGET };

/// The page's own reads on [`BUDGET`]'s clock.
pub fn patient(mut packet: Packet) -> Packet {
    if let Message::WorkbookRequest(WorkbookRequest::Ask { budget, .. } | WorkbookRequest::Watch { budget, .. }) =
        &mut packet.envelope.message
    {
        budget.millis = budget.millis.max(BUDGET.millis);
    }
    packet
}

pub fn format_of(page: &Page, area: Area) -> calc_skin::CellFormatFacts {
    let request = query::CellFormatFor { areas: vec![area], active: area.0 };
    query::CellFormatFor::decode(page.port.ask(request.request(), BUDGET).unwrap()).unwrap().body
}

pub struct Page {
    pub host: SkinHost,
    pub port: Connection,
    pub sent: Rc<RefCell<VecDeque<Packet>>>,
    pub session: Session,
    pub sheet: Sheet,
    pub registry: Registry,
    _owner: Owner,
}

impl Page {
    pub fn open() -> Self {
        Self::from_workbook(
            HostSession::open(
                Arc::new(MemorySource::new(blank_package())),
                &OpenPolicy::default(),
                HostOptions::default(),
            )
            .unwrap(),
        )
    }

    /// A page whose window shows one of several open workbooks, as the program's own and the browser's are.
    pub fn following() -> Self {
        let blank = Arc::new(MemorySource::new(blank_package()));
        let workbook = HostSession::open(blank, &OpenPolicy::default(), HostOptions::default()).unwrap();
        let host = SkinHost::new(workbook);
        host.follow_active_workbook();
        Self::on(host, |_| {}, dna_kit::arrange::Startup::default())
    }

    pub fn from_workbook(workbook: HostSession) -> Self {
        Self::with_registry(workbook, |registry| {
            dna_view_classic::install(registry);
            dna_view_inspector::install(registry);
            dna_view_notebook::install(registry);
            dna_view_map::install(registry);
            dna_view_board::install(registry);
            dna_view_whatif::install(registry);
            dna_view_app::install(registry);
            dna_view_custom::install(registry);
            // The window's own tool, as the browser page and the desktop install it.
            dna_view_explorer::install_docked(registry);
        })
    }

    /// A page with the views and the panels `install` registers, and no others.
    /// Inspector is a panel only. A test of Inspector as a view names it in the window's arrangement, as an
    /// installation or a person can.
    #[allow(dead_code)]
    pub fn offer_inspector_view(&self) {
        let now = self.session.arrangement().unwrap();
        let mut views: Vec<ViewId> = now.resolved.stages().cloned().collect();
        views.insert(1, ViewId("inspector".into()));
        let first = views[0].clone();
        let all = calc_skin::Arrangement { tools: now.resolved.tools.clone(), ..calc_skin::Arrangement::chosen(views, first) };
        dna_kit::arrange::choose(self.session, Some(all)).unwrap();
        self.settle();
    }

    pub fn with_registry(workbook: HostSession, install: impl FnOnce(&mut Registry)) -> Self {
        Self::started(workbook, install, dna_kit::arrange::Startup::default())
    }

    /// A window as its program starts it: with a deployment, the person's settings, or both.
    pub fn started(
        workbook: HostSession,
        install: impl FnOnce(&mut Registry),
        startup: dna_kit::arrange::Startup,
    ) -> Self {
        Self::on(SkinHost::new(workbook), install, startup)
    }

    pub fn on(host: SkinHost, install: impl FnOnce(&mut Registry), startup: dna_kit::arrange::Startup) -> Self {
        let page = Self::starting(host, install, startup);
        page.settle();
        page
    }

    /// A window that has asked for its workbook and has no answer yet.
    pub fn starting(host: SkinHost, install: impl FnOnce(&mut Registry), startup: dna_kit::arrange::Startup) -> Self {
        let owner = Owner::new();
        owner.set();
        let sheet = host.with_session(calc_skin::SelectionCause::Open, |session| Sheet::of(session.host().sheets()[0].id()));
        let port = host.connect(
            Origin::User {
                view: ViewId(dna_view_classic::ID.into()),
            },
            WritePolicy::Commit,
        );
        let sent = Rc::new(RefCell::new(VecDeque::new()));
        let session = Session::new(ViewId(dna_view_classic::ID.into()), {
            let sent = sent.clone();
            move |packet| sent.borrow_mut().push_back(patient(packet))
        });
        let mut registry = Registry::default();
        install(&mut registry);
        dna_grid::stage::install_blocks(&mut registry);
        dna_shell::workbook::install_blocks(&mut registry);
        dna_shell::workbook::start(&registry, session, startup);
        Self {
            host,
            port,
            sent,
            session,
            sheet,
            registry,
            _owner: owner,
        }
    }

    /// Carries packets both ways until neither side has anything to say.
    pub fn settle(&self) {
        self.carry();
    }

    /// [`Self::settle`], counting the selections the page asked for on the way.
    pub fn carry(&self) -> usize {
        let mut selects = 0;
        loop {
            let mut moved = false;
            loop {
                let Some(packet) = self.sent.borrow_mut().pop_front() else {
                    break;
                };
                selects += usize::from(matches!(
                    packet.envelope.message,
                    Message::WorkbookRequest(WorkbookRequest::Select { .. } | WorkbookRequest::Navigate(_))
                ));
                self.session.deliver(self.port.handle(packet));
                moved = true;
            }
            while self.host.advance() {}
            for packet in self.port.next_packets().unwrap() {
                self.session.deliver(packet);
                moved = true;
            }
            if !moved {
                return selects;
            }
        }
    }

    /// Carries packets both ways, and leaves the calculation where it is.
    pub fn settle_page_only(&self) {
        loop {
            let request = self.sent.borrow_mut().pop_front();
            let packets = match request {
                Some(packet) => vec![self.port.handle(packet)],
                None => self.port.next_packets().unwrap(),
            };
            if packets.is_empty() {
                return;
            }
            for packet in packets {
                self.session.deliver(packet);
            }
        }
    }

    pub fn at(&self, row: u32, column: u32) -> Key {
        Key(self.sheet.0, self.sheet.1, row, column)
    }

    pub fn press(&self, key: &str, focus: Focus) -> bool {
        let taken = self.send(key, focus);
        self.settle();
        taken
    }

    /// The key alone: nothing comes from the workbook yet.
    #[allow(dead_code)]
    pub fn send(&self, key: &str, focus: Focus) -> bool {
        let mut parts = key.split('+');
        let key = parts.next_back().unwrap();
        let modifiers: Vec<_> = parts.collect();
        self.session.key(
            &KeyInput {
                key: key.to_owned(),
                ctrl: modifiers.contains(&"Ctrl"),
                alt: modifiers.contains(&"Alt"),
                shift: modifiers.contains(&"Shift"),
                meta: false,
                alt_graph: false,
                composing: false,
            },
            focus,
        )
    }

    /// What a view that watches the page of `at` is told about the cell.
    pub fn shown(&self, at: Key) -> String {
        let cells = self.session.following::<query::Cells>();
        let query = query::Cells {
            interest: Interest::Area(dna_grid::page_of(at)),
        };
        cells.at(Some(query.clone()));
        self.settle();
        let Live::Ready(window) = cells.at(Some(query)) else {
            panic!("the cells of the page did not arrive");
        };
        cells.at(None);
        self.settle();
        window
            .body
            .cells
            .into_iter()
            .find(|cell| cell.at == at)
            .map(|cell| cell.text)
            .unwrap_or_default()
    }
}
