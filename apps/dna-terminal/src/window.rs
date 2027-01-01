//! The window: the client of the contract, the watches it keeps, and the state that is this window's own.

use crate::app::App;
use crate::ask::Ask;
use crate::cells::Colors;
use crate::clipboard::Clipboard;
use crate::entry::Pointing;
use crate::keys::Mouse;
use crate::sheet::Layout;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    Answer, Batch, BindingSnapshot, Budget, CellWindow, Change, Interest, Message, ModelChange, Operation, Page, Refusal, Selection, SourceRef,
    Stamp, ViewId, WorkbookSummary, WorksheetGeometry, decode, query,
};
use dna_skin_runtime::Live;
use dna_skin_runtime::client::{Changes, Client, PAGE_BUDGET, Seam, Watch};
use dna_skin_runtime::commands::{CommandId, CommandTable, Context, InputMode, Invocation, Keymap};
use dna_skin_runtime::movement::{LAST_COLUMN, LAST_ROW};
use dna_skin_runtime::view::Installed;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Messages of the contract as a carrier brings them: the control text and the bytes that belong to it.
pub type Packets = Vec<(String, Option<Vec<u8>>)>;

/// What the window asks of the program it runs in.
pub trait Host {
    /// Carries one message to the workbook and brings back what the workbook says.
    fn send(&mut self, control: &str, bytes: Option<Vec<u8>>) -> Packets;
    /// Lets the workbook work for a moment, and brings back what changed.
    fn tick(&mut self, elapsed: Duration) -> Packets;
    /// Whether a calculation is under way, so that the next [`Host::tick`] should not wait.
    fn calculating(&self) -> bool;
    /// Reads the file at `path`: the workbook's name and its bytes.
    fn read(&mut self, path: &str) -> Result<(String, Vec<u8>), String>;
    /// The workbook read from `path` is open now.
    fn opened(&mut self, path: &str);
    fn exists(&self, path: &str) -> bool;
    /// Whether the workbook's own file at `path` holds something else than this window read or saved there last.
    fn changed_elsewhere(&self, path: &str) -> bool;
    /// Where the workbook's file is, when it has one.
    fn location(&self) -> Option<String>;
    /// Whether the workbook has macros that a file named `path` cannot hold.
    fn loses_macros(&self, path: &str) -> bool;
    /// Writes the workbook to `path`, which is its place from then on. `Ok(false)` when the workbook itself
    /// cancelled it. `drop_macros`: the person agreed that macros the file cannot hold are left out.
    fn save(&mut self, path: &str, drop_macros: bool) -> Result<bool, String>;
}

/// The cells of a full screen: more than a page asks at once, and near at hand here.
const SCREEN_BUDGET: Budget = Budget { cells: 65_536, bytes: 32 * 1024 * 1024, ..PAGE_BUDGET };

/// A watch and what it is for. Aimed again only when that changes.
struct Aimed<Q: query::Query>(Option<(Q, Watch<Q>)>);

impl<Q: query::Query> Default for Aimed<Q> {
    fn default() -> Self {
        Self(None)
    }
}

impl<Q: query::Query> Aimed<Q> {
    fn aim(&mut self, client: &mut Client, wanted: Option<Q>, budget: Budget) {
        if self.0.as_ref().map(|(query, _)| query) == wanted.as_ref() {
            return;
        }
        if let Some((_, watch)) = self.0.take() {
            client.unwatch(watch);
        }
        self.0 = wanted.map(|query| (query.clone(), client.watch_with_budget(query, budget)));
    }

    fn read(&self, client: &Client) -> Live<Answer<Q::Answer>> {
        self.0.as_ref().map_or(Live::Idle, |(_, watch)| client.read(*watch))
    }
}

#[derive(Default)]
struct Watches {
    summary: Aimed<query::Summary>,
    geometry: Aimed<query::Geometry>,
    entry: Aimed<query::Formula>,
    cells: Aimed<query::Cells>,
    figures: Aimed<query::SelectionStatsOf>,
    calculation: Aimed<query::CalcState>,
    /// What the workbook holds for views, its App among it.
    part: Aimed<query::ViewPartOf>,
    app: Aimed<query::ConsistentBindings>,
}

/// A run of Tab: Enter after it goes back under the cell it began at.
#[derive(Clone, Copy)]
pub(crate) struct TabRun {
    pub current: Key,
    pub start_column: u32,
}

/// What this window keeps for itself, beside what the client holds.
#[derive(Default)]
pub(crate) struct View {
    /// The first scrolling row and column of each sheet.
    pub scroll: BTreeMap<Sheet, (u32, u32)>,
    /// The size of the screen in characters.
    pub size: (u16, u16),
    /// The caret in the open draft, in UTF-16 units.
    pub caret: usize,
    pub pointing: Option<Pointing>,
    pub ask: Option<Ask>,
    /// The workbook's App, while it shows in place of the sheet.
    pub app: Option<App>,
    pub tab_run: Option<TabRun>,
    pub clipboard: Clipboard,
    pub find: Option<String>,
    pub mouse: Mouse,
    /// The name to offer for a new workbook's file.
    pub offered_path: Option<String>,
    pub colors: Colors,
    pub quit: bool,
    /// The selection moved, so the screen has to show it.
    follow: bool,
    /// It grew, so its corner away from the active cell is what the screen has to show.
    corner: bool,
    /// The sheet whose place on the screen was restored or chosen last.
    shown_sheet: Option<Sheet>,
    /// The cells drawn last on their sheet, shown while the next ones are read.
    held: Option<(Sheet, Rc<Vec<calc_skin::WorkbookCell>>)>,
}

type AfterCommit = Box<dyn FnOnce(Stamp)>;

struct Inner {
    client: RefCell<Client>,
    host: RefCell<Box<dyn Host>>,
    watches: RefCell<Watches>,
    view: RefCell<View>,
    commands: RefCell<CommandTable>,
    keymap: RefCell<Keymap>,
    after_commit: RefCell<Option<AfterCommit>>,
    pumping: Cell<bool>,
}

/// The one workbook window of a terminal. Cheap to clone: every clone is the same window.
#[derive(Clone)]
pub struct Window(Rc<Inner>);

pub(crate) struct WeakWindow(Weak<Inner>);

impl WeakWindow {
    pub fn upgrade(&self) -> Option<Window> {
        self.0.upgrade().map(Window)
    }
}

impl Window {
    /// A window over `host`'s workbook, with the commands and keys of `installed`.
    pub fn new(host: Box<dyn Host>, installed: &Installed) -> Self {
        let window = Self(Rc::new(Inner {
            client: RefCell::default(),
            host: RefCell::new(host),
            watches: RefCell::default(),
            view: RefCell::new(View { size: (80, 24), ..View::default() }),
            commands: RefCell::default(),
            keymap: RefCell::default(),
            after_commit: RefCell::default(),
            pumping: Cell::new(false),
        }));
        let (commands, keymap) = crate::commands::installed(&window, installed);
        *window.0.commands.borrow_mut() = commands;
        *window.0.keymap.borrow_mut() = keymap;
        window.update(|_| Changes::default());
        window
    }

    /// A window for a command to hold, which the window itself owns.
    pub(crate) fn downgrade(&self) -> WeakWindow {
        WeakWindow(Rc::downgrade(&self.0))
    }

    // The client

    pub(crate) fn peek<T>(&self, read: impl FnOnce(&Client) -> T) -> T {
        read(&self.0.client.borrow())
    }

    pub(crate) fn view<T>(&self, call: impl FnOnce(&mut View) -> T) -> T {
        call(&mut self.0.view.borrow_mut())
    }

    pub(crate) fn host<T>(&self, call: impl FnOnce(&mut dyn Host) -> T) -> T {
        call(self.0.host.borrow_mut().as_mut())
    }

    /// One call into the client, then every message that follows from it until both sides are quiet. The carrier
    /// answers at once, so a question asked here is mostly answered when this returns.
    pub(crate) fn update(&self, call: impl FnOnce(&mut Client) -> Changes) {
        let changes = call(&mut self.0.client.borrow_mut());
        let typed = changes.typed;
        self.changed(changes);
        if typed {
            self.end_copy();
        }
        self.pump();
    }

    fn pump(&self) {
        // A completion that calls back in only queues its messages: the loop below sends them.
        if self.0.pumping.replace(true) {
            return;
        }
        loop {
            self.aim();
            let settled = self.0.client.borrow_mut().settle();
            self.changed(settled);
            let packets = self.0.client.borrow_mut().take_outbox();
            let mut quiet = packets.is_empty();
            for packet in packets {
                let control = serde_json::to_string(&packet.envelope).expect("the contract's messages serialize");
                let answers = self.0.host.borrow_mut().send(&control, packet.bytes);
                self.receive(answers);
            }
            let completions = self.0.client.borrow_mut().take_completions();
            quiet &= completions.is_empty();
            completions.into_iter().for_each(|complete| complete());
            // Showing the selection can take another round.
            if quiet && !self.follow() {
                break;
            }
        }
        self.0.pumping.set(false);
    }

    /// Scrolls to a selection that moved. `false` when there was none.
    fn follow(&self) -> bool {
        let (follow, corner) = self.view(|view| {
            let follow = std::mem::take(&mut view.follow);
            (follow, follow && std::mem::take(&mut view.corner))
        });
        let (true, Some(active)) = (follow, self.active()) else { return false };
        let mut to = active;
        if let (true, [area]) = (corner, self.areas().as_slice()) {
            to = area.opposite(active);
            // The far end of a whole row or column is no place to go to.
            if (area.0.2, area.1.2) == (1, LAST_ROW) {
                to.2 = active.2;
            }
            if (area.0.3, area.1.3) == (1, LAST_COLUMN) {
                to.3 = active.3;
            }
        }
        self.show(to);
        true
    }

    /// The next selection is one that grows: see [`View::corner`].
    pub(crate) fn follow_corner(&self) {
        self.view(|view| view.corner = true);
    }

    fn receive(&self, answers: Packets) {
        for (control, bytes) in answers {
            let packet = decode(control.as_bytes(), bytes).unwrap_or_else(|reason| calc_skin::Packet {
                envelope: calc_skin::Envelope::new(0, Message::Failure(reason)),
                bytes: None,
            });
            let changes = self.0.client.borrow_mut().deliver(packet);
            self.changed(changes);
        }
    }

    /// The few things a change of the client moves here.
    fn changed(&self, changes: Changes) {
        if changes.edit && self.peek(|client| client.edit().is_none()) {
            self.view(|view| view.pointing = None);
        }
        if changes.selection {
            self.view(|view| {
                let active = self.peek(Client::active);
                view.follow = true;
                view.tab_run = view.tab_run.filter(|run| Some(run.current) == active);
            });
        }
        let idle = changes.seam && self.peek(|client| matches!(client.seam(), Seam::Idle));
        let after = (changes.committed.is_some() || idle).then(|| self.0.after_commit.borrow_mut().take()).flatten();
        if let (Some(stamp), Some(after)) = (changes.committed, after) {
            after(stamp);
        }
    }

    /// Points the watches at what the screen shows now.
    fn aim(&self) {
        let client = &mut *self.0.client.borrow_mut();
        let mut watches = self.0.watches.borrow_mut();
        watches.part.aim(client, Some(query::ViewPartOf), PAGE_BUDGET);
        let page = ready(watches.part.read(client)).and_then(|part| {
            let view = self.0.view.borrow();
            let app = view.app.as_ref().filter(|app| !app.aside)?;
            crate::app::page_of(&part).ok().map(|page| crate::app::reads(&page, app))
        });
        watches.app.aim(client, page, SCREEN_BUDGET);
        let active = client.active();
        let sheet = active.map(|at| Sheet(at.0, at.1));
        watches.summary.aim(client, Some(query::Summary), PAGE_BUDGET);
        watches.calculation.aim(client, Some(query::CalcState), PAGE_BUDGET);
        watches.entry.aim(client, active.map(|at| query::Formula { at }), PAGE_BUDGET);
        watches.geometry.aim(client, sheet.map(|sheet| query::Geometry { sheet }), PAGE_BUDGET);
        let several = client.selection().and_then(|selection| match &selection.target {
            SourceRef::Cells { areas, .. } if !client.mode().editing() => Some(areas.clone()),
            _ => None,
        }).filter(|areas| areas.len() > 1 || areas.iter().any(|area| area.0 != area.1));
        watches.figures.aim(client, several.map(|areas| query::SelectionStatsOf { areas }), SCREEN_BUDGET);
        let (Some(at), Live::Ready(geometry)) = (active, watches.geometry.read(client)) else { return };
        let mut view = self.0.view.borrow_mut();
        let sheet = Sheet(at.0, at.1);
        if view.shown_sheet != Some(sheet) {
            view.shown_sheet = Some(sheet);
            if !view.scroll.contains_key(&sheet) {
                let window = self.clone();
                // The place the file was saved at, unless the active cell is not in it.
                client.ask_scroll(sheet, move |place| {
                    if let Some((row, column, _)) = place {
                        window.view(|view| view.scroll.insert(sheet, (row, column)));
                        window.show_active();
                    }
                });
            }
        }
        let layout = Layout::new(&geometry.body, sheet, view.scroll.get(&sheet).copied(), view.size);
        watches.cells.aim(client, Some(query::Cells { interest: Interest::Areas(layout.areas()) }), SCREEN_BUDGET);
    }

    /// Lets the workbook work. `true` when something on the screen may have changed.
    pub fn tick(&self, elapsed: Duration) -> bool {
        let packets = self.0.host.borrow_mut().tick(elapsed);
        let changed = !packets.is_empty();
        self.receive(packets);
        if changed {
            self.pump();
        }
        let requests = self.0.client.borrow_mut().take_macro_views();
        for request in requests {
            match request {
                calc_skin::ViewRequest::PressKeys { keys } => self.press_sent(keys),
                calc_skin::ViewRequest::ScrollTo { sheet, row, column, show_active } => {
                    self.view(|view| view.scroll.insert(sheet, (row, column)));
                    if show_active {
                        self.show_active();
                    }
                    self.pump();
                }
                _ => {}
            }
        }
        changed
    }

    pub fn calculating(&self) -> bool {
        self.0.host.borrow().calculating()
    }

    pub fn quits(&self) -> bool {
        self.view(|view| view.quit)
    }

    /// The screen has this many columns and rows of characters.
    pub fn resize(&self, columns: u16, rows: u16) {
        if self.view(|view| std::mem::replace(&mut view.size, (columns, rows))) != (columns, rows) {
            self.show_active();
            self.pump();
        }
    }

    // What the workbook says

    pub(crate) fn summary(&self) -> Option<WorkbookSummary> {
        ready(self.0.watches.borrow().summary.read(&self.0.client.borrow()))
    }

    /// What the terminal's own title says: the file, with a star when it changed since it was saved.
    pub(crate) fn title(&self) -> String {
        self.summary().map_or_else(|| calc_identity::THIS.name.into(), |book| {
            format!("{}{} - DNA Calc", if book.edited || book.layout_edited { "*" } else { "" }, book.name).replace(char::is_control, " ")
        })
    }

    pub(crate) fn geometry(&self) -> Option<WorksheetGeometry> {
        ready(self.0.watches.borrow().geometry.read(&self.0.client.borrow()))
    }

    pub(crate) fn calculation(&self) -> Option<query::CalcStatus> {
        ready(self.0.watches.borrow().calculation.read(&self.0.client.borrow()))
    }

    /// The page of the workbook's App.
    pub(crate) fn app_page(&self) -> Result<Page, String> {
        crate::app::page_of(&self.view_part().ok_or("The workbook is still being read.")?)
    }

    pub(crate) fn view_part(&self) -> Option<query::ViewPartFacts> {
        ready(self.0.watches.borrow().part.read(&self.0.client.borrow()))
    }

    pub(crate) fn app_values(&self) -> Option<BindingSnapshot> {
        ready(self.0.watches.borrow().app.read(&self.0.client.borrow()))
    }

    /// The window shows something else now: the watches follow.
    pub(crate) fn aim_again(&self) {
        self.update(|_| Changes::default());
    }

    pub(crate) fn figures(&self) -> Option<calc_skin::SelectionStats> {
        ready(self.0.watches.borrow().figures.read(&self.0.client.borrow()))
    }

    /// The active cell's entry as the formula bar shows it.
    pub(crate) fn entry(&self) -> Option<String> {
        ready(self.0.watches.borrow().entry.read(&self.0.client.borrow())).map(|facts| facts.input)
    }

    /// The cells on the screen. While new ones are read, the ones before stay.
    pub(crate) fn cells(&self) -> Rc<Vec<calc_skin::WorkbookCell>> {
        let sheet = self.active_sheet();
        let read: Option<CellWindow> = ready(self.0.watches.borrow().cells.read(&self.0.client.borrow()));
        self.view(|view| {
            if let (Some(window), Some(sheet)) = (read, sheet) {
                view.held = Some((sheet, Rc::new(window.cells)));
            }
            view.held.as_ref().filter(|(held, _)| Some(*held) == sheet).map(|(_, cells)| cells.clone()).unwrap_or_default()
        })
    }

    pub(crate) fn active(&self) -> Option<Key> {
        self.peek(Client::active)
    }

    pub(crate) fn active_sheet(&self) -> Option<Sheet> {
        self.active().map(|at| Sheet(at.0, at.1))
    }

    pub(crate) fn selection(&self) -> Option<Selection> {
        self.peek(|client| client.selection().cloned())
    }

    pub(crate) fn areas(&self) -> Vec<Area> {
        match self.selection().map(|selection| selection.target) {
            Some(SourceRef::Cells { areas, .. }) => areas,
            _ => Vec::new(),
        }
    }

    pub(crate) fn stamp(&self) -> Option<Stamp> {
        self.peek(Client::stamp)
    }

    pub(crate) fn mode(&self) -> InputMode {
        self.peek(Client::mode)
    }

    // What a person does

    pub(crate) fn say(&self, text: impl Into<String>) {
        self.update(|client| client.say(text));
    }

    pub(crate) fn refuse(&self, reason: Refusal) {
        self.update(|client| client.refuse(reason));
    }

    pub(crate) fn select(&self, active: Key, areas: Vec<Area>) {
        self.update(|client| client.select(Selection {
            seq: 0,
            target: SourceRef::Cells { sheet: Sheet(active.0, active.1), areas },
            active: Some(active),
            grouped: Vec::new(),
            item: None,
        }));
    }

    /// One question about the workbook, answered to `complete`.
    pub(crate) fn ask<Q: query::Query>(&self, query: Q, complete: impl FnOnce(&Self, Answer<Q::Answer>) + 'static) {
        let window = self.clone();
        self.update(|client| {
            client.ask_once_with_budget(query, SCREEN_BUDGET, move |result| match result {
                Ok(answer) => complete(&window, answer),
                Err(reason) => window.refuse(reason),
            });
            Changes::default()
        });
    }

    /// One edit of the workbook, which undo takes back whole.
    pub(crate) fn submit(&self, label: &str, changes: Vec<ModelChange>) -> Result<(), String> {
        let batch = self.batch(label, changes)?;
        self.update(|client| client.submit(batch));
        Ok(())
    }

    pub(crate) fn batch(&self, label: &str, changes: Vec<ModelChange>) -> Result<Batch, String> {
        let stamp = self.stamp().ok_or("The workbook is unavailable.")?;
        Ok(Batch {
            id: String::new(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: Some(label.into()),
            changes: changes.into_iter().map(Change::Model).collect(),
        })
    }

    pub(crate) fn operate(&self, operation: Operation) {
        self.update(|client| {
            client.run(operation, None);
            Changes::default()
        });
    }

    /// Commits the draft, and then does `after` with the revision it made.
    pub(crate) fn commit_then(&self, after: impl FnOnce(Stamp) + 'static) {
        *self.0.after_commit.borrow_mut() = Some(Box::new(after));
        self.update(Client::commit_edit);
    }

    // Commands

    pub(crate) fn context(&self) -> Context {
        let app = self.in_app();
        Context {
            view: ViewId(if app { crate::app::VIEW } else { "classic" }.into()),
            mode: self.mode(),
            read_only: self.summary().is_some_and(|book| book.capabilities.read_only),
            component: None,
            blocks: if app { Vec::new() } else { vec!["grid".into()] },
        }
    }

    pub(crate) fn commands<T>(&self, read: impl FnOnce(&CommandTable, &Keymap) -> T) -> T {
        read(&self.0.commands.borrow(), &self.0.keymap.borrow())
    }

    /// Runs a command by its identity, and says why when it cannot.
    pub fn command(&self, id: &str) {
        self.invoke(&Invocation::of(CommandId::from(id)));
    }

    pub(crate) fn invoke(&self, invocation: &Invocation) {
        use dna_skin_runtime::commands::CommandError;
        let context = self.context();
        let known = self.commands(|commands, _| {
            let label = commands.spec(&invocation.command).map(|spec| spec.label.to_string());
            (commands.is_declared(&invocation.command), label)
        });
        if let (true, Some(label)) = known {
            return self.say(format!("{label} is not in the terminal yet."));
        }
        let handler = self.commands(|commands, _| commands.admit(invocation, &context));
        let refused = match handler {
            Ok(handler) => handler(invocation).err(),
            Err(CommandError::NotNow(_)) => Some(format!("{} is not available now.", known.1.unwrap_or_default())),
            // A key, a menu or another command gave no value: the window asks for it.
            Err(CommandError::BadArguments(id, reason)) if invocation.args.is_null() => (!self.ask_value(&id)).then_some(reason),
            Err(CommandError::Refused(reason) | CommandError::BadArguments(_, reason)) => Some(reason),
            Err(CommandError::Unknown(id)) => Some(format!("There is no command {id}.")),
        };
        if let Some(reason) = refused {
            self.say(reason);
        }
    }

    // The place on the screen

    /// The rows and columns on the screen now.
    pub(crate) fn layout(&self) -> Option<Layout> {
        let geometry = self.geometry()?;
        let sheet = self.active_sheet()?;
        Some(self.view(|view| Layout::new(&geometry, sheet, view.scroll.get(&sheet).copied(), view.size)))
    }

    /// Scrolls as little as it takes to show `at`.
    pub(crate) fn show(&self, at: Key) {
        let Some(layout) = self.layout() else { return };
        self.scroll_to(layout.place_for(at));
    }

    pub(crate) fn show_active(&self) {
        if let Some(at) = self.active() {
            self.show(at);
        }
    }

    pub(crate) fn scroll_to(&self, place: (u32, u32)) {
        let Some(sheet) = self.active_sheet() else { return };
        if self.view(|view| view.scroll.insert(sheet, place)) != Some(place) {
            self.update(|client| {
                client.report_scroll(sheet, place.0, place.1);
                Changes::default()
            });
        }
    }
}

fn ready<T>(live: Live<Answer<T>>) -> Option<T> {
    match live {
        Live::Ready(answer) => Some(answer.body),
        _ => None,
    }
}
