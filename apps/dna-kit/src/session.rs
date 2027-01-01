//! The page's workbook session as signals.
//!
//! [`Session`] is the one handle the shell and every view hold. It binds the runtime's
//! [`Client`] (the requests in flight, the frame store, the typed watches, the one draft, the
//! seam) to Leptos signals, and it holds the one command table and the one keymap. A carrier is a
//! send function and a call to [`Session::deliver`]; nothing else on the page talks to the wire.
//!
//! Reads are reactive: a component that calls [`Session::active`] runs again when the selection
//! moves and at no other time, and a component that reads a watch runs again when a frame touches
//! that watch.

use crate::view::{DockSide, DockSpec, PageSpec, View, ViewCommand};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::{self, Query};
use calc_skin::{
    Answer, Batch, Budget, CopyMarkArea, Coverage, DockPanel, FormulaOperation, FormulaPort, FormulaQuery, FormulaReply,
    LookOffer, Operation, Packet, Refusal, Selection, SkinManifest, SourceRef, Stamp, Target, ViewId,
    ViewRequest, WorkbookId, WorkbookSummary, WorksheetGeometry,
};
use dna_skin_runtime::Live;
use dna_skin_runtime::workspace::WindowArrangement;
use dna_skin_runtime::client::{Changes, Client, EditSession, EditSurface, Seam, Watch, WatchKey, PAGE_BUDGET};
use dna_skin_runtime::commands::takes_skin;
use dna_skin_runtime::commands::{
    Chord, CommandDescriptor, CommandError, CommandId, CommandSpec, CommandState, CommandTable, Context, Fact, InputMode, Invocation,
    KeyChoice, KeyInput, KeyTip, KeyTipAction, KeyTree, Keymap, Layer, Resolution, StateFacts, When,
};
use leptos::prelude::*;
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::rc::Rc;

/// Where the keyboard focus is when a key arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The stage: a view's body. A printable key starts a draft at the active cell.
    Stage,
    /// A Deck key tip button. Letters still choose paths, and Enter activates the focused button.
    KeyTip,
    /// The session's editor (the formula bar, an in-cell editor). Native text selection and
    /// clipboard shortcuts stay with the editor, including before a draft opens.
    Editor,
    /// Another text field (the Name Box, the search field). Only chords with Alt reach the
    /// keymap, so typing and the field's own Enter, arrows and Ctrl+Z stay the field's; and the keys of the
    /// workbook's file, such as Ctrl+S.
    Field,
    /// An operator field that lets Escape reach the session's cancel command as well.
    ActionField,
    /// A field of a dialog or page that stands before the workbook: only Escape and chords with Alt reach the keymap.
    Dialog,
}

/// What a macro sent for the window to do as if the person did it.
#[derive(Clone)]
enum Sent {
    Key(calc_skin::PressedKey),
    /// The Office identifier of a ribbon command.
    Command(String),
}

#[derive(Clone)]
struct EditorSelection {
    bounds: (usize, usize),
    place: Rc<dyn Fn((usize, usize))>,
}

/// A modal dialog's insertion point in the still-open cell or Formula Bar draft.
#[derive(Clone)]
pub(crate) struct DraftInsertion {
    at: Key,
    view: ViewId,
    revision: u64,
    editor: Option<EditorSelection>,
}

impl DraftInsertion {
    pub(crate) fn current(&self, session: Session) -> bool {
        session.view() == self.view && session.draft_revision() == self.revision
            && session.edit().is_some_and(|edit| edit.at == self.at)
    }

    /// The cell, its draft and what is selected there.
    pub(crate) fn place(&self, session: Session) -> Option<(Key, String, (usize, usize))> {
        let text = session.edit().filter(|_| self.current(session))?.text;
        let end = text.encode_utf16().count();
        let bounds = self.editor.as_ref().map_or((end, end), |selection| selection.bounds);
        Some((self.at, text, (bounds.0.min(end), bounds.1.min(end))))
    }

    pub(crate) fn insert(self, session: Session, value: &str) -> Result<(), String> {
        let edit = session.edit().filter(|_| self.current(session))
            .ok_or("The formula draft changed. Reopen Paste Name.")?;
        let (start, end) = self.editor.as_ref().map_or_else(|| {
            let end = edit.text.encode_utf16().count();
            (end, end)
        }, |selection| selection.bounds);
        let (text, caret) = calc_skin::editor::replace_text(&edit.text, start, end, value);
        session.edit_text(text);
        if let Some(selection) = self.editor {
            (selection.place)((caret, caret));
        }
        Ok(())
    }
}

mod mounts;
pub use mounts::{CLOSE_COMPANION, CustomView, OPEN_COMPANION, OTHER, SHOW, Slot, ViewCause, show_command, shown_name};
pub(crate) use mounts::{Places, commands as mount_commands};

struct Inner {
    mounts: mounts::Mounts,
    owner: Option<Owner>,
    client: RefCell<Client>,
    send: Box<dyn Fn(Packet)>,
    ticks: RefCell<BTreeMap<WatchKey, ArcRwSignal<u64>>>,
    commands: RefCell<CommandTable>,
    keymap: RefCell<Keymap>,
    skin_workbook: Cell<Option<WorkbookId>>,
    local: RefCell<HashMap<TypeId, Box<dyn Any>>>,
    summary: Cell<Option<Watch<query::Summary>>>,
    /// The last visible sheet the window was on ([`Session::leave_hidden_sheet`]).
    visible_sheet: Cell<Option<(WorkbookId, Sheet)>>,
    initial_view: ViewId,
    opening_views: RefCell<Option<OpeningViews>>,
    /// The commands that open what this window does not offer, and why.
    withheld: RefCell<BTreeMap<String, String>>,
    blocks: RefCell<crate::view::InstalledBlocks>,
    docks: RefCell<Rc<[DockSpec]>>,
    pages: RefCell<Vec<PageSpec>>,
    /// The watch on the active cell's entry, which the editor shows and F2 opens.
    entry: Cell<Option<(Key, Watch<query::Formula>)>>,
    geometry: Cell<Option<(Sheet, Watch<query::Geometry>)>>,
    /// The watches every command's state is read from, aimed at one selection ([`Session::command_state`]).
    state_watches: RefCell<Option<StateWatches>>,
    /// How many drawn bars read command states now ([`Session::command_states_shown`]).
    state_readers: Cell<usize>,
    /// A cell whose entry was asked to open before it arrived.
    opening: RefCell<Option<OpeningEdit>>,
    /// The stage block whose view takes keys as a notebook does.
    notebook_profile: RefCell<Option<String>>,
    passive_views: RefCell<Vec<ViewId>>,
    layouts: RefCell<BTreeMap<ViewId, crate::view::Layout>>,
    /// The commands the shell's own controls stand for, each with the place that names it.
    shell_controls: RefCell<Vec<(String, String)>>,
    block_cancels: RefCell<Vec<(String, fn(Session) -> bool)>>,
    after_commit: RefCell<Option<Box<dyn FnOnce(Stamp)>>>,
    type_ahead: TypeAhead,
    macro_view: RefCell<Option<Rc<dyn Fn(ViewRequest)>>>,
    scroll_to: RefCell<Option<Rc<dyn Fn(Key, bool)>>>,
    /// What the last click does by itself, while its macro may wait at a question.
    waiting_click: RefCell<Option<Box<dyn FnOnce()>>>,
    press: Cell<Press>,
    /// Keys that macros sent and the page has yet to press.
    sent_keys: RefCell<VecDeque<Sent>>,
    pressing: Cell<bool>,
    alt_tap: Cell<bool>,
    /// The letter or digit that is held with Alt. It is a command or nothing, never text.
    alt_letter: RefCell<Option<String>>,
    editor_selection: RefCell<Option<EditorSelection>>,
    /// The crash-recovery journal of this session, when the host gave it a store.
    journal: RefCell<Option<dna_skin_runtime::journal::Writer>>,
    /// The change that the workbook works on now, by its turn, and how many there were.
    changing: Cell<Option<u64>>,
    change_turns: Cell<u64>,
    /// What the workbook is after the last change, until the page shows it.
    unshown: Cell<Option<Stamp>>,
}

/// The format and permission watches of one selection, shared by every command that shows state.
struct StateWatches {
    areas: Vec<Area>,
    active: Key,
    format: Watch<query::CellFormatFor>,
    permissions: Watch<query::EditPermissionsFor>,
}

/// The dialogs that take the keys of a macro: what the macro shows itself, and DNA Calc's own but those that say what
/// macros and add-ins may do.
const PRESSED: &str = "[data-dnacalc=macro-prompt], [data-dnacalc=add-in-dialog], \
    [data-dialog]:not([data-dialog=macro-security]):not([data-dialog=add-ins])";

/// The element with the keyboard, when it is in what `selector` finds.
pub fn focused_in(selector: &str) -> Option<leptos::web_sys::HtmlElement> {
    use leptos::wasm_bindgen::JsCast;
    let element = document().active_element()?;
    element.closest(selector).ok()??;
    element.dyn_into().ok()
}

/// The mouse button on cells, headings or a sheet tab, as the workbook knows it.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Press {
    #[default]
    Up,
    Down,
    /// It is up, and the workbook is told once the entry and the selection of the press have gone to it.
    Released,
}

#[derive(Default)]
struct TypeAhead {
    pending: RefCell<VecDeque<AfterEntry>>,
    /// The first workbook has reached the page. Until then the worksheet's keys wait for it.
    opened: Cell<bool>,
    /// The next draft needs the model revision from the committed edit's frame.
    edit_frame: Cell<Option<Stamp>>,
    replaying: Cell<bool>,
    /// Some commands read their inputs asynchronously before starting an edit.
    reads: Cell<usize>,
    /// How many of those the browser answers. It may never do so, or only after a person allows it.
    browser_reads: Cell<usize>,
    generation: Cell<u64>,
    /// Worksheets on the page that open an editor in a cell.
    editable: Cell<usize>,
    /// The draft whose editor, or the Formula Bar in its place, has taken the keyboard.
    taken: Cell<Option<Key>>,
    /// An entry was opened in the Formula Bar, which has yet to take the keyboard.
    bar: Cell<bool>,
    /// The editor in a cell.
    editor: RefCell<Option<leptos::web_sys::HtmlElement>>,
    /// A menu or list that has opened: the selector of its element.
    menu: Cell<Option<&'static str>>,
    /// Parts of the page that are about to take the keyboard, [`Session::keys_wait`].
    drawing: Cell<usize>,
}

impl TypeAhead {
    fn reset(&self) {
        self.pending.borrow_mut().clear();
        self.edit_frame.set(None);
        self.reads.set(0);
        self.browser_reads.set(0);
        self.generation.set(self.generation.get().wrapping_add(1));
    }
}

enum AfterEntry {
    Key(KeyInput),
    Action(Box<dyn FnOnce()>),
    Command(Invocation),
}

/// Page measurements, never an authored axis size, history entry or saved custom height.
#[derive(Clone, Copy, Default)]
struct AutomaticRows(RwSignal<Option<(WorkbookId, Sheet, Vec<(u32, f64)>)>>);

struct OpeningEdit {
    at: Key,
    surface: EditSurface,
    hit: Option<(String, u32)>,
}

struct OpeningViews {
    watch: Watch<query::ViewPartOf>,
    views: Vec<Rc<dyn View>>,
    opened: Option<WorkbookId>,
    /// The person chose a view before the first workbook was there. It stays when the workbook comes.
    chosen: bool,
}

/// See [`Session::menu_call`].
#[derive(Clone, Copy, Default)]
struct MenuCall(RwSignal<(u64, Option<char>)>);

#[derive(Clone, Copy)]
pub struct Session {
    inner: StoredValue<Rc<Inner>, LocalStorage>,
    stamp: RwSignal<u64>,
    selection: RwSignal<u64>,
    geometry: RwSignal<u64>,
    edit: RwSignal<u64>,
    navigation_flags: RwSignal<u64>,
    seam: RwSignal<u64>,
    working: RwSignal<bool>,
    notice: RwSignal<u64>,
    look: RwSignal<u64>,
    status: RwSignal<u64>,
    copy_mark: RwSignal<u64>,
    surfaces: RwSignal<u64>,
    skin: RwSignal<(u64, Option<Box<SkinManifest>>)>,
    /// The view that has the focus.
    view: RwSignal<ViewId>,
    placed: mounts::Placed,
    /// The mount this handle was given to. `None` everywhere else.
    mount: Option<mounts::MountId>,
    /// What this window offers. `None` in a surface that follows no arrangement.
    arrangement: RwSignal<Option<WindowArrangement>>,
    tip_path: RwSignal<Option<String>>,
}

impl FormulaPort for Session {
    fn ask(&self, query: FormulaQuery, complete: FormulaReply) {
        self.update(|client| {
            client.ask_formula(query, complete);
            Changes::default()
        });
    }

    fn operate(&self, operation: FormulaOperation, complete: FormulaReply) {
        self.update(|client| {
            client.operate_formula(operation, complete);
            Changes::default()
        });
    }
}

/// How long a change may take before the status bar says "Working".
const WORKING_AFTER: std::time::Duration = std::time::Duration::from_secs(1);

fn tick(signal: impl Update<Value = u64>) {
    signal.update(|count| *count = count.wrapping_add(1));
}

/// What is selected, by kind, for contextual tabs.
#[derive(Clone, Copy, Default)]
struct SelectionTargets(RwSignal<Vec<String>>);

impl Session {
    /// A session whose packets leave through `send`. `view` is the view on stage at the start.
    pub fn new(view: ViewId, send: impl Fn(Packet) + 'static) -> Self {
        let session = Self {
            inner: StoredValue::new_local(Rc::new(Inner {
                mounts: mounts::Mounts::default(),
                owner: Owner::current(),
                client: RefCell::default(),
                send: Box::new(send),
                ticks: RefCell::default(),
                commands: RefCell::default(),
                keymap: RefCell::default(),
                skin_workbook: Cell::new(None),
                local: RefCell::default(),
                summary: Cell::new(None),
                visible_sheet: Cell::new(None),
                initial_view: view.clone(),
                opening_views: RefCell::default(),
                withheld: RefCell::default(),
                blocks: RefCell::default(),
                docks: RefCell::new(Rc::from([])),
                pages: RefCell::default(),
                entry: Cell::new(None),
                geometry: Cell::new(None),
                state_watches: RefCell::new(None),
                state_readers: Cell::new(0),
                opening: RefCell::new(None),
                notebook_profile: RefCell::new(None),
                passive_views: RefCell::default(),
                layouts: RefCell::default(),
                shell_controls: RefCell::default(),
                block_cancels: RefCell::default(),
                after_commit: RefCell::new(None),
                type_ahead: TypeAhead::default(),
                macro_view: RefCell::new(None),
                scroll_to: RefCell::new(None),
                waiting_click: RefCell::new(None),
                press: Cell::default(),
                sent_keys: RefCell::default(),
                pressing: Cell::new(false),
                alt_tap: Cell::new(false),
                alt_letter: RefCell::default(),
                editor_selection: RefCell::new(None),
                changing: Cell::new(None),
                change_turns: Cell::new(0),
                unshown: Cell::new(None),
                journal: RefCell::new(None),
            })),
            stamp: RwSignal::new(0),
            selection: RwSignal::new(0),
            geometry: RwSignal::new(0),
            edit: RwSignal::new(0),
            navigation_flags: RwSignal::new(0),
            seam: RwSignal::new(0),
            working: RwSignal::new(false),
            notice: RwSignal::new(0),
            look: RwSignal::new(0),
            status: RwSignal::new(0),
            copy_mark: RwSignal::new(0),
            surfaces: RwSignal::new(0),
            skin: RwSignal::new((0, None)),
            placed: mounts::Placed::new(view.clone()),
            view: RwSignal::new(view),
            mount: None,
            arrangement: RwSignal::new(None),
            tip_path: RwSignal::new(None),
        };
        let summary = session.watch(query::Summary);
        session.inner().summary.set(Some(summary));
        session
    }

    fn inner(self) -> Rc<Inner> {
        self.inner.get_value()
    }

    /// Reads the client without subscribing to anything.
    fn peek<T>(self, read: impl FnOnce(&Client) -> T) -> T {
        read(&self.inner().client.borrow())
    }

    /// One call into the client: sends what it queued, then tells the signals what moved. The
    /// client is released before anything is sent, so a carrier may answer inside `send`.
    fn update(self, call: impl FnOnce(&mut Client) -> Changes) {
        let inner = self.inner();
        let mut changes = {
            let mut client = inner.client.borrow_mut();
            let mut changes = call(&mut client);
            // Requests the client answered itself (not negotiated with this host) changed things too.
            changes.merge(client.settle());
            // Input can arrive between any commit receipt and its frame, even
            // when the queue was empty when the receipt arrived.
            if let Some(stamp) = changes.committed {
                inner.type_ahead.edit_frame.set(Some(stamp));
            } else if changes.seam && matches!(client.seam(), Seam::Idle | Seam::Review(_)) {
                inner.type_ahead.pending.borrow_mut().clear();
            }
            if client.stamp().is_some() && client.selection().is_some() {
                inner.type_ahead.opened.set(true);
            }
            changes
        };
        if changes.edit && self.cell_draft().is_none() {
            inner.type_ahead.taken.set(None);
        }
        let geometry_changed = (changes.selection || changes.stamp) && self.aim_cell_watches(&inner);
        self.record(&inner, &changes);
        self.flush(&inner);
        if inner.opening.borrow().is_some() {
            self.open_entry(&inner, &mut changes);
            self.flush(&inner);
        }
        if inner.opening.borrow().is_none() && self.peek(|client| client.edit().is_none()) {
            inner.type_ahead.bar.set(false);
        }
        let continuation = (changes.seam && self.peek(|client| matches!(client.seam(), Seam::Idle)))
            .then(|| inner.after_commit.borrow_mut().take())
            .flatten();
        let touched: Vec<ArcRwSignal<u64>> = {
            let ticks = inner.ticks.borrow();
            changes.watches.iter().filter_map(|key| ticks.get(key).cloned()).collect()
        };
        self.follow_book(&inner);
        self.choose_opening_view(&inner);
        crate::arrange::mini_app::follow(self);
        if let Some(workbook) = inner.skin_workbook.get()
            && self.peek(Client::stamp).map(|stamp| stamp.workbook) != Some(workbook)
        {
            self.set_skin_layer(None).expect("the built-in keymap is valid");
        }
        if changes.typed {
            crate::paste_special::end_copy(self);
        }
        if changes.copy_mark {
            crate::paste_special::follow_mark(self, self.peek(Client::copy_mark));
        }
        touched.into_iter().for_each(tick);
        for (moved, signal) in [
            (changes.stamp, self.stamp),
            (changes.selection, self.selection),
            (geometry_changed, self.geometry),
            (changes.edit, self.edit),
            (changes.navigation_flags, self.navigation_flags),
            (changes.seam, self.seam),
            (changes.notice, self.notice),
            (changes.look, self.look),
            (changes.status, self.status),
            (changes.copy_mark, self.copy_mark),
            (changes.surfaces, self.surfaces),
        ] {
            if moved {
                tick(signal);
            }
        }
        if let (Some(stamp), Some(continuation)) = (changes.committed, continuation) {
            continuation(stamp);
        }
        let completions = inner.client.borrow_mut().take_completions();
        for complete in completions {
            complete();
        }
        let requests = inner.client.borrow_mut().take_macro_views();
        for request in requests {
            self.follow_macro(request);
        }
        self.replay_type_ahead(&inner);
        self.tell_release(&inner);
        self.press_sent_keys();
        self.time_change(&inner, changes.committed);
    }

    fn replay_type_ahead(self, inner: &Inner) {
        let input = &inner.type_ahead;
        if input.replaying.replace(true) {
            return;
        }
        while input.opened.get() && input.reads.get() == 0 && !self.editor_opens()
            && self.peek(|client| matches!(client.seam(), Seam::Idle) && !client.travelling())
        {
            if let Some(expected) = input.edit_frame.get() {
                let Some(shown) = self.peek(Client::stamp) else { break };
                if shown.workbook != expected.workbook {
                    input.pending.borrow_mut().clear();
                } else if shown.model < expected.model || shown.view < expected.view {
                    // A range that a password opened changes no cell, only what may be done.
                    break;
                }
                input.edit_frame.set(None);
            }
            let Some(next) = input.pending.borrow_mut().pop_front() else { break };
            match next {
                AfterEntry::Key(key) => {
                    let menu = input.menu.get().and_then(focused_in);
                    let opened = menu.is_some();
                    if let Some(element) = menu.or_else(|| self.editor_on_page()) {
                        crate::page_key::press(&element, &key);
                        // The next entry may be in the same cell, with an editor of its own.
                        if opened || self.peek(|client| client.edit().is_none()) {
                            self.after_the_page();
                        }
                        continue;
                    }
                    // An Alt that is held down now is no part of an earlier key.
                    let alt = inner.alt_tap.get();
                    self.key(&key, Focus::Stage);
                    inner.alt_tap.set(alt);
                }
                AfterEntry::Action(run) => run(),
                AfterEntry::Command(invocation) => { let _ = self.run(&invocation); }
            }
        }
        input.replaying.set(false);
    }

    fn cell_draft(self) -> Option<Key> {
        self.peek(|client| client.edit().filter(|draft| draft.surface == EditSurface::Cell).map(|draft| draft.at))
    }

    /// An entry has begun, but its editor is not in the cell yet: the next keys wait for it.
    fn editor_opens(self) -> bool {
        let inner = self.inner();
        inner.type_ahead.bar.get() || inner.type_ahead.editable.get() > 0
            && (inner.opening.borrow().as_ref().is_some_and(|edit| edit.surface == EditSurface::Cell)
                || self.cell_draft().is_some_and(|at| inner.type_ahead.taken.get() != Some(at)))
    }

    /// Until the owner's clean-up this page has a worksheet that opens an editor in its cells.
    pub fn edits_in_cells(self) {
        let count = move |by: isize| {
            let inner = self.inner();
            let editable = &inner.type_ahead.editable;
            editable.set(editable.get().saturating_add_signed(by));
        };
        count(1);
        on_cleanup(move || count(-1));
    }

    fn editor_on_page(self) -> Option<leptos::web_sys::HtmlElement> {
        if self.peek(|client| client.edit().is_some_and(|draft| draft.surface == EditSurface::FormulaBar)) {
            return self.formula_bar_field().map(Into::into);
        }
        self.cell_draft()?;
        self.inner().type_ahead.editor.borrow().clone().filter(|editor| editor.is_connected())
    }

    /// The next key waits until the page has drawn what the last one did.
    fn after_the_page(self) {
        let go_on = self.before_next_input(|()| ());
        set_timeout(move || go_on(()), std::time::Duration::ZERO);
    }

    /// The editor in the cell has the keyboard and takes the keys that were pressed before.
    pub fn editor_took_keys(self, editor: leptos::web_sys::HtmlElement) {
        self.inner().type_ahead.editor.replace(Some(editor));
        self.draft_took_keys();
    }

    /// A menu or list over the worksheet opens, and `selector` finds it. The keys wait until it has the keyboard and
    /// go to it as long as it does. `open` says whether it is still wanted.
    pub fn menu_opens(self, selector: &'static str, open: impl Fn() -> bool + 'static) {
        if cfg!(target_arch = "wasm32") {
            self.inner().type_ahead.menu.set(Some(selector));
            self.keys_wait(move || !open() || focused_in(selector).is_some());
        }
    }

    /// The keys that wait go on waiting until the page is `ready` for them, but no longer than a second.
    pub fn keys_wait(self, ready: impl Fn() -> bool + 'static) {
        fn look(frames: u32, there: impl Fn() -> bool + 'static, done: impl FnOnce(()) + 'static) {
            if frames == 0 || there() {
                done(());
            } else {
                request_animation_frame(move || look(frames - 1, there, done));
            }
        }
        if cfg!(target_arch = "wasm32") {
            let drawing = move |by: isize| {
                let inner = self.inner();
                let drawing = &inner.type_ahead.drawing;
                drawing.set(drawing.get().saturating_add_signed(by));
            };
            drawing(1);
            let go_on = self.before_next_input(|()| ());
            look(60, ready, move |()| {
                drawing(-1);
                go_on(());
            });
        }
    }

    /// What is being typed has the keyboard, in its cell or in the Formula Bar.
    pub fn draft_took_keys(self) {
        let inner = self.inner();
        inner.type_ahead.taken.set(self.cell_draft());
        inner.type_ahead.bar.set(false);
        self.replay_type_ahead(&inner);
    }

    /// Writes what this call made durable work of: the changes the workbook accepted, the
    /// drafts as they now stand, and the selection they were made at.
    fn record(self, inner: &Inner, changes: &Changes) {
        use dna_skin_runtime::client::Accepted;
        let mut client = inner.client.borrow_mut();
        let accepted = client.take_accepted();
        let mut journal = inner.journal.borrow_mut();
        let Some(writer) = journal.as_mut() else { return };
        let shown = client.stamp().map(|stamp| stamp.workbook);
        if let Some(shown) = shown {
            writer.shows(shown);
            if changes.selection
                && let Some(selection) = client.selection()
            {
                writer.selected(shown, selection);
            }
        }
        for step in accepted {
            match step {
                Accepted::Opened { name, bytes, at } => writer.opened(&name, &bytes, at, client.opens_beside()),
                Accepted::Committed(batch, at) => writer.committed(&batch, at),
                Accepted::Ran(operation, at) => writer.ran(&operation, at),
            }
        }
        if changes.edit
            && let Some(stamp) = client.stamp()
        {
            writer.drafts(client.drafts(), stamp);
        }
    }

    /// Gives the session a place to keep its crash-recovery journal. Returns what the session
    /// before this one left unrecovered, which [`crate::recovery`] offers to restore.
    pub fn attach_journal(
        self,
        store: Rc<dyn dna_skin_runtime::journal::JournalStore>,
    ) -> Option<dna_skin_runtime::journal::Recovery> {
        let recovered = dna_skin_runtime::journal::park(store.as_ref());
        self.inner().journal.replace(Some(dna_skin_runtime::journal::Writer::new(store)));
        recovered
    }

    pub fn journal_store(self) -> Option<Rc<dyn dna_skin_runtime::journal::JournalStore>> {
        self.inner().journal.borrow().as_ref().map(|writer| writer.store())
    }

    /// Whether this session has recorded no change and no draft yet.
    pub fn journal_pristine(self) -> bool {
        self.inner().journal.borrow().as_ref().is_none_or(|writer| writer.pristine())
    }

    /// Why recovery is off for this session, when its store refused a write.
    pub fn journal_failure(self) -> Option<String> {
        self.inner().journal.borrow().as_ref().and_then(|writer| writer.failure().map(str::to_owned))
    }

    /// The window began with this file, and not with an empty workbook.
    pub(crate) fn journal_opened(self, name: &str, bytes: &[u8], at: Stamp) {
        if let Some(writer) = self.inner().journal.borrow_mut().as_mut() {
            writer.opened(name, bytes, at, true);
        }
    }

    pub(crate) fn journal_kept(self, name: &str, bytes: &[u8], at: Stamp) {
        if let Some(writer) = self.inner().journal.borrow_mut().as_mut() {
            writer.kept(name, bytes, at);
        }
    }

    /// The journal continues the one a recovery wrote.
    pub fn adopt_journal(self) {
        if let Some(writer) = self.inner().journal.borrow_mut().as_mut() {
            writer.adopt();
        }
    }

    /// The journal forgets the workbooks that were open and are not any more.
    pub fn journal_open_workbooks(self, open: &calc_skin::OpenWorkbooks) {
        if let Some(writer) = self.inner().journal.borrow_mut().as_mut() {
            writer.open_now(open.workbooks.iter().map(|book| book.workbook));
        }
    }

    /// Whether the journal brings back the changes of this workbook after the page is gone.
    pub fn journal_covers(self, workbook: WorkbookId) -> bool {
        self.inner().journal.borrow().as_ref().is_some_and(|writer| writer.covers(workbook))
    }

    /// Whether a workbook opens beside the others that are open; see [`Client::opens_beside`].
    pub fn opens_beside(self) -> bool {
        self.peek(Client::opens_beside)
    }

    /// Reports the settled top left cell of `sheet` to the runtime; see [`Client::report_scroll`].
    pub fn report_scroll(self, sheet: calc_skin::grid::Sheet, row: u32, column: u32) {
        self.update(|client| {
            client.report_scroll(sheet, row, column);
            Changes::default()
        });
    }

    /// Asks the runtime where this window was scrolled on `sheet`; see [`Client::ask_scroll`].
    pub fn ask_scroll(self, sheet: calc_skin::grid::Sheet, restore: impl FnOnce(Option<(u32, u32, u16)>) + 'static) {
        self.update(|client| {
            client.ask_scroll(sheet, restore);
            Changes::default()
        });
    }

    /// Asks the workbook once; see [`Client::ask_once`].
    pub fn ask_once<Q: Query>(self, query: Q, complete: impl FnOnce(Result<Answer<Q::Answer>, Refusal>) + 'static) {
        self.update(|client| {
            client.ask_once(query, complete);
            Changes::default()
        });
    }

    /// [`Self::ask_once`] for a command that acts on the answer: the keys after it wait until it has.
    pub fn ask_in_turn<Q: Query>(self, query: Q, complete: impl FnOnce(Result<Answer<Q::Answer>, Refusal>) + 'static) {
        self.ask_once(query, self.before_next_input(complete));
    }

    pub fn ask_in_turn_with_budget<Q: Query>(
        self, query: Q, budget: Budget, complete: impl FnOnce(Result<Answer<Q::Answer>, Refusal>) + 'static,
    ) {
        self.ask_once_with_budget(query, budget, self.before_next_input(complete));
    }

    /// Asks the workbook once within `budget`; see [`Client::ask_once_with_budget`].
    pub fn ask_once_with_budget<Q: Query>(
        self,
        query: Q,
        budget: Budget,
        complete: impl FnOnce(Result<Answer<Q::Answer>, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.ask_once_with_budget(query, budget, complete);
            Changes::default()
        });
    }

    /// Sends a recorded step again; see [`Client::replay`].
    pub fn replay(
        self,
        step: dna_skin_runtime::journal::Step,
        complete: impl FnOnce(Result<Stamp, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.replay(step, complete);
            Changes::default()
        });
    }

    /// Opens the workbook a recovery replays onto; see [`Client::reopen`].
    pub fn reopen(self, name: String, bytes: Vec<u8>, complete: impl FnOnce(Result<Stamp, Refusal>) + 'static) {
        self.update(|client| {
            client.reopen(name, bytes, complete);
            Changes { edit: true, seam: true, ..Changes::default() }
        });
    }

    /// Puts recovered text back as held drafts, unapplied.
    pub fn restore_drafts(self, at: Stamp, drafts: Vec<dna_skin_runtime::journal::Draft>) {
        // The restored drafts are already in the journal: they are not recorded again.
        let inner = self.inner();
        let changes = inner.client.borrow_mut().restore_drafts(at, drafts);
        if changes.edit {
            tick(self.edit);
        }
    }

    fn flush(self, inner: &Inner) {
        loop {
            let packets = inner.client.borrow_mut().take_outbox();
            if packets.is_empty() {
                return;
            }
            packets.into_iter().for_each(|packet| (inner.send)(packet));
        }
    }

    /// Follows the active cell's entry and the geometry of its worksheet.
    fn aim_cell_watches(self, inner: &Inner) -> bool {
        let mut client = inner.client.borrow_mut();
        let active = client.active();
        let held = inner.entry.get();
        if held.map(|(at, _)| at) != active {
            if let Some((_, watch)) = held {
                client.unwatch(watch);
                inner.ticks.borrow_mut().remove(&watch.key());
            }
            inner.entry.set(active.map(|at| {
                let watch = client.watch(query::Formula { at });
                inner.ticks.borrow_mut().insert(watch.key(), ArcRwSignal::new(0));
                (at, watch)
            }));
        }
        let sheet = active.map(|at| Sheet(at.0, at.1));
        let held_geometry = inner.geometry.get();
        if held_geometry.map(|(sheet, _)| sheet) == sheet {
            return false;
        }
        if let Some((_, watch)) = held_geometry {
            client.unwatch(watch);
            inner.ticks.borrow_mut().remove(&watch.key());
        }
        inner.geometry.set(sheet.map(|sheet| {
            let watch = client.watch(query::Geometry { sheet });
            inner.ticks.borrow_mut().insert(watch.key(), ArcRwSignal::new(0));
            (sheet, watch)
        }));
        true
    }

    /// Opens the requested entry for editing once it is known. The request is dropped when the
    /// selection has moved on.
    fn open_entry(self, inner: &Inner, changes: &mut Changes) {
        let mut opening = inner.opening.borrow_mut();
        let Some(at) = opening.as_ref().map(|edit| edit.at) else { return };
        let mut client = inner.client.borrow_mut();
        let entry = match inner.entry.get() {
            Some((held, watch)) if held == at && client.active() == Some(at) => client.read(watch),
            _ => {
                opening.take();
                return;
            }
        };
        match entry {
            Live::Ready(answer) => {
                let Some(request) = opening.take() else { return };
                let caret = request.hit
                    .filter(|(text, _)| *text == answer.body.input)
                    .map(|(_, offset)| offset);
                let resume = client.held_edit(at).is_some_and(|draft| {
                    draft.recovered || self.notebook_profile(&self.view.get_untracked())
                });
                let began = if resume {
                    let mut resumed = client.resume_edit(at);
                    if request.surface == EditSurface::FormulaBar {
                        resumed.edit |= client.move_draft_to_formula_bar().edit;
                    }
                    resumed
                } else if request.surface == EditSurface::FormulaBar {
                    client.open_formula_bar_edit(at, &answer.body.input)
                } else {
                    client.open_cell_edit(at, &answer.body.input, caret)
                };
                changes.edit |= began.edit;
                changes.selection |= began.selection;
            }
            Live::Refused(reason) => {
                opening.take();
                changes.notice |= client.refuse(reason).notice;
            }
            Live::Idle | Live::Loading | Live::Outdated => (),
        }
    }

    // The carrier side

    pub fn deliver(self, packet: Packet) {
        self.update(|client| client.deliver(packet));
    }

    /// Does what a macro asked of the window, as [`Self::on_macro_view`] was told to.
    pub fn follow_macro(self, request: ViewRequest) {
        if let ViewRequest::FinishClick { .. } = request {
            let click = self.inner().waiting_click.take();
            if let Some(go_on) = click {
                go_on();
            }
            return;
        }
        if let ViewRequest::PressKeys { keys } = request {
            self.inner().sent_keys.borrow_mut().extend(keys.into_iter().map(Sent::Key));
            self.press_sent_keys();
            return;
        }
        if let ViewRequest::RunOfficeCommand { id } = request {
            self.inner().sent_keys.borrow_mut().push_back(Sent::Command(id));
            self.press_sent_keys();
            return;
        }
        if let ViewRequest::ScrollTo { sheet, row, column, show_active } = request {
            let handle = self.inner().scroll_to.borrow().clone();
            if let Some(handle) = handle {
                handle(Key(sheet.0, sheet.1, row, column), show_active);
            }
            return;
        }
        let handle = self.inner().macro_view.borrow().clone();
        if let Some(handle) = handle {
            handle(request);
        }
    }

    /// Presses what macros sent, one key at a time: a key may open a dialog that the next one is for.
    fn press_sent_keys(self) {
        let inner = self.inner();
        if inner.sent_keys.borrow().is_empty() || inner.pressing.replace(true) {
            return;
        }
        set_timeout(move || self.press_sent_key(0), std::time::Duration::ZERO);
    }

    fn press_sent_key(self, tries: u32) {
        /// A dialog that has just opened gets the keyboard within this many looks.
        const LOOKS: u32 = 100;
        use leptos::wasm_bindgen::JsCast;
        let inner = self.inner();
        let dialog = document().query_selector_all("dialog[open]").ok()
            .and_then(|open| (0..open.length()).rev().filter_map(|at| open.item(at)?.dyn_into::<leptos::web_sys::Element>().ok())
                .find(|dialog| dialog.matches(":modal").unwrap_or(false) || focused_in("dialog[open]").is_some_and(|own| dialog.contains(Some(&own)))));
        let Some(sent) = inner.sent_keys.borrow().front().cloned() else {
            inner.pressing.set(false);
            return;
        };
        let key = match sent {
            Sent::Key(key) => key,
            // A command waits until the person has closed the dialog, as Excel's ribbon does.
            Sent::Command(_) if dialog.is_some() => {
                inner.pressing.set(false);
                return;
            }
            Sent::Command(_) if self.peek(|client| !matches!(client.seam(), Seam::Idle)) => {
                inner.pressing.set(false);
                return;
            }
            Sent::Command(_) if self.awaiting_input() || self.editor_opens() || !inner.type_ahead.pending.borrow().is_empty() => {
                set_timeout(move || self.press_sent_key(tries + 1), std::time::Duration::from_millis(20));
                return;
            }
            Sent::Command(id) => {
                inner.sent_keys.borrow_mut().pop_front();
                self.run_office_command(&id);
                set_timeout(move || self.press_sent_key(0), std::time::Duration::ZERO);
                return;
            }
        };
        let input = KeyInput { key: key.key, ctrl: key.ctrl, alt: key.alt, shift: key.shift, meta: false, alt_graph: false, composing: false };
        let again = move |tries, wait| set_timeout(move || self.press_sent_key(tries), std::time::Duration::from_millis(wait));
        if let Some(dialog) = dialog {
            // What a macro may do is the person's to say: no macro presses keys there.
            if !dialog.matches(PRESSED).unwrap_or(false) {
                inner.sent_keys.borrow_mut().clear();
                inner.pressing.set(false);
            } else if let Some(element) = focused_in("dialog[open]").filter(|own| dialog.contains(Some(own))) {
                inner.sent_keys.borrow_mut().pop_front();
                crate::page_key::press(&element, &input);
                again(0, 0);
            } else if tries < LOOKS {
                again(tries + 1, 20);
            } else {
                inner.pressing.set(false);
            }
        } else if self.peek(|client| !matches!(client.seam(), Seam::Idle)) {
            // The macro still runs. The next change of the client looks again.
            inner.pressing.set(false);
        } else if self.awaiting_input() || self.editor_opens() || !inner.type_ahead.pending.borrow().is_empty() {
            again(tries + 1, 20);
        } else {
            inner.sent_keys.borrow_mut().pop_front();
            self.key_in_turn(input);
            again(0, 0);
        }
    }

    /// Runs the ribbon's command with this Office identifier. A refusal is shown on the Strip.
    fn run_office_command(self, id: &str) {
        // `MinimizeRibbon:on` leaves a ribbon that is folded as it is.
        let (id, state) = id.split_once(':').map_or((id, None), |(id, state)| (id, Some(state == "on")));
        let profile = dna_skin_runtime::ribbon::RibbonProfile::excel();
        if let Some((command, args)) = profile.invocation(id) {
            let args = state.map_or_else(|| args.clone(), |on| serde_json::json!({ "on": on }));
            let _ = self.run(&Invocation { command: CommandId::from(command), args });
        }
    }

    /// The shell owns presentation requests. The session holds them while a text draft is active.
    pub fn on_macro_view(self, handle: impl Fn(ViewRequest) + 'static) {
        self.inner().macro_view.replace(Some(Rc::new(handle)));
    }

    /// The grid scrolls itself where code scrolls its window: to this first cell, and then to the active cell where
    /// that is out of view and the second value is true.
    pub fn on_scroll_to(self, handle: impl Fn(Key, bool) + 'static) {
        self.inner().scroll_to.replace(Some(Rc::new(handle)));
    }

    /// Shows a failure the carrier met (a worker that would not start, a file that would not read).
    pub fn refuse(self, reason: Refusal) {
        self.update(|client| client.refuse(reason));
    }

    /// Shows on the Strip what an action did.
    pub fn say(self, text: impl Into<String>) {
        self.update(|client| client.say(text));
    }

    pub(crate) fn refuse_in_dialog(self, reason: Refusal) {
        self.update(|client| client.refuse_in_dialog(reason));
    }

    // Reactive reads

    pub fn stamp(self) -> Option<Stamp> {
        self.stamp.track();
        self.peek(Client::stamp)
    }

    pub fn selection(self) -> Option<Selection> {
        self.selection.track();
        self.peek(|client| client.selection().cloned())
    }

    /// Comparison applies to two separately selected cells on one worksheet.
    pub fn compared_cells(self) -> Option<(Key, Key)> {
        let SourceRef::Cells { areas, .. } = self.selection()?.target else { return None };
        let [Area(left, left_end), Area(right, right_end)] = areas.as_slice() else { return None };
        (left == left_end && right == right_end && left != right).then_some((*left, *right))
    }

    /// The active tab: the worksheet that holds the selection, or a chart sheet, which has no cells.
    pub fn active_sheet(self) -> Option<Sheet> {
        let selection = self.selection()?;
        if let SourceRef::Sheet(sheet) = selection.target {
            return Some(sheet);
        }
        selection.active.map(|at| Sheet(at.0, at.1))
    }

    pub fn active(self) -> Option<Key> {
        self.selection.track();
        self.peek(Client::active)
    }

    /// The active worksheet geometry shared by grid rendering and keyboard navigation.
    pub fn worksheet_geometry(self) -> Live<Answer<WorksheetGeometry>> {
        self.geometry.track();
        let Some((sheet, watch)) = self.inner().geometry.get() else { return Live::Idle };
        let mut geometry = self.read(watch);
        if let Live::Ready(answer) = &mut geometry {
            self.local::<AutomaticRows>().0.with(|measured| {
                let Some((workbook, source, sizes)) = measured else { return };
                if *workbook != answer.stamp.workbook || *source != sheet { return; }
                let rows = &mut answer.body.rows;
                for &(row, height) in sizes {
                    match rows.binary_search_by_key(&row, |entry| entry.0) {
                        Ok(index) if rows[index].1.is_none() && !rows[index].2 => rows[index].1 = Some(height),
                        Ok(_) => {}
                        Err(index) => rows.insert(index, (row, Some(height), false)),
                    }
                }
            });
        }
        geometry
    }

    pub fn set_automatic_rows(self, workbook: WorkbookId, sheet: Sheet, sizes: Vec<(u32, f64)>) {
        let signal = self.local::<AutomaticRows>().0;
        let next = (!sizes.is_empty()).then_some((workbook, sheet, sizes));
        if signal.with_untracked(|current| current != &next) {
            signal.set(next);
        }
    }

    pub fn edit(self) -> Option<EditSession> {
        self.edit.track();
        self.peek(|client| client.edit().cloned())
    }

    /// Whether characters overtype from the caret in the current Edit draft.
    pub fn overtype(self) -> bool {
        self.edit.track();
        self.peek(|client| client.edit().is_some_and(|edit| edit.mode == InputMode::Edit && edit.overtype))
    }

    pub fn toggle_overtype(self) {
        self.update(Client::toggle_overtype);
    }

    /// A page-local revision for discarding asynchronous work when the draft changes.
    pub fn draft_revision(self) -> u64 {
        self.edit.get()
    }

    /// Whether a change to the workbook has taken longer than [`WORKING_AFTER`] and isn't on the page yet.
    pub fn working(self) -> bool {
        self.working.get()
    }

    /// Whether a change that was sent is still without its answer, or the page doesn't show yet what it made.
    pub fn change_on_its_way(self) -> bool {
        self.seam.track();
        self.stamp.track();
        !self.peek(|client| matches!(client.seam(), Seam::Idle)) || self.inner().unshown.get().is_some()
    }

    /// Follows how long the workbook takes over a change, for [`Self::working`].
    fn time_change(self, inner: &Inner, committed: Option<Stamp>) {
        if committed.is_some() {
            inner.unshown.set(committed);
        }
        let changing = {
            let client = inner.client.borrow();
            let waits = inner.unshown.get().zip(client.stamp()).is_some_and(|(made, shown)| {
                shown.workbook == made.workbook && (shown.model < made.model || shown.view < made.view)
            });
            if !waits {
                inner.unshown.set(None);
            }
            waits || client.changing()
        };
        if changing == inner.changing.get().is_some() {
            return;
        }
        if !changing {
            inner.changing.set(None);
            if self.working.get_untracked() {
                self.working.set(false);
            }
            return;
        }
        let turn = inner.change_turns.get().wrapping_add(1);
        inner.change_turns.set(turn);
        inner.changing.set(Some(turn));
        if cfg!(target_arch = "wasm32") {
            set_timeout(move || {
                let same = self.inner.try_get_value().is_some_and(|inner| inner.changing.get() == Some(turn));
                if same {
                    self.working.set(true);
                }
            }, WORKING_AFTER);
        }
    }

    pub fn mode(self) -> InputMode {
        self.edit.track();
        self.selection.track();
        let view = self.view();
        self.tip_path.track();
        self.mode_in(&view)
    }

    fn mode_in(self, view: &ViewId) -> InputMode {
        match self.peek(Client::mode) {
            InputMode::Ready if self.tip_path.get_untracked().is_some() => InputMode::KeyTips,
            InputMode::Ready if self.notebook_profile(view) => InputMode::NotebookCommand,
            mode => mode,
        }
    }

    fn notebook_profile(self, view: &ViewId) -> bool {
        let Some(block) = self.inner().notebook_profile.borrow().clone() else { return false };
        self.layout_of(view).stage.iter().any(|placed| *placed == block)
    }

    /// A view that places this stage block is a command-mode view: it keeps an unrun Excel edit when Escape
    /// returns to its stage. It holds for the view of the code and for any document that places the block.
    pub fn enable_notebook_keys(self, block: &str) {
        self.inner().notebook_profile.replace(Some(block.to_owned()));
    }

    pub fn held_edit(self, at: Key) -> Option<EditSession> {
        self.edit.track();
        self.peek(|client| client.held_edit(at).cloned())
    }

    pub fn held_edits(self) -> usize {
        self.edit.track();
        self.peek(Client::held_edits)
    }

    /// Bring a retained draft back to the shared editor with its original base.
    pub fn resume_held(self, at: Key) -> bool {
        if self.edit().is_some() || !matches!(self.seam(), Seam::Idle) || self.held_edit(at).is_none() {
            return false;
        }
        self.update(|client| {
            let mut changes = client.select_cell(at);
            changes.edit = client.resume_edit(at).edit;
            changes
        });
        true
    }

    pub fn revert_held(self, at: Key) {
        self.update(|client| client.revert_held(at));
    }

    pub fn seam(self) -> Seam {
        self.seam.track();
        self.peek(|client| client.seam().clone())
    }

    /// The question that waits before a sheet is deleted. [`Self::apply_review`] deletes it, [`Self::cancel`] keeps it.
    pub fn reviewed_deletion(self) -> Option<(Sheet, String)> {
        self.seam.track();
        self.peek(Client::reviewed_deletion)
    }

    pub fn notice(self) -> String {
        self.notice.track();
        self.edit.track();
        self.peek(|client| {
            if client.has_evaluated_draft() && client.last_refusal().is_none() {
                "Draft contains evaluated values · Esc to revert / Ctrl+Z to un-bake".to_owned()
            } else {
                client.notice().to_owned()
            }
        })
    }

    pub fn last_refusal(self) -> Option<Refusal> {
        self.notice.track();
        self.peek(|client| client.last_refusal().cloned())
    }

    /// The text a macro, an add-in or a COM client put on the status bar (`Application.StatusBar`), or `None` for
    /// the default status.
    pub fn application_status(self) -> Option<String> {
        self.status.track();
        self.peek(|client| client.application_status().map(str::to_owned))
    }

    /// The marked copy or cut in this workbook, whoever made it. [`crate::paste_special::clipboard_outline`] adds
    /// the areas of this page's own copy.
    pub fn copy_mark(self) -> Option<CopyMarkArea> {
        self.copy_mark.track();
        self.peek(Client::copy_mark)
    }

    /// Marks this page's cut for macros and other faces; see [`Client::cut_cells`].
    pub(crate) fn mark_cut(self, workbook: WorkbookId, copy: u64, from: Area, complete: impl FnOnce() + 'static) {
        self.update(|client| {
            client.cut_cells(workbook, copy, from, complete);
            Changes::default()
        });
    }

    /// What a page of the application put on the system clipboard last; see [`Client::written_copy`].
    pub(crate) fn written_copy(self) -> Option<calc_skin::WrittenCopy> {
        self.peek(|client| client.written_copy().cloned())
    }

    /// Tells the application's other pages what this one put on the system clipboard; see [`Client::wrote_copy`].
    pub(crate) fn wrote_copy(self, written: calc_skin::WrittenCopy) {
        self.update(|client| {
            client.wrote_copy(written);
            Changes::default()
        });
    }

    /// Another program has the system clipboard; see [`Client::forget_written_copy`].
    pub(crate) fn forget_written_copy(self) {
        self.update(|client| {
            client.forget_written_copy();
            Changes::default()
        });
    }

    /// Ends the marked copy or cut, whoever made it; see [`Client::clear_copy_mark`].
    pub(crate) fn clear_copy_mark(self) {
        self.update(|client| {
            client.clear_copy_mark();
            Changes::default()
        });
    }

    /// Ends the marked copy or cut, and leaves nothing to paste; see [`Client::end_copy`].
    pub(crate) fn end_copy(self) {
        self.update(|client| {
            client.end_copy();
            Changes::default()
        });
    }

    pub fn look_offer(self) -> Option<LookOffer> {
        self.look.track();
        self.peek(|client| client.look_offer().cloned())
    }

    /// The host surfaces open on this view, oldest first (prompts, forms, panes, contributions): a presenter
    /// draws them. They move apart from the edit barrier, so a prompt can be answered during a commit.
    pub fn surfaces(self) -> Vec<calc_skin::SurfaceRequest> {
        self.surfaces.track();
        self.peek(|client| client.surfaces().cloned().collect())
    }

    /// The modal surface the person must answer before anything else in the window.
    pub fn top_modal_surface(self) -> Option<calc_skin::SurfaceRequest> {
        self.surfaces.track();
        self.peek(|client| client.top_modal_surface().cloned())
    }

    /// What the host said about surfaces since the last call, in order.
    pub fn take_surface_messages(self) -> Vec<calc_skin::SurfaceMessage> {
        self.inner().client.borrow_mut().take_surface_messages()
    }

    /// Whether a debugger can attach and where a macro is stopped.
    pub fn debug_facts(self) -> calc_skin::DebugFacts {
        self.surfaces.track();
        self.peek(|client| client.debug().clone())
    }

    /// Hands the host a file for the file prompt `id` ([`Client::grant_file`]).
    pub fn grant_file(
        self,
        id: calc_skin::SurfaceId,
        name: String,
        content: Option<Vec<u8>>,
        complete: impl FnOnce(Result<calc_skin::GrantedFile, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.grant_file(id, name, content, complete);
            Changes::default()
        });
    }

    pub(crate) fn on_written_file(self, take: impl Fn(String, Vec<u8>) + 'static) {
        self.update(|client| {
            client.on_written_file(take);
            Changes::default()
        });
    }

    /// Sends the one answer of a host surface; see [`Client::answer_surface`].
    pub fn answer_surface(
        self,
        id: calc_skin::SurfaceId,
        answer: calc_skin::SurfaceAnswer,
        complete: impl FnOnce(Result<(), Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.answer_surface(id, answer, complete);
            Changes::default()
        });
    }

    /// Sends what the person did on a host surface that stays open; see [`Client::surface_input`].
    pub fn surface_input(
        self,
        id: calc_skin::SurfaceId,
        input: calc_skin::SurfaceInput,
        complete: impl FnOnce(Result<(), Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.surface_input(id, input, complete);
            Changes::default()
        });
    }

    /// Asks for the files of the page a pane shows; see [`Client::pane_content`].
    pub(crate) fn pane_content(
        self, id: calc_skin::SurfaceId,
        complete: impl FnOnce(Result<(calc_skin::PaneContent, Vec<u8>), Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.pane_content(id, complete);
            Changes::default()
        });
    }

    /// What the host posted to the page in a pane since the last call. It tracks the surfaces.
    pub(crate) fn take_pane_posts(self, id: calc_skin::SurfaceId) -> Vec<String> {
        self.surfaces.track();
        self.inner().client.borrow_mut().take_pane_posts(id)
    }

    pub fn take_look_offer(self) -> Option<LookOffer> {
        let mut offer = None;
        self.update(|client| {
            offer = client.take_look_offer();
            Changes { look: offer.is_some(), ..Changes::default() }
        });
        offer
    }

    /// The workbook that [`Self::summary`] tells about: the change it was read after.
    pub fn summary_stamp(self) -> Option<Stamp> {
        match self.read(self.inner().summary.get()?) {
            Live::Ready(answer) => Some(answer.stamp),
            _ => None,
        }
    }

    pub fn summary(self) -> Option<WorkbookSummary> {
        let watch = self.inner().summary.get()?;
        match self.read(watch) {
            Live::Ready(answer) => Some(answer.body),
            _ => None,
        }
    }

    /// What the editor shows: the draft while there is one, otherwise the active cell's entry.
    pub fn entry(self) -> String {
        if let Some(edit) = self.edit() {
            return edit.text;
        }
        self.active_entry().map(|answer| answer.input).unwrap_or_default()
    }

    pub fn active_entry(self) -> Option<query::FormulaFacts> {
        self.selection.track();
        let (_, watch) = self.inner().entry.get()?;
        match self.read(watch) {
            Live::Ready(answer) => Some(answer.body),
            _ => None,
        }
    }

    /// Whether the active cell's entry is still on its way, as just after a press on another cell.
    pub fn entry_is_coming(self) -> bool {
        self.selection.track();
        let held = self.inner().entry.get();
        held.is_some_and(|(_, watch)| matches!(self.read(watch), Live::Idle | Live::Loading | Live::Outdated))
    }

    // Watches

    pub fn watch<Q: Query>(self, query: Q) -> Watch<Q> {
        self.watch_with_budget(query, PAGE_BUDGET)
    }

    pub fn watch_with_budget<Q: Query>(self, query: Q, budget: Budget) -> Watch<Q> {
        let inner = self.inner();
        let watch = inner.client.borrow_mut().watch_with_budget(query, budget);
        inner.ticks.borrow_mut().insert(watch.key(), ArcRwSignal::new(0));
        self.flush(&inner);
        watch
    }

    pub fn unwatch<Q>(self, watch: Watch<Q>) {
        let inner = self.inner();
        inner.client.borrow_mut().unwatch(watch);
        inner.ticks.borrow_mut().remove(&watch.key());
        self.flush(&inner);
    }

    /// The watch's answer, typed. The caller runs again when a frame touches the watch.
    pub fn read<Q: Query>(self, watch: Watch<Q>) -> Live<Answer<Q::Answer>> {
        let inner = self.inner();
        if let Some(signal) = inner.ticks.borrow().get(&watch.key()) {
            signal.track();
        }
        inner.client.borrow().read(watch)
    }

    /// Whether the workbook waits for F9: what a view shows or adds up can be of before the last change.
    pub fn waits_for_f9(self) -> Memo<bool> {
        let status = self.following::<query::CalcState>();
        Memo::new(move |_| matches!(status.at(Some(query::CalcState)), Live::Ready(answer) if answer.body.word() == "Calculate"))
    }

    /// A watch that follows a query which changes: the cells under a viewport, the geometry of
    /// the sheet on show. It is dropped with the component that made it.
    pub fn following<Q: Query>(self) -> Following<Q> {
        self.following_with_budget(PAGE_BUDGET)
    }

    /// A following watch with a budget matched to its diagnostic workload.
    pub fn following_with_budget<Q: Query>(self, budget: Budget) -> Following<Q> {
        let held = StoredValue::new_local(None::<(Q, Watch<Q>)>);
        on_cleanup(move || {
            if let Some(Some((_, watch))) = held.try_get_value() {
                self.unwatch(watch);
            }
        });
        Following {
            session: self,
            held,
            budget,
        }
    }

    /// Pin the first complete answer to a snapshot query for the life of its component.
    pub fn consistent<Q>(self, query: Q, budget: Budget) -> Memo<Live<Answer<Q::Answer>>>
    where
        Q: Query + Send + Sync,
        Q::Answer: Send + Sync,
    {
        let watch = self.following_with_budget::<Q>(budget);
        Memo::new(move |previous: Option<&Live<Answer<Q::Answer>>>| {
            if let Some(Live::Ready(answer)) = previous {
                return Live::Ready(answer.clone());
            }
            match watch.at(Some(query.clone())) {
                Live::Ready(answer) if answer.coverage == Coverage::Complete => {
                    watch.at(None);
                    Live::Ready(answer)
                }
                Live::Refused(reason) => Live::Refused(reason),
                _ => Live::Loading,
            }
        })
    }

    // Selection, the draft and the seam

    pub fn select(self, selection: Selection) {
        self.update(|client| client.select(selection));
    }

    pub fn select_cell(self, at: Key) {
        self.update(|client| client.select_cell(at));
    }

    /// Keep the cell selection while selecting multiple worksheets, or just the active one.
    pub fn group_worksheets(self, sheets: Vec<Sheet>) {
        self.update(|client| client.group_worksheets(sheets));
    }

    /// Selects the worksheet cells returned by Go To Special or a selection command.
    pub fn select_special(self, request: query::SpecialCellsOf) {
        // The cell query returns areas. Objects use the same worksheet object
        // query and selection as Ctrl+A in Object mode.
        if request.kind == calc_skin::SpecialCells::Objects {
            let _ = self.command(crate::dialogs::go_to::SELECT_OBJECTS);
            return;
        }
        let (Some(mut selection), Some(stamp)) = (self.selection(), self.stamp()) else {
            return;
        };
        let view = self.view();
        let mode = self.mode();
        let single_destination = matches!(request.kind,
            calc_skin::SpecialCells::Formulas(_) | calc_skin::SpecialCells::Constants(_)
            | calc_skin::SpecialCells::Notes | calc_skin::SpecialCells::LastCell
            | calc_skin::SpecialCells::Precedents { .. } | calc_skin::SpecialCells::Dependents { .. });
        self.ask_in_turn_with_budget(request, crate::LIST_BUDGET, move |answer| {
            if self.view() != view || self.mode() != mode
                || !self.selection().is_some_and(|current| {
                    current.target == selection.target && current.active == selection.active
                })
                || !self.stamp().is_some_and(|current| current.workbook == stamp.workbook && current.model == stamp.model)
            {
                return;
            }
            match answer {
                Ok(found) if found.stamp.workbook == stamp.workbook && found.stamp.model == stamp.model => {
                    let active = found.body.active;
                    let areas = found.body.areas;
                    let lone_hit = matches!(areas.as_slice(), [Area(a, b)] if a == b);
                    selection.target = SourceRef::Cells { sheet: Sheet(active.0, active.1), areas };
                    // Navigate to a lone hit just like Go To, so a merged destination
                    // selects the whole cell. Keep multi-cell sets and masks exact.
                    if single_destination && lone_hit {
                        self.navigate(Target::Source(selection.target));
                        return;
                    }
                    selection.active = Some(active);
                    selection.grouped.clear();
                    selection.item = None;
                    self.select(selection);
                }
                Ok(_) => {}
                Err(reason) => self.refuse(reason),
            }
        });
    }

    pub fn go_to(self, address: String) {
        self.update(|client| {
            client.go_to(address);
            Changes::default()
        });
    }

    /// Goes to what a person typed in the Name Box, also where the sheet's protection limits selecting.
    pub fn go_to_typed(self, address: String) {
        self.update(|client| {
            client.go_to_typed(address);
            Changes::default()
        });
    }

    /// Follow a worksheet address through the host, including a merged cell
    /// on another sheet whose geometry the current view does not have.
    pub fn navigate_cell(self, at: Key) {
        self.navigate(Target::Source(dna_skin_runtime::client::cell_source(at)));
    }

    pub fn navigate(self, target: Target) {
        self.update(|client| {
            client.navigate(target);
            Changes::default()
        });
    }

    /// Starts the draft at `at`: `Some(text)` replaces the entry (typing over a cell), `None`
    /// opens the entry the cell has, as soon as the host has said what it is.
    pub fn begin_edit(self, at: Key, text: Option<String>) {
        self.dismiss_key_tips();
        if self.entry_refused(at) && crate::dialogs::edit_ranges::ask(self, at) {
            return;
        }
        match text {
            Some(text) => self.update(|client| client.begin_edit(at, Some(text), "")),
            None => self.open_edit_at(at, EditSurface::Cell, None),
        }
    }

    /// Whether the workbook has said that typing into `at`, the active cell, is refused.
    fn entry_refused(self, at: Key) -> bool {
        let inner = self.inner();
        let held = inner.state_watches.borrow();
        held.as_ref().filter(|held| held.active == at).is_some_and(|held| {
            matches!(inner.client.borrow().read(held.permissions), Live::Ready(answer) if !answer.body.entry)
        })
    }

    /// Copy an entry into the active draft without changing the workbook yet.
    pub fn copy_into_edit(self, at: Key, text: String, value: Option<calc_skin::RawValue>) {
        let current = self.active_entry().map_or_else(String::new, |entry| entry.input);
        self.update(|client| client.copy_into_edit(at, text, value, &current));
    }

    /// Opens the existing entry in the Formula Bar.
    pub fn begin_edit_on_formula_bar(self, at: Key) {
        self.dismiss_key_tips();
        let shown = self.formula_bar_field().is_some();
        self.inner().type_ahead.bar.set(shown);
        self.open_edit_at(at, EditSurface::FormulaBar, None);
        if shown {
            // Where another field keeps the keyboard, the keys go into the draft without it.
            set_timeout(move || if self.inner().type_ahead.bar.get() { self.draft_took_keys() }, std::time::Duration::from_millis(500));
        }
    }

    /// A click in the Formula Bar edits the entry there, from the caret that the click has placed, as in Excel. A draft that is
    /// being typed goes to Edit, where the arrow keys move the caret.
    pub fn formula_bar_clicked(self) {
        self.after_input(move || {
            if self.edit().is_some() {
                self.start_caret_edit();
            } else if let Some(at) = self.active().filter(|at| !self.entry_refused(*at)) {
                self.begin_edit_on_formula_bar(at);
            }
        });
    }

    fn formula_bar_field(self) -> Option<leptos::web_sys::HtmlTextAreaElement> {
        self.local::<crate::formula_bar::FormulaBar>().field.get_untracked().filter(|field| field.is_connected())
    }

    /// Opens an entry at the clicked offset when the visible text is the entry itself.
    pub fn begin_edit_at_caret(self, at: Key, displayed: String, offset: u32) {
        self.dismiss_key_tips();
        self.open_edit_at(at, EditSurface::Cell, Some((displayed, offset)));
    }

    fn open_edit_at(self, at: Key, surface: EditSurface, hit: Option<(String, u32)>) {
        self.inner().opening.replace(Some(OpeningEdit { at, surface, hit }));
        self.update(|client| {
            if client.active() == Some(at) {
                Changes::default()
            } else {
                client.select_cell(at)
            }
        });
    }

    /// The editor's text changed. With no draft this starts one at the active cell.
    pub fn edit_text(self, text: String) {
        self.dismiss_key_tips();
        // End waits for an arrow key, and what is typed ends that.
        self.consume_end_mode();
        self.update(|client| match (client.edit().is_some(), client.active()) {
            (true, _) => client.edit_text(text),
            (false, Some(at)) => {
                let mut changes = client.begin_formula_bar_edit(at, text);
                changes.edit = true;
                changes
            }
            (false, None) => Changes::default(),
        });
    }

    /// The draft's text with what the workbook would have added to it: it is entered as it stands.
    pub fn edit_completed_text(self, text: String) {
        self.update(|client| client.edit_completed_text(text));
    }

    pub fn move_draft_to_formula_bar(self) {
        self.update(Client::move_draft_to_formula_bar);
    }

    pub fn toggle_point_mode(self) {
        self.update(Client::toggle_point_mode);
    }

    /// Typing after a pointed reference: Point goes back to the mode it pointed from.
    pub fn resume_entry_after_point(self) {
        self.update(Client::resume_entry_after_point);
    }

    /// Keep native Formula Bar caret movement in Edit.
    pub fn start_caret_edit(self) {
        self.update(Client::start_caret_edit);
    }

    /// Takes an accepted reference pick in a formula draft into Point.
    pub fn start_pointing_from_draft(self) {
        self.update(Client::start_pointing_from_draft);
    }

    pub(crate) fn draft_insertion(self) -> Option<DraftInsertion> {
        Some(DraftInsertion {
            at: self.edit()?.at,
            view: self.view(),
            revision: self.draft_revision(),
            editor: self.inner().editor_selection.borrow().clone().or_else(|| self.editor_caret()),
        })
    }

    /// Where the caret stands in the editor, for a command that a button starts and not a key. The field keeps its
    /// caret while a dialog has the keyboard.
    fn editor_caret(self) -> Option<EditorSelection> {
        use leptos::wasm_bindgen::JsCast;
        let field = move || self.editor_on_page()?.dyn_into::<leptos::web_sys::HtmlTextAreaElement>().ok();
        let at = field()?;
        let bounds = (at.selection_start().ok()?? as usize, at.selection_end().ok()?? as usize);
        Some(EditorSelection {
            bounds,
            place: Rc::new(move |(start, end)| {
                let Some(field) = field() else { return };
                if let Some(text) = self.draft_ahead_of(&field.value()) {
                    field.set_value(&text);
                }
                let _ = field.set_selection_range(start as u32, end as u32);
            }),
        })
    }

    /// The draft's text when an editor still holds `shown`. A caret can be placed in the new text only, and at once: a frame
    /// later the next letters may be in it, and the caret would go back before them (Firefox, "North", Alt+Enter, "South").
    pub fn draft_ahead_of(self, shown: &str) -> Option<String> {
        self.peek(|client| client.edit().map(|edit| edit.text.clone())).filter(|text| text != shown)
    }

    /// Rewrite the draft at the editor's UTF-16 selection, or at its end when invoked without an editor.
    pub fn transform_draft(
        self,
        transform: impl FnOnce(&str, usize, usize) -> Option<(String, usize, usize)>,
    ) {
        self.transform_draft_with(transform, |text| self.edit_text(text));
    }

    pub fn insert_draft_line_break(self) {
        if !matches!(self.seam(), Seam::Idle) {
            return;
        }
        self.transform_draft_with(|text, start, end| {
            let (text, caret) = calc_skin::editor::replace_text(text, start, end, "\n");
            Some((text, caret, caret))
        }, |text| self.update(|client| client.edit_with_line_break(text)));
    }

    fn transform_draft_with(
        self,
        transform: impl FnOnce(&str, usize, usize) -> Option<(String, usize, usize)>,
        update: impl FnOnce(String),
    ) {
        let Some(text) = self.peek(|client| client.edit().map(|edit| edit.text.clone())) else {
            return;
        };
        let selection = self.inner().editor_selection.borrow().clone();
        let (start, end) = selection.as_ref().map_or_else(|| {
            let end = text.encode_utf16().count();
            (end, end)
        }, |selection| selection.bounds);
        if let Some((text, start, end)) = transform(&text, start, end) {
            update(text);
            if let Some(selection) = selection {
                (selection.place)((start, end));
            }
        }
    }

    /// Replace the selected part of the draft with a literal from the workbook's evaluator.
    pub fn evaluate_draft_selection(self) {
        let selection = self.inner().editor_selection.borrow().clone();
        let Some((edit, selection)) = self.edit().zip(selection)
            .filter(|(_, selection)| selection.bounds.0 < selection.bounds.1)
        else {
            self.refuse(Refusal::Invalid { reason: "Select the part of the formula to evaluate.".into() });
            return;
        };
        let (start, end) = selection.bounds;
        let view = self.view();
        self.ask_once(query::EvaluateDraftPart {
            at: edit.at, formula: edit.text.clone(), start, len: end - start, calls: true,
        }, move |result| {
            if self.edit().as_ref() != Some(&edit) || self.view() != view || !matches!(self.seam(), Seam::Idle) {
                return;
            }
            let answer = match result {
                Ok(answer) => answer,
                Err(reason) => return self.refuse(reason),
            };
            if self.stamp().is_none_or(|current| {
                let evaluated = answer.stamp;
                (current.workbook, current.model, current.calc) != (evaluated.workbook, evaluated.model, evaluated.calc)
            }) {
                return;
            }
            let (text, caret) = calc_skin::editor::replace_text(&edit.text, start, end, &answer.body.literal);
            self.update(|client| client.apply_draft_evaluation(text, (start, end)));
            (selection.place)((start, caret));
        });
    }

    /// Types the text that the workbook answers with: at the caret of the open entry, or as the start of one in `at`. The keys
    /// after it wait.
    pub fn type_text_of<Q: Query<Answer = String>>(self, at: Key, query: Q) {
        let selection = self.inner().editor_selection.borrow().clone();
        let (edit, view) = (self.edit(), self.view());
        self.ask_in_turn(query, move |result| {
            if self.edit() != edit || self.view() != view || edit.is_none() && self.active() != Some(at) {
                return;
            }
            let typed = match result {
                Ok(answer) => answer.body,
                Err(reason) => return self.refuse(reason),
            };
            let Some(edit) = edit else { return self.begin_edit(at, Some(typed)) };
            let end = edit.text.encode_utf16().count();
            let (start, end) = selection.as_ref().map_or((end, end), |selection| selection.bounds);
            let (text, caret) = calc_skin::editor::replace_text(&edit.text, start, end, &typed);
            self.edit_text(text);
            if let Some(selection) = selection {
                (selection.place)((caret, caret));
            }
        });
    }

    pub fn undo_formula_bar_evaluation(self) -> bool {
        let mut bounds = None;
        self.update(|client| {
            bounds = client.unbake_formula_bar();
            Changes { edit: bounds.is_some(), ..Changes::default() }
        });
        let selection = self.inner().editor_selection.borrow().clone();
        if let Some((selection, bounds)) = selection.zip(bounds) {
            (selection.place)(bounds);
        }
        bounds.is_some()
    }

    pub fn extending_selection(self) -> bool {
        self.navigation_flags.track();
        self.peek(Client::extending_selection)
    }

    pub fn toggle_extend_selection(self) {
        self.update(Client::toggle_extend_selection);
    }

    pub fn adding_selection(self) -> bool {
        self.navigation_flags.track();
        self.peek(Client::adding_selection)
    }

    pub fn toggle_add_selection(self) {
        self.update(Client::toggle_add_selection);
    }

    pub fn end_mode(self) -> bool {
        self.navigation_flags.track();
        self.peek(Client::end_mode)
    }

    pub fn toggle_end_mode(self) {
        self.update(Client::toggle_end_mode);
    }

    pub fn scroll_lock(self) -> bool {
        self.navigation_flags.track();
        self.peek(Client::scroll_lock)
    }

    pub fn toggle_scroll_lock(self) {
        self.update(Client::toggle_scroll_lock);
    }

    pub fn consume_end_mode(self) -> bool {
        let active = self.peek(Client::end_mode);
        if active {
            self.update(Client::consume_end_mode);
        }
        active
    }

    pub fn cancel(self) {
        self.inner().opening.take();
        if self.notebook_profile(&self.view.get_untracked()) {
            self.update(Client::hold_edit);
        } else {
            self.update(Client::cancel);
        }
    }

    /// Ends the draft for a dialog that has its text.
    pub(crate) fn drop_draft(self) {
        self.inner().opening.take();
        self.update(Client::cancel);
    }

    pub fn commit_edit(self) {
        self.note_entry("Entered a formula", "Entered a value");
        self.update(Client::commit_edit);
    }

    pub fn commit_edit_selection(self) {
        self.note_entry("Entered a formula in all selected cells", "Entered a value in all selected cells");
        self.update(Client::commit_edit_selection);
    }

    pub fn commit_legacy_array(self) {
        self.note_entry("Entered an array formula", "Entered an array");
        self.update(Client::commit_legacy_array);
    }

    fn note_entry(self, formula: &'static str, value: &'static str) {
        if let Some(formula_typed) = self.peek(|client| client.edit().map(|edit| edit.text.starts_with('='))) {
            crate::steps::note(self, if formula_typed { formula } else { value }, "");
        }
    }

    /// A double click or a right click on `areas`, before it does anything: a macro or an add-in that listens to it hears of it
    /// first, and `go_on` runs unless one of them cancelled the click. Keys pressed meanwhile wait.
    pub fn click(self, areas: Vec<Area>, right: bool, go_on: impl FnOnce() + 'static) {
        let heard = untrack(|| self.summary()).map(|summary| summary.heard_clicks).unwrap_or_default();
        if !(if right { heard.right } else { heard.double }) {
            return go_on();
        }
        let complete = self.before_next_input(move |goes_on| {
            if goes_on {
                go_on();
            } else {
                self.inner().waiting_click.replace(Some(Box::new(go_on)));
            }
        });
        self.update(|client| {
            client.tell_click(areas, right, complete);
            Changes::default()
        });
    }

    /// The mouse button went down on what it selects. The page selects at once, and macros and add-ins hear of the
    /// outcome when [`Self::press_ended`] is called, as in Excel.
    pub fn press_began(self) {
        self.inner().press.set(Press::Down);
        self.update(|client| {
            client.press(true);
            Changes::default()
        });
    }

    /// The mouse button is up, wherever that happened.
    pub fn press_ended(self) {
        let inner = self.inner();
        if inner.press.get() == Press::Down {
            inner.press.set(Press::Released);
            self.tell_release(&inner);
        }
    }

    fn tell_release(self, inner: &Inner) {
        if inner.press.get() == Press::Released && !self.awaiting_input() && inner.after_commit.borrow().is_none()
            && inner.type_ahead.pending.borrow().is_empty()
        {
            inner.press.set(Press::Up);
            self.update(|client| {
                client.press(false);
                Changes::default()
            });
        }
    }

    /// The link of the cell `at` was followed: a macro or an add-in that listens hears of it.
    pub fn link_followed(self, at: Key) {
        if untrack(|| self.summary()).is_some_and(|summary| summary.heard_clicks.links) {
            self.update(|client| {
                client.tell_link_followed(at);
                Changes::default()
            });
        }
    }

    /// Keep subsequent worksheet input in order while a command obtains the
    /// value it needs to submit its edit. A view switch or Open cancels the read.
    pub fn before_next_input<T>(self, complete: impl FnOnce(T) + 'static) -> impl FnOnce(T) + 'static {
        let inner = self.inner();
        let input = &inner.type_ahead;
        let generation = input.generation.get();
        input.reads.set(input.reads.get() + 1);
        move |result| {
            let inner = self.inner();
            let input = &inner.type_ahead;
            if input.generation.get() != generation {
                return;
            }
            input.reads.set(input.reads.get() - 1);
            complete(result);
            self.replay_type_ahead(&inner);
        }
    }

    /// [`Self::before_next_input`] for an answer that comes from the browser. A view switch does not wait for it.
    pub(crate) fn before_browser_read<T>(self, complete: impl FnOnce(T) + 'static) -> impl FnOnce(T) + 'static {
        let inner = self.inner();
        let generation = inner.type_ahead.generation.get();
        inner.type_ahead.browser_reads.set(inner.type_ahead.browser_reads.get() + 1);
        self.before_next_input(move |result| {
            let input = &self.inner().type_ahead;
            if input.generation.get() == generation {
                input.browser_reads.set(input.browser_reads.get() - 1);
            }
            complete(result);
        })
    }

    /// An entry is on its way to the workbook, or a command still reads what it needs: the next keys
    /// wait in the type-ahead queue, whichever field has the focus.
    pub fn awaiting_input(self) -> bool {
        let inner = self.inner();
        let input = &inner.type_ahead;
        input.reads.get() != 0 || input.edit_frame.get().is_some()
            || matches!(inner.client.borrow().seam(), Seam::Queued | Seam::Previewing | Seam::Committing)
            || inner.client.borrow().travelling()
    }

    /// A worksheet key that reached another part of the page: it waits behind the keys before it.
    pub(crate) fn key_in_turn(self, input: KeyInput) {
        let inner = self.inner();
        inner.type_ahead.pending.borrow_mut().push_back(AfterEntry::Key(input));
        self.replay_type_ahead(&inner);
    }

    /// Keys that a menu held until its entries were drawn: they come before those that wait for the menu.
    pub fn held_keys(self, keys: Vec<KeyInput>) {
        let inner = self.inner();
        for key in keys.into_iter().rev() {
            inner.type_ahead.pending.borrow_mut().push_front(AfterEntry::Key(key));
        }
        self.replay_type_ahead(&inner);
    }

    /// Undo and Redo choose cells of their own, so the next keys wait for what they show.
    pub fn operate_in_turn(self, operation: Operation, notice: Option<String>) {
        self.operate_then(operation, notice, self.shown_before_next_input());
    }

    /// For the end of an operation: the keys pressed from now on wait until the page shows its outcome.
    fn shown_before_next_input(self) -> impl FnOnce(Result<Stamp, Refusal>) + 'static {
        self.before_next_input(move |result: Result<Stamp, Refusal>| if let Ok(stamp) = result {
            self.inner().type_ahead.edit_frame.set(Some(stamp));
        })
    }

    /// The page has just opened and its first workbook is not there yet.
    fn awaiting_workbook(self) -> bool {
        !self.inner().type_ahead.opened.get()
    }

    fn defer_action<F: FnOnce() + 'static>(self, run: F) -> Result<(), F> {
        let queued = !self.inner().type_ahead.pending.borrow().is_empty();
        if !(self.awaiting_input() || self.editor_opens() || self.awaiting_workbook() && queued) {
            return Err(run);
        }
        self.inner().type_ahead.pending.borrow_mut().push_back(AfterEntry::Action(Box::new(run)));
        Ok(())
    }

    /// Keep a click after Enter in input order, even a click back on the draft cell.
    /// The commit's own navigation runs first, then the click, then any queued keys.
    pub fn defer_grid_click(self, select: impl FnOnce() + 'static) -> bool {
        self.awaiting_input() && self.defer_action(select).is_ok()
    }

    /// Enters what is being typed, and then goes on with `select`, a press on another cell or a heading. It comes after the
    /// keys before it, also where those have just begun an entry. `pick` is asked first when they have: a formula may take the
    /// pressed cell as a reference instead.
    pub fn leave_entry_then(self, pick: impl FnOnce() -> bool + 'static, select: impl FnOnce() + 'static) {
        let leave = move || {
            if self.peek(Client::mode).editing() {
                self.commit_edit_then(select);
            } else {
                select();
            }
        };
        if self.awaiting_input() || self.editor_opens() {
            self.after_input(move || if !(self.peek(Client::mode).editing() && pick()) { leave() });
        } else {
            leave();
        }
    }

    /// Run a host request after earlier commands and their frames. Like other
    /// queued input it is cancelled if the edit fails or the workbook changes.
    pub fn after_input(self, run: impl FnOnce() + 'static) {
        if let Err(run) = self.defer_action(run) {
            run();
        }
    }

    /// Runs a navigation or other follow-up only after the carrier confirms the edit.
    pub fn commit_edit_then(self, after: impl FnOnce() + 'static) {
        self.commit_edit_then_with_stamp(move |_| after());
    }

    /// [`Self::commit_edit_then`], with the revision that has the entry, for a further change.
    pub fn commit_edit_then_with_stamp(self, after: impl FnOnce(Stamp) + 'static) {
        if !matches!(self.seam(), Seam::Idle) || self.edit().is_none() {
            return;
        }
        self.inner().after_commit.replace(Some(Box::new(after)));
        self.commit_edit();
    }

    /// Sends a change through the seam: preview, then commit when the preview is clean.
    pub fn submit(self, batch: Batch) {
        self.update(|client| client.submit(batch));
    }

    /// Runs the continuation after a successful commit through the same seam.
    pub fn submit_then(self, batch: Batch, after: impl FnOnce() + 'static) {
        self.submit_then_with_stamp(batch, move |_| after());
    }

    /// Supplies the accepted revision, even if the frame for it is still in transit.
    pub fn submit_then_with_stamp(self, batch: Batch, after: impl FnOnce(Stamp) + 'static) {
        self.submit_with(move |client| client.submit(batch), after);
    }

    pub(crate) fn paste_external_then(self, batch: Batch, selected: Area, after: impl FnOnce() + 'static) {
        self.submit_with(move |client| client.paste_external(batch, selected), move |_| after());
    }

    fn submit_with(self, send: impl FnOnce(&mut Client) -> Changes, after: impl FnOnce(Stamp) + 'static) {
        if !matches!(self.seam(), Seam::Idle) {
            return;
        }
        self.inner().after_commit.replace(Some(Box::new(after)));
        self.update(send);
    }

    pub fn submit_for_review(self, batch: Batch) {
        self.update(|client| client.submit_for_review(batch));
    }

    pub fn submit_for_review_with_effects(self, batch: Batch, budget: Budget) {
        self.update(|client| client.submit_for_review_with_effects(batch, budget));
    }

    pub fn apply_review(self) {
        self.update(Client::apply_review);
    }

    pub fn operate(self, operation: Operation, notice: Option<String>) {
        self.update(|client| {
            client.run(operation, notice);
            Changes::default()
        });
    }

    /// Runs an operation through the workbook port and supplies its receipt.
    pub fn operate_then(
        self, operation: Operation, notice: Option<String>,
        complete: impl FnOnce(Result<Stamp, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.run_then(operation, notice, complete);
            Changes::default()
        });
    }

    /// Runs the operation `make` builds from the handle of `password`, which goes to the host once and beside it.
    /// The keys pressed meanwhile wait for its outcome: a range that a password opens takes the next entry.
    pub(crate) fn operate_with_secret(
        self,
        password: Option<String>,
        make: impl FnOnce(Option<calc_skin::SecretHandle>) -> Operation + 'static,
    ) {
        self.operate_with_secret_then(password, make, self.shown_before_next_input());
    }

    /// The same, and `complete` learns how the operation went.
    pub(crate) fn operate_with_secret_then(
        self,
        password: Option<String>,
        make: impl FnOnce(Option<calc_skin::SecretHandle>) -> Operation + 'static,
        complete: impl FnOnce(Result<Stamp, Refusal>) + 'static,
    ) {
        let Some(password) = password else { return self.operate_then(make(None), None, complete) };
        self.update(|client| {
            client.hold_secret(password, move |held| match held {
                Ok(handle) => self.operate_then(make(Some(handle)), None, complete),
                Err(reason) => {
                    self.refuse(reason.clone());
                    complete(Err(reason));
                }
            });
            Changes::default()
        });
    }

    pub fn review_macro(
        self, procedure: Option<String>,
        complete: impl FnOnce(Result<calc_skin::MacroReview, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.review_macro(procedure, complete);
            Changes::default()
        });
    }

    pub fn set_macro_security(
        self, mode: calc_skin::MacroSecurity,
        complete: impl FnOnce(Result<Stamp, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.set_macro_security(mode, complete);
            Changes::default()
        });
    }

    pub fn run_macro(
        self, approval: u64,
        complete: impl FnOnce(Result<calc_skin::MacroRun, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.run_macro(approval, complete);
            Changes::default()
        });
    }

    /// Review the exact chosen proposal units through the workbook carrier.
    pub fn preview_proposal(
        self, proposal: calc_skin::ProposalId, units: Vec<calc_skin::UnitId>, depth: calc_skin::PreviewDepth,
        complete: impl FnOnce(Result<calc_skin::Preview, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.preview_proposal(proposal, units, depth, complete);
            Changes::default()
        });
    }

    /// Inspect a batch through the carrier without entering the commit seam.
    pub fn preview_batch(
        self, batch: Batch, depth: calc_skin::PreviewDepth,
        complete: impl FnOnce(Result<calc_skin::Preview, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.preview_batch(batch, depth, complete);
            Changes::default()
        });
    }

    /// Return the decision receipt or the typed refusal to the operator.
    pub fn decide_proposal(
        self, proposal: calc_skin::ProposalId, accept: Vec<calc_skin::UnitId>, reject: Vec<calc_skin::UnitId>,
        complete: impl FnOnce(Result<Stamp, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.decide_proposal(proposal, accept, reject, complete);
            Changes::default()
        });
    }

    pub fn open(self, name: String, bytes: Vec<u8>) {
        self.inner().type_ahead.reset();
        self.open_with_password(name, bytes, None);
    }

    /// Opens a workbook with the password it was saved with. One that needs a password and has none asks for it.
    pub(crate) fn open_with_password(self, name: String, bytes: Vec<u8>, password: Option<String>) {
        crate::steps::note(self, "Opened a workbook", crate::steps::kind_of_file(&name));
        self.update(|client| {
            client.open_with(name, bytes, password, move |name, bytes| {
                crate::dialogs::protection::ask_open_password(self, name, bytes);
            })
        });
    }

    /// Requests an empty workbook's name and package. Nothing opens until [`Session::open`] is given them.
    pub fn blank_workbook(self, complete: impl FnOnce(Result<(String, Vec<u8>), Refusal>) + 'static) {
        self.update(|client| {
            client.blank_workbook(complete);
            Changes::default()
        });
    }

    /// Asks the host to read a person's Excel settings file. Nothing changes here until the answer is used.
    pub fn read_customization(
        self, format: calc_skin::CustomizationFormat, bytes: Vec<u8>,
        complete: impl FnOnce(Result<calc_skin::UiCustomization, Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.read_customization(format, bytes, complete);
            Changes::default()
        });
    }

    /// Asks the host for the settings file it keeps, changed by `edits`.
    pub fn write_customization(
        self, base: String, edits: Vec<calc_skin::UiEdit>, format: calc_skin::CustomizationFormat,
        complete: impl FnOnce(Result<(String, Vec<u8>), Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.write_customization(base, edits, format, complete);
            Changes::default()
        });
    }

    /// Gives the program an add-in's file to list and load. How the loading goes is on the watched list.
    pub(crate) fn offer_addin(
        self, name: String, bytes: Vec<u8>, complete: impl FnOnce(Result<(), Refusal>) + 'static,
    ) {
        self.update(|client| {
            client.offer_addin(name, bytes, complete);
            Changes::default()
        });
    }

    /// Requests the current workbook as a file, with its active view.
    pub fn save_copy(self, complete: impl FnOnce(Result<(String, Vec<u8>), Refusal>) + 'static) {
        self.update(|client| client.save_copy(complete));
    }

    // Blocks

    pub(crate) fn install_blocks(self, blocks: crate::view::InstalledBlocks) {
        self.inner().blocks.replace(blocks);
    }

    pub(crate) fn install_docks(self, docks: Vec<DockSpec>, pages: Vec<PageSpec>) {
        let inner = self.inner();
        inner.docks.replace(docks.into());
        inner.pages.replace(pages);
    }

    /// Every panel this window can dock.
    pub fn docks(self) -> Rc<[DockSpec]> {
        self.inner().docks.borrow().clone()
    }

    pub(crate) fn registered_page(self, id: &str) -> Option<PageSpec> {
        self.inner().pages.borrow().iter().find(|page| page.id == id).cloned()
    }

    /// The kinds of thing that are selected now, as a ribbon's contextual tabs name them (`chart`, `picture`,
    /// `shape`). The work area that holds the selection says so with [`Session::set_selection_targets`].
    pub fn selection_targets(self) -> Vec<String> {
        self.local::<SelectionTargets>().0.get()
    }

    /// See [`Session::selection_targets`]. The same kinds again change nothing.
    pub fn set_selection_targets(self, kinds: Vec<String>) {
        let held = self.local::<SelectionTargets>().0;
        if held.with_untracked(|now| *now != kinds) {
            held.set(kinds);
        }
    }

    /// The label of a registered command.
    pub fn command_label(self, id: &CommandId) -> Option<String> {
        self.inner().commands.borrow().spec(id).map(|spec| spec.label.to_string())
    }

    /// Whether a command of this name is registered or declared now.
    pub fn command_known(self, id: &CommandId) -> bool {
        self.inner().commands.borrow().spec(id).is_some()
    }

    /// Whether a command's state is read from the workbook: its checked mark, value or permission follows the
    /// selection. A command without such a binding costs the host nothing to show.
    pub fn command_reads_workbook(self, id: &CommandId) -> bool {
        self.inner().commands.borrow().spec(id).is_some_and(|spec| spec.state.is_some())
    }

    /// A command's state as a drawn bar reads it. `counted` is the bar's own mark: the bar is counted among those
    /// that show workbook states ([`Session::command_states_shown`]) at its first read of such a state, whenever
    /// the command was registered, and gives the mark back with [`Session::bar_gone`].
    pub fn bar_reads(self, id: &CommandId, counted: &mut bool) -> Option<CommandState> {
        if !*counted && self.command_reads_workbook(id) {
            *counted = true;
            self.command_states_shown();
        }
        self.command_state(id)
    }

    /// The bar with this mark is no longer drawn.
    pub fn bar_gone(self, counted: bool) {
        if counted {
            self.command_states_hidden();
        }
    }

    /// A drawn bar with such a command says it shows command states from now on. It must say [`Session::command_states_hidden`]
    /// when it goes.
    pub fn command_states_shown(self) {
        let readers = &self.inner().state_readers;
        readers.set(readers.get() + 1);
    }

    /// A drawn bar went. When the last one goes, the two watches behind command states are released, so a view
    /// that draws no bar leaves the host's watch allowance to its own pages.
    pub fn command_states_hidden(self) {
        let inner = self.inner();
        let left = inner.state_readers.get().saturating_sub(1);
        inner.state_readers.set(left);
        if left == 0
            && let Some(old) = inner.state_watches.borrow_mut().take()
        {
            self.unwatch(old.format);
            self.unwatch(old.permissions);
        }
    }

    /// How many watches are open. A surface that closes takes its own with it.
    pub fn open_watches(self) -> usize {
        self.inner().ticks.borrow().len()
    }

    /// The descriptors of every block a document may place in this window.
    pub fn blocks(self) -> dna_skin_runtime::blocks::Blocks {
        self.inner().blocks.borrow().specs.clone()
    }

    /// Mounts an installed block outside a page, as the shell does for a view's ribbon groups. `None` when
    /// no such block is installed.
    pub fn mount_block(self, block: &str, id: &str, props: serde_json::Value) -> Option<leptos::prelude::AnyView> {
        let mount = self.block_mount(block)?;
        let props: BTreeMap<String, serde_json::Value> = serde_json::from_value(props).unwrap_or_default();
        let label = props.get("label").and_then(|value| value.as_str()).unwrap_or(id).to_owned();
        Some(mount(crate::view::PartContext { session: self, id: id.to_owned(), label, bind: BTreeMap::new(), props }))
    }

    pub(crate) fn block_mount(self, id: &str) -> Option<crate::view::BlockMount> {
        self.inner().blocks.borrow().mounts.get(id).cloned()
    }

    /// Where the selection is in a mounted block.
    pub fn located_in(self, part: &crate::view::PartContext, block: &str, selection: &Selection) -> crate::Located {
        let locate = self.inner().blocks.borrow().locates.get(block).copied();
        locate.map_or(crate::Located::Absent, |locate| locate(part, selection))
    }

    /// Brings a target into view in a stage block that registered how.
    pub fn reveal_in(self, block: &str, target: &calc_skin::Target) {
        let reveal = self.inner().blocks.borrow().reveals.get(block).copied();
        if let Some(reveal) = reveal {
            reveal(self, target);
        }
    }

    /// Every problem that keeps the page from mounting here, with the path to each. It is the check the
    /// command line runs, with this window's blocks and its running command table.
    pub fn page_faults(self, page: &calc_skin::Page) -> Vec<dna_skin_runtime::blocks::Fault> {
        let inner = self.inner();
        let blocks = inner.blocks.borrow();
        let commands = inner.commands.borrow();
        blocks.specs.page_faults(
            page,
            dna_skin_runtime::blocks::Placement {
                commands: Some(&*commands),
                ..dna_skin_runtime::blocks::Placement::page()
            },
        )
    }

    /// Checks a declaration against this window, as the command line checks one against a full installation.
    pub fn validate_declaration(self, source: &str) -> Result<dna_skin_runtime::skin::Validated, String> {
        let inner = self.inner();
        let blocks = inner.blocks.borrow();
        let commands = inner.commands.borrow();
        dna_skin_runtime::skin::validate_in(source, dna_skin_runtime::view::Known {
            blocks: &blocks.specs,
            commands: Some(&*commands),
            panels: Some(&self.panel_ids()),
            extensions: Some(&crate::live_tree::installed()),
        })
    }

    fn panel_ids(self) -> std::collections::BTreeSet<String> {
        self.docks().iter().map(|dock| dock.id.to_string()).collect()
    }

    /// Everything this window can place and run, as the command line reads it to check a document. Commands
    /// that a skin brought are left out: they are that skin's own.
    pub fn installed(self) -> dna_skin_runtime::view::Installed {
        use dna_skin_runtime::commands::{Args, Scope};
        let commands: BTreeMap<String, Args> = self.inner().commands.borrow().iter()
            .filter(|spec| match &spec.about.scope {
                Scope::Skin => false,
                // An installed view's own commands are that view's.
                Scope::Contribution(provider) => !provider.starts_with("custom."),
                Scope::BuiltIn => true,
            })
            .map(|spec| (spec.id.as_str().to_owned(), Args::from_schema(spec.about.args.schema())))
            .collect();
        let about = self.command_descriptors().iter()
            .filter(|known| commands.contains_key(&known.id))
            .map(|known| (known.id.clone(), known.into()))
            .collect();
        dna_skin_runtime::view::Installed {
            blocks: self.blocks(),
            commands,
            about,
            panels: self.panel_ids(),
            extensions: crate::live_tree::installed(),
            tools: crate::arrange::tools(self),
            icons: crate::icons::PICTURES.iter().map(|(name, _)| (*name).to_owned()).collect(),
        }
    }

    /// The first of [`Self::page_faults`] as the message a page shows.
    pub fn validate_page(self, page: &calc_skin::Page) -> Result<(), String> {
        self.page_faults(page).first().map_or(Ok(()), |fault| Err(fault.to_string()))
    }

    // Views

    pub(crate) fn install_layout(self, view: ViewId, layout: crate::view::ViewLayout) {
        self.inner().layouts.borrow_mut().insert(view, layout.into());
    }

    /// The layout the view on stage declared. It follows the view.
    pub fn layout(self) -> crate::view::Layout {
        self.placed.companion.track();
        self.layout_of(&self.view())
    }

    /// The layout a view declared; a view that is not registered has placed nothing.
    pub fn layout_of(self, view: &ViewId) -> crate::view::Layout {
        self.inner().layouts.borrow().get(view).cloned()
            .or_else(|| self.document_layout(view))
            .unwrap_or_default()
    }

    /// Declares the commands that controls of the shell stand for in `place` (`shell.deck`). The shell draws
    /// those controls from the same list, and every view's composition is checked with them.
    pub fn install_shell_controls(self, place: &str, commands: &[&str]) {
        let inner = self.inner();
        let mut controls = inner.shell_controls.borrow_mut();
        controls.retain(|(known, _)| !known.starts_with(&format!("{place}[")));
        controls.extend(commands.iter().enumerate().map(|(index, command)| (format!("{place}[{index}]"), (*command).to_owned())));
    }

    /// What a view asks of this window: its profile, the layout the window holds for it, its panel, and the
    /// shell's own controls around it. The same for a view a crate registered and one a document described.
    pub fn composed(self, view: &ViewId) -> dna_skin_runtime::view::Composed {
        let layout = self.layout_of(view);
        let found = self.find_view(view);
        let mut commands: Vec<(String, String)> = layout.contributions.iter().enumerate()
            .map(|(index, own)| (format!("contributions[{index}].command"), own.command.to_owned()))
            .collect();
        commands.extend(self.inner().shell_controls.borrow().iter().cloned());
        dna_skin_runtime::view::Composed {
            profile: found.as_ref().map(|view| view.spec().profile.into_owned()).unwrap_or_default(),
            stage: layout.stage.to_vec(),
            ribbon: layout.ribbon,
            commands,
            panel: found.and_then(|view| view.dock()).map(|dock| dock.id),
        }
    }

    /// Every problem in what a view asks of this window, checked against what is installed here.
    pub fn composition_faults(self, view: &ViewId) -> Vec<dna_skin_runtime::blocks::Fault> {
        dna_skin_runtime::view::composed_faults(&self.composed(view), self.installed().known())
    }

    /// The same check for several views with the installation read once, as a window runs it when it starts:
    /// each fault with the view it was found in.
    pub fn compositions_faults(self, views: &[ViewId]) -> Vec<(ViewId, dna_skin_runtime::blocks::Fault)> {
        let installed = self.installed();
        views.iter()
            .flat_map(|view| {
                dna_skin_runtime::view::composed_faults(&self.composed(view), installed.known()).into_iter().map(|fault| (view.clone(), fault))
            })
            .collect()
    }

    pub(crate) fn install_block_cancels(self, cancels: Vec<(String, fn(Session) -> bool)>) {
        self.inner().block_cancels.replace(cancels);
    }

    /// Closes the innermost thing a stage block of the view on stage has open. False when nothing was open.
    pub fn cancel_stage(self) -> bool {
        let layout = self.layout_of(&self.view.get_untracked());
        let cancels = self.inner().block_cancels.borrow().clone();
        cancels.into_iter().any(|(block, cancel)| layout.places(&block) && cancel(self))
    }

    fn stage_blocks(self, view: &ViewId) -> Vec<String> {
        self.layout_of(view).stage.to_vec()
    }

    pub(crate) fn install_opening_views(self, views: Vec<Rc<dyn View>>) {
        let inner = self.inner();
        let watch = self.watch(query::ViewPartOf);
        inner.opening_views.replace(Some(OpeningViews {
            watch,
            views,
            opened: None,
            chosen: false,
        }));
        self.choose_opening_view(&inner);
    }

    fn choose_opening_view(self, inner: &Inner) {
        {
            let mut opening = inner.opening_views.borrow_mut();
            let Some(opening) = opening.as_mut() else {
                return;
            };
            let Some(stamp) = self.peek(Client::stamp) else {
                return;
            };
            if opening.opened == Some(stamp.workbook) {
                return;
            }
            let first = opening.opened.replace(stamp.workbook).is_none();
            if first && opening.chosen {
                return;
            }
        }
        // What a workbook suggests is offered and does not open by itself.
        self.show_now(self.first_view());
    }

    /// The view a window opens on: none when its arrangement offers nothing that can open.
    fn first_view(self) -> ViewId {
        self.arrangement.with_untracked(|now| match now {
            Some(now) => now.resolved.first.clone().unwrap_or_else(|| ViewId(String::new())),
            None => self.inner().initial_view.clone(),
        })
    }

    pub(crate) fn follow_arrangement(self, now: WindowArrangement, withheld: BTreeMap<String, String>) {
        let first_time = self.arrangement.with_untracked(Option::is_none);
        self.inner().withheld.replace(withheld);
        let stays = !first_time && now.offers(&self.placed.stage.get_untracked());
        if self.arrangement.with_untracked(|held| held.as_ref() != Some(&now)) {
            self.arrangement.set(Some(now));
        }
        if self.placed.companion.with_untracked(|beside| beside.as_ref().is_some_and(|beside| !untrack(|| self.offers(beside)))) {
            self.close_companion();
        }
        if !stays {
            self.show_now(self.first_view());
        }
    }

    /// What this window offers and who decided it.
    pub fn arrangement(self) -> Option<WindowArrangement> {
        self.arrangement.get()
    }

    /// Whether the window may show the view.
    pub fn offers(self, view: &ViewId) -> bool {
        self.arrangement.with(|now| now.as_ref().is_none_or(|now| now.offers(view)))
    }

    /// Whether the command opens something this window offers. True for every command that opens no view or tool.
    pub fn offers_command(self, command: &str) -> bool {
        self.arrangement.track();
        !self.inner().withheld.borrow().contains_key(command)
    }

    /// The workbook's authored presentation, including opening preferences.
    pub fn view_part(self) -> Live<Answer<query::ViewPartFacts>> {
        let watch = self.inner().opening_views.borrow().as_ref().map(|opening| opening.watch);
        watch.map_or(Live::Loading, |watch| self.read(watch))
    }

    /// Per-session presentation state shared by a view's commands, stage and dock.
    /// State is initialized under the session owner so its reactive signals survive view remounts.
    pub fn local<T: Copy + Default + 'static>(self) -> T {
        let inner = self.inner();
        let mut local = inner.local.borrow_mut();
        *local
            .entry(TypeId::of::<T>())
            .or_insert_with(|| {
                let value = match &inner.owner {
                    Some(owner) => owner.with(T::default),
                    None => T::default(),
                };
                Box::new(value)
            })
            .downcast_ref::<T>()
            .expect("presentation state type agrees with its key")
    }

    pub fn view(self) -> ViewId {
        self.view.get()
    }

    /// Puts a view on the stage, or gives the input to it where it already stands beside the stage. Keys that
    /// wait for an entry to reach the workbook go first, in the view they were typed in; those that wait for
    /// the browser's clipboard, which may never answer, are dropped with that read.
    pub fn show(self, view: ViewId) {
        if self.view.get_untracked() == view {
            return;
        }
        if let Err(reason) = self.request_view(view, ViewCause::Person) {
            self.refuse(Refusal::Invalid { reason });
        }
    }

    /// Shows a view, if the window offers it. Every way to a view comes through here: a command, a key, a
    /// link in a page, a macro and the way back. A refusal has changed nothing, so the caller stops there.
    pub fn request_view(self, view: ViewId, cause: ViewCause) -> Result<(), String> {
        if self.view.get_untracked() == view {
            return Ok(());
        }
        self.may_show(&view)?;
        if untrack(|| self.find_view(&view)).is_none() {
            return Err(format!("There is no view {}.", view.0));
        }
        if cause == ViewCause::Macro && untrack(|| crate::dialog::open(self)).is_some() {
            return Err("Close the dialog before a macro shows another view.".into());
        }
        if cause == ViewCause::Person
            && let Some(opening) = self.inner().opening_views.borrow_mut().as_mut()
            && opening.opened.is_none()
        {
            opening.chosen = true;
        }
        self.show_in_turn(view);
        Ok(())
    }

    fn show_in_turn(self, view: ViewId) {
        let inner = self.inner();
        if inner.type_ahead.browser_reads.get() == 0 && !inner.type_ahead.pending.borrow().is_empty() {
            self.after_input(move || self.show_in_turn(view));
            return;
        }
        self.show_now(view);
    }

    fn show_now(self, view: ViewId) {
        if self.placed.companion.with_untracked(|beside| beside.as_ref() == Some(&view)) {
            return self.focus_slot(Slot::Companion);
        }
        if self.view.get_untracked() == view {
            return;
        }
        if !view.0.is_empty()
            && let Err(reason) = self.may_show(&view)
        {
            self.refuse(Refusal::Invalid { reason });
            return;
        }
        self.inner().type_ahead.reset();
        self.leave_view();
        self.remember_sheet();
        self.placed.stage.set(view.clone());
        self.placed.focus.set(Slot::Stage);
        self.view.set(view);
        self.leave_hidden_sheet();
        // A dialog acts on the view it was opened over.
        crate::dialog::close(self);
    }

    /// The visible sheet the window is on, to come back to it from a view that works on a hidden one.
    pub(crate) fn remember_sheet(self) {
        let place = untrack(|| {
            let sheet = self.active_sheet()?;
            self.summary()?.sheets.iter().any(|entry| entry.sheet == sheet && entry.visible).then_some(())?;
            Some((self.stamp()?.workbook, sheet))
        });
        if place.is_some() {
            self.inner().visible_sheet.set(place);
        }
    }

    /// A worksheet view shows visible sheets only. The Notebook works on a hidden one, so a change to a view with
    /// a grid goes back to the visible sheet the window was on, or to the first.
    pub(crate) fn leave_hidden_sheet(self) {
        let to = untrack(|| {
            if !self.layout().places("grid") {
                return None;
            }
            let (active, book) = (self.active_sheet()?, self.summary()?);
            let visible = |sheet: Sheet| book.sheets.iter().any(|entry| entry.sheet == sheet && entry.visible);
            if visible(active) || !book.sheets.iter().any(|entry| entry.sheet == active) {
                return None;
            }
            let workbook = self.stamp()?.workbook;
            self.inner().visible_sheet.get()
                .filter(|(owner, sheet)| *owner == workbook && visible(*sheet))
                .map(|(_, sheet)| sheet)
                .or_else(|| book.sheets.iter().find(|entry| entry.visible && entry.worksheet).map(|entry| entry.sheet))
        });
        if let Some(sheet) = to {
            self.navigate(Target::Sheet(sheet));
        }
    }

    // Commands and keys

    pub fn context(self) -> Context {
        let summary = self.inner().summary.get();
        let view = self.view.get_untracked();
        let mode = self.mode_in(&view);
        let blocks = self.stage_blocks(&view);
        self.peek(|client| Context {
            view,
            mode,
            blocks,
            component: None,
            read_only: summary.is_some_and(|watch| match client.read(watch) {
                Live::Ready(answer) => answer.body.capabilities.read_only,
                _ => false,
            }),
        })
    }

    /// What every surface shows for the command now: whether it would run, and what it reflects of the
    /// selection. The caller runs again when the selection, the mode, the view or an answer changes. The format
    /// and permission watches are shared: one pair for the current selection, however many commands read it.
    pub fn command_state(self, id: &CommandId) -> Option<CommandState> {
        let spec = self.inner().commands.borrow().spec(id).cloned()?;
        self.view.track();
        self.arrangement.track();
        self.mode();
        Some(self.state_of(&spec, true))
    }

    /// The whole command table as it stands after every registration: each command once, in order of ID, with
    /// its arguments, condition, chords and Office IDs. It is the same for every workbook and holds no handler.
    pub fn command_descriptors(self) -> Vec<CommandDescriptor> {
        let inner = self.inner();
        inner.commands.borrow().describe(&inner.keymap.borrow())
    }

    /// The live state of every command for this session's selection, asked for when wanted. It is apart from
    /// the static table: this one reads the workbook.
    pub fn command_states(self) -> Vec<(CommandId, CommandState)> {
        let specs: Vec<CommandSpec> = self.inner().commands.borrow().iter().cloned().collect();
        self.view.track();
        self.mode();
        specs.into_iter().map(|spec| (spec.id.clone(), self.state_of(&spec, true))).collect()
    }

    /// The command an Office control ID (`idMso`) stands for.
    pub fn command_for_office(self, id_mso: &str) -> Option<CommandId> {
        self.inner().commands.borrow().for_office(id_mso).map(|spec| spec.id.clone())
    }

    /// Removes the commands a provider contributed. Returns how many went.
    pub fn remove_contributed_commands(self, provider: &str) -> usize {
        let gone = self.inner().commands.borrow_mut().remove_contributions(provider);
        if gone > 0 {
            self.local::<crate::arrange::qat::Providers>().0.update(|count| *count += 1);
        }
        gone
    }

    /// `aim` moves the shared watches to the current selection and tracks them; without it the watches are
    /// read where they are, and count only if they are for the current selection.
    fn state_of(self, spec: &CommandSpec, aim: bool) -> CommandState {
        let inner = self.inner();
        let context = self.context();
        let (selection, stamp) = match aim {
            true => (self.selection(), self.stamp()),
            false => self.peek(|client| (client.selection().cloned(), client.stamp())),
        };
        let cells = selection.as_ref().and_then(|selection| match (&selection.target, selection.active) {
            (SourceRef::Cells { areas, .. }, Some(active)) => Some((areas.clone(), active)),
            _ => None,
        });
        let bound = spec.state.is_some();
        if aim && bound {
            let held = inner.state_watches.borrow().as_ref().map(|held| (held.areas.clone(), held.active));
            if held != cells {
                if let Some(old) = inner.state_watches.borrow_mut().take() {
                    self.unwatch(old.format);
                    self.unwatch(old.permissions);
                }
                if let Some((areas, active)) = cells.clone() {
                    let format = self.watch(query::CellFormatFor { areas: areas.clone(), active });
                    let permissions = self.watch(query::EditPermissionsFor { areas: areas.clone(), active });
                    *inner.state_watches.borrow_mut() = Some(StateWatches { areas, active, format, permissions });
                }
            }
        }
        let watches = inner.state_watches.borrow().as_ref().and_then(|held| {
            (Some((&held.areas, &held.active)) == cells.as_ref().map(|(areas, active)| (areas, active)))
                .then_some((held.format, held.permissions))
        });
        fn read<Q: Query>(session: Session, watch: Watch<Q>, track: bool) -> Live<Answer<Q::Answer>> {
            if track { session.read(watch) } else { session.inner().client.borrow().read(watch) }
        }
        // An answer counts when it is whole and for this selection; a refusal means the host cannot say.
        fn fact<T>(live: &Live<Answer<T>>, fits: impl Fn(&T) -> bool) -> Fact<&T> {
            match live {
                Live::Ready(answer) if answer.coverage == Coverage::Complete && fits(&answer.body) => Fact::Known(&answer.body),
                Live::Refused(_) => Fact::Unsupported,
                _ => Fact::Pending,
            }
        }
        let (format, permissions) = match (bound, &cells, watches) {
            (false, ..) => (Live::Idle, Live::Idle),
            (true, None, _) => (Live::Refused(Refusal::StaleSelection), Live::Refused(Refusal::StaleSelection)),
            (true, Some(_), None) => (Live::Loading, Live::Loading),
            (true, Some(_), Some((format, permissions))) => (read(self, format, aim), read(self, permissions, aim)),
        };
        let geometry = match (bound, aim) {
            (false, _) => Live::Idle,
            (true, true) => self.worksheet_geometry(),
            (true, false) => untrack(|| self.worksheet_geometry()),
        };
        let active = cells.as_ref().map(|(_, active)| *active);
        let sheet = active.map(|at| Sheet(at.0, at.1));
        let on_sheet = inner.geometry.get().map(|(sheet, _)| sheet) == sheet;
        let protected = |read: fn(Self) -> bool| if aim { read(self) } else { untrack(|| read(self)) };
        let sparkline = self.local::<crate::sparklines::ActiveSparkline>().0;
        let sparkline = match spec.state {
            Some(crate::commands::StateBinding::Sparkline(_)) if aim => sparkline.get(),
            Some(crate::commands::StateBinding::Sparkline(_)) => sparkline.get_untracked(),
            _ => None,
        };
        let chart = self.local::<crate::charts::ActiveChart>().0;
        let chart = match spec.state {
            Some(crate::commands::StateBinding::Chart(_)) if aim => chart.get(),
            Some(crate::commands::StateBinding::Chart(_)) => chart.get_untracked(),
            _ => None,
        };
        let pivot = self.local::<crate::pivots::ActivePivot>().0;
        let pivot = match spec.state {
            Some(crate::commands::StateBinding::Pivot(_)) if aim => pivot.get(),
            Some(crate::commands::StateBinding::Pivot(_)) => pivot.get_untracked(),
            _ => None,
        };
        // With an object selected the Home tab shows how its text looks.
        use crate::commands::StateBinding as Binding;
        let lettered = matches!(
            spec.state,
            Some(Binding::Bold | Binding::Italic | Binding::Underline | Binding::FontName | Binding::FontSize | Binding::Horizontal(_) | Binding::Vertical(_))
        );
        let text = (lettered && cells.is_none()).then(|| {
            let text = || crate::charts::object_text(self);
            if aim { text() } else { untrack(text) }
        }).flatten().map(|look| dna_skin_runtime::edits::as_format(&look));
        let mut state = spec.state(&context, &StateFacts {
            sparkline: sparkline.as_deref(),
            pivot: pivot.as_deref(),
            pivot_fields: protected(|session| session.local::<crate::pivots::FieldListDisplay>().beside(&session.view())),
            chart: chart.as_deref().map(|chart| &chart.facts),
            stamp,
            selection_seq: selection.as_ref().map_or(0, |selection| selection.seq),
            format: text.as_ref().map_or_else(|| fact(&format, |facts| Some(facts.active) == active), Fact::Known),
            geometry: fact(&geometry, |_| on_sheet),
            selected: match cells.as_ref().map(|(areas, _)| areas.as_slice()) { Some([one]) => Some(*one), _ => None },
            sheet_protected: protected(crate::dialogs::protection::sheet_protected),
            structure_protected: protected(crate::dialogs::protection::structure_protected),
            formula_bar: protected(|session| session.local::<crate::formula_bar::FormulaBar>().shown()),
            all_notes: protected(|session| session.local::<crate::note_display::NoteDisplay>().all.get()),
            object_size: match spec.state {
                Some(crate::commands::StateBinding::ObjectHeight | crate::commands::StateBinding::ObjectWidth) => {
                    let size = self.local::<crate::charts::ObjectSize>().0;
                    if aim { size.get() } else { size.get_untracked() }
                }
                _ => None,
            },
            watch_window: protected(|session| session.local::<crate::note_display::WatchDisplay>().beside(&session.view())),
            navigation_pane: protected(|session| session.local::<crate::note_display::NoteDisplay>().navigation_beside(&session.view())),
            comments_pane: protected(|session| session.local::<crate::note_display::NoteDisplay>().comments_beside(&session.view())),
            object_picker: protected(|session| session.local::<crate::shapes::ObjectPicker>().0.get()),
            focus_cell: protected(|session| session.local::<crate::focus_cell::FocusCell>().0.get()),
            format_stale_values: protected(|_| crate::stale_values::format_stale_values()),
            calculation: {
                let mode = || self.summary().and_then(|book| book.calculation);
                if aim { mode() } else { untrack(mode) }
            },
            chart_part: {
                let part = || crate::charts::chosen_part(self);
                if aim { part() } else { untrack(part) }
            },
            border_tool: {
                let tool = || self.local::<crate::border_pen::BorderPen>().tool.get();
                if aim { tool() } else { untrack(tool) }
            },
            permissions: match fact(&permissions, |_| true) {
                Fact::Known(permissions) => Fact::Known(*permissions),
                Fact::Pending => Fact::Pending,
                Fact::Unsupported => Fact::Unsupported,
            },
        });
        if state.enabled && lettered && cells.is_none() {
            let chart = self.local::<crate::charts::ActiveChart>().0;
            let chart = if aim { chart.with(Option::is_some) } else { chart.with_untracked(Option::is_some) };
            let why = if text.is_none() {
                Some(dna_skin_runtime::edits::NO_TEXT)
            } else if chart && matches!(spec.state, Some(Binding::Underline | Binding::Horizontal(_) | Binding::Vertical(_))) {
                Some("The texts of a chart cannot be underlined or aligned yet.")
            } else {
                None
            };
            if let Some(why) = why {
                (state.enabled, state.reason) = (false, Some(why.into()));
            }
        }
        if inner.commands.borrow().is_declared(&spec.id) {
            (state.enabled, state.reason) = (false, Some(crate::commands::NOT_IN_THIS_WINDOW.into()));
        }
        let limit = || {
            let id = spec.id.as_str();
            crate::files::limit(self, id).or_else(|| crate::dialogs::protection::limit(self, id).map(str::to_owned))
        };
        if state.enabled && let Some(why) = if aim { limit() } else { untrack(limit) } {
            (state.enabled, state.reason) = (false, Some(why));
        }
        if let Some(reason) = inner.withheld.borrow().get(spec.id.as_str()) {
            (state.enabled, state.reason) = (false, Some(reason.clone()));
        }
        state
    }

    pub fn register(
        self,
        spec: CommandSpec,
        handler: impl Fn(&Invocation) -> Result<(), String> + 'static,
    ) {
        let contributed = matches!(spec.about.scope, dna_skin_runtime::commands::Scope::Contribution(_));
        self.inner().commands.borrow_mut().register(spec, handler);
        if contributed {
            self.local::<crate::arrange::qat::Providers>().0.update(|count| *count += 1);
        }
    }

    /// See [`crate::commands::CommandTable::declare`].
    pub fn declare(self, spec: CommandSpec) {
        self.inner().commands.borrow_mut().declare(spec);
    }

    pub fn bind(self, layer: Layer, when: When, chord: &str, command: CommandId) {
        self.inner()
            .keymap
            .borrow_mut()
            .bind(layer, when, chord, command);
    }

    /// Gives a view the key tips of its resolved ribbon profile, in place of the ones it had. An open path
    /// that is no longer there closes.
    pub fn set_key_tips(self, view: ViewId, tips: std::sync::Arc<KeyTree>) {
        let gone = self.view.get_untracked() == view
            && self.tip_path.get_untracked().is_some_and(|path| !path.is_empty() && tips.choices(&path).is_empty() && tips.tip(&path).is_none());
        self.inner().keymap.borrow_mut().set_key_tips(view, tips);
        if gone {
            self.dismiss_key_tips();
        }
    }

    fn key_tree(self, view: &ViewId) -> Option<std::sync::Arc<KeyTree>> {
        self.inner().keymap.borrow().key_tips(view).cloned()
    }

    pub fn key_tip_path(self) -> Option<String> {
        self.tip_path.get()
    }

    pub fn dismiss_key_tips(self) {
        if self.tip_path.get_untracked().is_some() {
            self.tip_path.set(None);
        }
    }

    /// The tips that show now. One with two keys, such as Format Painter's F P, shows both until the first
    /// is pressed.
    pub fn key_tip_choices(self) -> Vec<KeyChoice> {
        let Some(path) = self.key_tip_path() else {
            return Vec::new();
        };
        self.skin.track();
        self.key_tree(&self.view())
            .map(|tree| tree.choices(&path))
            .unwrap_or_default()
            .into_iter()
            .filter(|choice| !choice.tip.hidden)
            .filter(|choice| choice.tip.action != KeyTipAction::QuickAccess
                || self.quick_access(&choice.keys).is_some())
            .collect()
    }

    pub fn key_tip_label(self, tip: &KeyTip) -> String {
        if tip.action == KeyTipAction::QuickAccess
            && let Some(run) = self.quick_access(&tip.path)
            && let Some(spec) = self.inner().commands.borrow().spec(&run.command)
        {
            return spec.label.to_string();
        }
        tip.label.clone()
    }

    /// What the digit after Alt runs: the command at that place of the Quick Access Toolbar as it shows now.
    fn quick_access(self, digit: &str) -> Option<Invocation> {
        crate::arrange::qat::at_tip(self, digit)
    }

    /// Cancel the pending dialog of a command group or return to the parent key tips.
    pub fn step_back_key_tips(self, close_group_dialog: impl FnOnce() -> bool) -> bool {
        let Some(path) = self.tip_path.get_untracked() else {
            return false;
        };
        let view = self.view.get_untracked();
        let command_group = self.key_tree(&view)
            .is_some_and(|tree| tree.tip(&path).is_some_and(|tip| matches!(tip.action, KeyTipAction::CommandGroup(_))));
        if command_group && close_group_dialog() {
            self.dismiss_key_tips();
            return true;
        }
        self.tip_path.set(match path.as_str() {
            "" => None,
            path => Some(path.rsplit_once(' ').map_or("", |(parent, _)| parent).to_owned()),
        });
        true
    }

    pub fn toggle_key_tips(self) {
        let context = self.context();
        if matches!(context.mode, InputMode::Ready | InputMode::KeyTips)
            && self.inner().keymap.borrow().key_tips(&context.view).is_some()
        {
            self.tip_path.update(|path| *path = path.is_none().then(String::new));
        }
    }

    /// Presses one key while the key tips show. A key that no tip goes on with does nothing.
    pub fn choose_key_tip(self, key: &str) {
        let Some(path) = self.tip_path.get_untracked() else {
            return;
        };
        let Some(tree) = self.key_tree(&self.view.get_untracked()) else {
            return;
        };
        let Some(path) = tree.step(&path, key) else {
            return;
        };
        match tree.tip(&path).cloned() {
            Some(tip) => self.take_key_tip(tip),
            None => self.tip_path.set(Some(path)),
        }
    }

    /// Does what a shown tip does, as a click on it asks.
    pub fn take_key_tip(self, tip: KeyTip) {
        let run = |id: &str| {
            let _ = self.run(&Invocation { command: CommandId::from(id), args: tip.args.clone() });
        };
        match tip.action {
            KeyTipAction::Group => self.tip_path.set(Some(tip.path)),
            KeyTipAction::Command(ref id) => {
                self.dismiss_key_tips();
                run(id);
            }
            KeyTipAction::CommandGroup(ref id) => {
                self.dismiss_key_tips();
                run(id);
                self.tip_path.set(Some(tip.path));
            }
            KeyTipAction::QuickAccess => {
                if let Some(run) = self.quick_access(&tip.path) {
                    self.dismiss_key_tips();
                    let _ = self.run(&run);
                }
            }
            KeyTipAction::Box(place) => {
                self.dismiss_key_tips();
                crate::command_bar::enter_box(place);
            }
            KeyTipAction::NotModelled { owner } => {
                self.dismiss_key_tips();
                self.refuse(Refusal::NotModelled { owner, what: tip.label });
            }
        }
    }

    /// Record that a mouse gesture used Alt, so releasing it does not open key tips.
    pub fn use_alt_for_pointer(self) {
        self.inner().alt_tap.set(false);
    }

    /// Bare Alt activates the Deck only after release, without swallowing Alt chords.
    pub fn key_released(self, input: &KeyInput) {
        self.inner().alt_letter.take();
        if input.key == "Alt" && self.inner().alt_tap.replace(false) {
            // After an entry it waits its turn, and the keys that follow wait behind it.
            let answer = move || if self.menus_answer_alt() {
                self.call_menu(None);
            } else {
                self.toggle_key_tips();
            };
            if self.awaiting_workbook() {
                self.inner().type_ahead.pending.borrow_mut().push_back(AfterEntry::Action(Box::new(answer)));
            } else {
                self.after_input(answer);
            }
        }
    }

    /// The view has key tips or a menu bar that Alt goes to.
    fn answers_alt(self, view: &ViewId) -> bool {
        self.inner().keymap.borrow().key_tips(view).is_some() || self.menus_answer_alt()
    }

    /// The view with the keys has a menu bar of its own and no ribbon, so Alt and F10 are the menu bar's.
    fn menus_answer_alt(self) -> bool {
        untrack(|| self.document())
            .is_some_and(|document| !document.manifest.chrome.menus.is_empty() && document.manifest.chrome.ribbon.is_none())
    }

    fn call_menu(self, letter: Option<char>) {
        self.local::<MenuCall>().0.update(|(count, called)| {
            *count += 1;
            *called = letter;
        });
    }

    /// How often the keys have gone to the view's menu bar, and the letter of the menu to open the last time.
    pub fn menu_call(self) -> (u64, Option<char>) {
        self.local::<MenuCall>().0.get()
    }

    /// Alt with a menu's letter opens that menu, and F10 goes to the first. True when it was such a key.
    fn menu_key(self, input: &KeyInput) -> bool {
        if input.ctrl || input.shift || input.meta || input.alt_graph || input.composing || !self.menus_answer_alt() {
            return false;
        }
        if !input.alt {
            let menu = input.key == "F10";
            if menu {
                self.call_menu(None);
            }
            return menu;
        }
        let mut letters = input.key.chars().flat_map(char::to_lowercase);
        let (Some(letter), None) = (letters.next(), letters.next()) else { return false };
        let opens = untrack(|| self.document()).is_some_and(|document| {
            document.manifest.chrome.menus.iter().any(|menu| menu.mnemonic.is_some_and(|own| own.to_lowercase().eq([letter])))
        });
        if opens {
            self.call_menu(Some(letter));
        }
        opens
    }

    /// Registers a view's commands with their profile keys.
    pub fn install(self, commands: Vec<ViewCommand>) {
        for command in commands {
            let id = command.spec.id.clone();
            let run = command.run;
            self.register(command.spec, move |invocation| run(invocation));
            for (layer, when, chord) in command.chords {
                self.bind(layer, when, chord, id.clone());
            }
        }
    }

    /// Every problem a ribbon profile has in this window: the profile's own, and each control whose command
    /// is not registered here or does not take the arguments the profile supplies.
    pub fn ribbon_faults(self, profile: &dna_skin_runtime::ribbon::RibbonProfile) -> Vec<dna_skin_runtime::blocks::Fault> {
        let inner = self.inner();
        let commands = inner.commands.borrow();
        profile.check(Some(&*commands))
    }

    /// Takes the Office identifiers of the registered commands from a profile: the profile is where an
    /// `idMso` is bound to a command, once, and the command table and its export repeat it.
    pub(crate) fn install_office_ids(self, profile: &dna_skin_runtime::ribbon::RibbonProfile) {
        let inner = self.inner();
        let mut commands = inner.commands.borrow_mut();
        for (command, ids) in profile.office_ids() {
            commands.set_office(&CommandId::from(command.as_str()), ids.into_iter().map(Into::into).collect());
        }
    }

    /// Replace the manifest's part of the one command table and keymap atomically.
    pub fn set_skin_layer(self, skin: Option<&calc_skin::SkinManifest>) -> Result<(), String> {
        let inner = self.inner();
        let workbook = skin.map(|_| self.peek(Client::stamp).map(|stamp| stamp.workbook)
            .ok_or("Open a workbook to try on a skin")).transpose()?;
        let (commands, keymap) = self.skin_layer(skin)?;
        *inner.commands.borrow_mut() = commands;
        *inner.keymap.borrow_mut() = keymap;
        inner.skin_workbook.set(workbook);
        self.skin.update(|(revision, manifest)| {
            *revision = revision.wrapping_add(1);
            *manifest = skin.cloned().map(Box::new);
        });
        Ok(())
    }

    fn skin_layer(self, skin: Option<&SkinManifest>) -> Result<(CommandTable, Keymap), String> {
        let inner = self.inner();
        let mut commands = inner.commands.borrow().clone();
        commands.clear_skin_sequences();
        if let Some(skin) = skin {
            for sequence in &skin.commands {
                let steps = sequence.steps.iter().map(|(command, args)| Invocation {
                    command: CommandId::from(command.as_str()),
                    args: args.clone(),
                }).collect();
                commands
                    .register_sequence(&sequence.id, &sequence.label, steps, move |step| {
                        self.run(step).map_err(|_| self.peek(|client| client.notice().to_owned()))
                    })
                    .map_err(|error| self.command_error(&error))?;
            }
        }
        let mut keymap = inner.keymap.borrow().clone();
        let bindings = skin.and_then(|skin| skin.keymap.as_ref()).map_or(&[][..], |keys| &keys.bindings);
        keymap.set_skin(bindings, &commands).map_err(|errors| {
            errors.into_iter().map(dna_skin_runtime::skin::keymap_error).collect::<Vec<_>>().join("\n")
        })?;
        Ok((commands, keymap))
    }

    /// What a key would do in the view that a draft makes, without calling a command.
    pub fn trial_key(
        self,
        view: &calc_skin::ViewManifest,
        input: &KeyInput,
        mode: InputMode,
    ) -> Result<Option<(CommandId, String)>, String> {
        let inner = self.inner();
        let bindings = view.keymap.as_ref().map_or(&[][..], |keys| &keys.bindings);
        let mut keys = inner.keymap.borrow().clone();
        keys.set_view(&view.id, Some(bindings));
        let context = Context {
            blocks: vec![view.stage.block.clone()],
            view: view.id.clone(),
            mode,
            read_only: false,
            component: None,
        };
        let Resolution::Command(command) = keys.resolve(input, &context) else { return Ok(None) };
        if let Some(own) = view.commands.iter().find(|own| own.id == command.as_str()) {
            return Ok(Some((command, own.label.clone())));
        }
        let commands = inner.commands.borrow();
        if !commands.can_run(&command, &context) {
            return Ok(None);
        }
        Ok(commands.spec(&command).map(|spec| (command, spec.label.to_string())))
    }

    /// Read a view-owned setting. A workbook's authored settings apply at open.
    /// Classic and a view document take none.
    pub fn view_setting(self, view: &str, setting: &str) -> Option<serde_json::Value> {
        let id = ViewId(view.into());
        if !takes_skin(&id) {
            return None;
        }
        self.skin
            .with(|(_, skin)| skin.as_ref()?.views.get(&id)?.get(setting).cloned())
            .or_else(|| {
                let Live::Ready(part) = self.view_part() else {
                    return None;
                };
                if self.stamp()?.workbook != part.stamp.workbook {
                    return None;
                }
                part.body.skin?.views.get(&id)?.get(setting).cloned()
            })
    }

    /// Pages authored with the workbook and any offered layout under an active Try-On, in a view that takes
    /// them.
    pub fn skin_pages(self) -> BTreeMap<String, calc_skin::Page> {
        if !takes_skin(&self.view()) {
            return BTreeMap::new();
        }
        let authored = match self.view_part() {
            Live::Ready(part) if self.stamp().is_some_and(|stamp| stamp.workbook == part.stamp.workbook) =>
                part.body.skin.map(|skin| skin.pages),
            _ => None,
        };
        let mut pages = authored.unwrap_or_default();
        self.skin.with(|(_, skin)| {
            if let Some(skin) = skin {
                pages.extend(skin.pages.clone());
            }
        });
        pages
    }

    /// An opted-in layer's panel placement and the revision that owns it.
    pub fn skin_panel(self, id: &str) -> Option<(u64, DockSide, Option<u16>)> {
        if !takes_skin(&self.view()) {
            return None;
        }
        self.skin.with(|(revision, skin)| {
            let skin = skin.as_ref()?;
            for side in [DockSide::Right, DockSide::Bottom] {
                let Some(panels) = skin.shell.panels.get(side.label()) else {
                    continue;
                };
                for panel in panels {
                    match panel {
                        DockPanel::Id(name) if name == id => return Some((*revision, side, None)),
                        DockPanel::Sized { id: name, width_px } if name == id => {
                            return Some((*revision, side, Some(width_px.get())));
                        }
                        _ => {}
                    }
                }
            }
            None
        })
    }

    /// Runs a command. Every route ends here: a key, a Deck button, the command search, a skin's
    /// sequence, a view request from a macro or an agent. A refusal is shown on the Strip.
    pub fn run(self, invocation: &Invocation) -> Result<(), CommandError> {
        let inner = self.inner();
        use crate::dialogs::format_cells::{OPEN, OPEN_ALIGNMENT, OPEN_FONT, OPEN_NUMBER};
        // The seam is idle between consecutive font lookups. File and print
        // buttons need the same ordering as Ctrl+S, F12 and Ctrl+P.
        if matches!(
            invocation.command.as_str(),
            OPEN | OPEN_ALIGNMENT | OPEN_FONT | OPEN_NUMBER | crate::paste_special::PASTE
                | crate::files::NEW | crate::files::OPEN | crate::files::SAVE | crate::files::SAVE_AS
                | crate::files::DOWNLOAD | crate::files::PRINT | crate::files::CLOSE
                | "classic.print-preview" | "classic.print-selection"
        ) && self.awaiting_input() {
            inner.type_ahead.pending.borrow_mut().push_back(AfterEntry::Command(invocation.clone()));
            return Ok(());
        }
        let handler = inner
            .commands
            .borrow()
            .admit(invocation, &self.context());
        // The state every surface shows is read again here, so a key or a sequence meets the same answer a
        // greyed-out control gives. The table is released before the handler runs.
        let bound = inner.commands.borrow().spec(&invocation.command).filter(|spec| spec.state.is_some()).cloned();
        let withheld = inner.withheld.borrow().get(invocation.command.as_str()).cloned().or_else(|| {
            untrack(|| crate::dialogs::protection::limit(self, invocation.command.as_str())).map(str::to_owned)
        });
        let handler = withheld.map_or(handler, |reason| Err(CommandError::Refused(reason)));
        let handler = handler.and_then(|run| match bound.map(|spec| self.state_of(&spec, false)) {
            Some(CommandState { enabled: false, reason, .. }) => Err(CommandError::Refused(
                reason.unwrap_or_else(|| "The command is not available here.".into()),
            )),
            _ => Ok(run),
        });
        // Before it runs: what the command sets off comes after it.
        let step = inner.commands.borrow().spec(&invocation.command).and_then(crate::steps::of_command);
        if let Some((about, step)) = step {
            crate::steps::note(self, about, step);
        }
        let result = handler.and_then(|run| run(invocation).map_err(CommandError::Refused));
        if let Err(error) = &result {
            if step.is_some() {
                crate::steps::refused(self);
            }
            let text = self.command_error(error);
            self.update(|client| client.refuse(Refusal::Invalid { reason: text }));
        }
        result
    }

    pub fn command_error(self, error: &CommandError) -> String {
        match error {
            CommandError::Unknown(id) => format!("There is no command {id}."),
            CommandError::NotNow(id) => {
                let commands = self.inner();
                let commands = commands.commands.borrow();
                let label = commands.spec(id).map_or(id.as_str(), |spec| &spec.label);
                format!("{label} is not available now.")
            }
            CommandError::BadArguments(id, reason) => {
                let commands = self.inner();
                let commands = commands.commands.borrow();
                let label = commands.spec(id).map_or(id.as_str(), |spec| &spec.label);
                format!("{label} was not run: {reason}.")
            }
            CommandError::Refused(text) => text.clone(),
        }
    }

    pub fn command(self, id: &'static str) -> Result<(), CommandError> {
        self.run(&Invocation::of(CommandId::new(id)))
    }

    /// A key press. `true` when the session took it and the browser must not.
    pub fn key(self, input: &KeyInput, focus: Focus) -> bool {
        self.key_in_component(input, focus, None)
    }

    /// Dispatch an editor key with the current selection and a way to place its replacement.
    pub fn key_from_editor(
        self,
        input: &KeyInput,
        component: Option<&str>,
        bounds: (usize, usize),
        place: impl Fn((usize, usize)) + 'static,
    ) -> bool {
        let inner = self.inner();
        inner.editor_selection.replace(Some(EditorSelection { bounds, place: Rc::new(place) }));
        let handled = self.key_in_component(input, Focus::Editor, component)
            || self.local::<crate::formula_bar::FormulaBar>().point(input);
        inner.editor_selection.take();
        handled
    }

    /// The key as a macro took it with `Application.OnKey`, if one did.
    fn macro_key(self, input: &KeyInput) -> Option<String> {
        let taken = untrack(|| self.summary())?.macro_keys;
        if taken.is_empty() {
            return None;
        }
        input.excel_keys().into_iter().find(|key| taken.contains(key))
    }

    /// A menu that has the keyboard gets the keys that waited for it a moment later, and a submenu that opens from it
    /// takes the keyboard a moment later. A new key comes after those: `true` when it waits too, and then neither the
    /// menu nor the browser may act on it now.
    pub fn menu_key_waits(self, input: &KeyInput) -> bool {
        let inner = self.inner();
        let waits = !inner.type_ahead.replaying.get()
            && (inner.type_ahead.drawing.get() > 0 || !inner.type_ahead.pending.borrow().is_empty())
            && inner.type_ahead.menu.get().and_then(focused_in).is_some()
            && !matches!(input.key.as_str(), "Alt" | "Control" | "Meta" | "Shift" | "AltGraph" | "CapsLock");
        if waits {
            inner.type_ahead.pending.borrow_mut().push_back(AfterEntry::Key(input.clone()));
        }
        waits
    }

    /// Resolve a key from a view's named keyboard component through the shared map.
    pub fn key_in_component(self, input: &KeyInput, focus: Focus, component: Option<&str>) -> bool {
        let inner = self.inner();
        // With Alt a Mac types other characters than the key's own, so those stay text.
        let plain = input.key.len() == 1 && input.key.as_bytes()[0].is_ascii_alphanumeric();
        *inner.alt_letter.borrow_mut() = (plain && input.alt && !input.alt_graph).then(|| input.key.clone());
        // A dialog that is still opening takes the keys once its first field has the focus.
        if component.is_none() && matches!(focus, Focus::Stage | Focus::Editor) && crate::dialog::opening_takes(self, input) {
            return true;
        }
        if component.is_some() && self.menu_key_waits(input) {
            return true;
        }
        let mut context = self.context();
        context.component = component.map(str::to_owned);
        let bare_alt = input.key == "Alt" && !input.ctrl && !input.shift && !input.meta && !input.alt_graph && !input.composing;
        let bar_waits = focus == Focus::Editor && inner.type_ahead.bar.get()
            && (inner.opening.borrow().is_some() || !inner.type_ahead.pending.borrow().is_empty());
        if component.is_none() && (focus == Focus::Stage && self.editor_opens() || bar_waits)
            && !matches!(input.key.as_str(), "Alt" | "Control" | "Meta" | "Shift" | "AltGraph" | "CapsLock")
        {
            inner.alt_tap.set(false);
            inner.type_ahead.pending.borrow_mut().push_back(AfterEntry::Key(input.clone()));
            return true;
        }
        if component.is_none() && matches!(focus, Focus::Stage | Focus::Editor) && (self.awaiting_input() || self.awaiting_workbook()) {
            if bare_alt && (self.awaiting_workbook() || self.answers_alt(&context.view)) {
                inner.alt_tap.set(true);
                return true;
            }
            // Enter has handed the draft to the service. The editor can still have
            // focus, but the next keys belong to the worksheet. Resolve again on
            // replay so each command sees the selection left by the preceding key.
            let ready = Context { mode: InputMode::Ready, ..context.clone() };
            let resolution = inner.keymap.borrow().resolve(input, &ready);
            if let Resolution::Command(command) = &resolution
                && inner.commands.borrow().handler(command, &ready).is_ok()
                && crate::system_clipboard::defer_paste(self, command)
            {
                // Capture the browser's paste event now. Queue its payload in run().
                return false;
            }
            // Where there is no workbook yet, a new one or a file can still be asked for.
            let opens = matches!(&resolution, Resolution::Command(command)
                if matches!(command.as_str(), crate::files::NEW | crate::files::OPEN) && self.awaiting_workbook());
            // A key like Ctrl+Enter has its command only once the keys before it have begun an entry.
            let named = !input.composing && matches!(input.key.as_str(), "Enter" | "Tab" | "Escape" | "Backspace" | "Delete" | "Insert" | "Home" | "End"
                | "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "F2" | "F4");
            if !opens && (named || matches!(resolution, Resolution::Command(_)) || input.text().is_some()) {
                // Alt with a key is no Alt alone.
                inner.alt_tap.set(false);
                inner.type_ahead.pending.borrow_mut().push_back(AfterEntry::Key(input.clone()));
                return true;
            }
        }
        let deck_keys = component.is_none() && matches!(focus, Focus::Stage | Focus::KeyTip);
        if bare_alt && deck_keys && matches!(context.mode, InputMode::Ready | InputMode::KeyTips) && self.answers_alt(&context.view)
        {
            self.inner().alt_tap.set(true);
            return true;
        }
        self.inner().alt_tap.set(false);
        if component.is_none() && focus == Focus::Stage && matches!(context.mode, InputMode::Ready | InputMode::Object)
            && let Some(key) = self.macro_key(input)
        {
            self.operate(Operation::PressMacroKey { key }, None);
            return true;
        }
        if deck_keys && context.mode == InputMode::Ready && self.menu_key(input) {
            return true;
        }
        if deck_keys && input.key == "F10" && !input.ctrl && !input.shift && !input.alt && !input.meta && !input.composing
            && matches!(context.mode, InputMode::Ready | InputMode::KeyTips)
            && untrack(|| self.document()).is_some_and(|document| document.manifest.chrome.ribbon.is_some())
        {
            self.toggle_key_tips();
            return true;
        }
        if component.is_some() && input.key == "Tab" && !input.ctrl && !input.alt && !input.meta {
            return false;
        }
        match focus {
            Focus::Field | Focus::ActionField if self.file_key(input, &context) => {}
            Focus::Field if !input.alt || input.alt_graph => return false,
            Focus::ActionField | Focus::Dialog if (!input.alt || input.alt_graph) && input.key != "Escape" => return false,
            Focus::Editor
                if context.mode.editing() && input.ctrl && !input.alt && !input.shift && !input.meta
                    && input.key.eq_ignore_ascii_case("z") && !self.peek(Client::can_unbake_formula_bar) =>
            {
                return false;
            }
            Focus::Editor
                if !input.alt
                    && (input.key == "Backspace"
                        || (input.key == "Delete" && !input.ctrl)
                        || ((input.ctrl || input.meta)
                            && (matches!(input.key.as_str(), "c" | "C" | "v" | "V" | "x" | "X")
                                || (!input.shift && input.key.eq_ignore_ascii_case("a"))))) =>
            {
                return false;
            }
            _ => {}
        }
        if deck_keys && self.tip_path.get_untracked().is_some()
            && !input.alt && !input.ctrl && !input.meta && !input.alt_graph && !input.composing
            && (input.key.len() == 1 || (focus == Focus::Stage && input.key == "Enter"))
        {
            self.choose_key_tip(&input.key);
            return true;
        }
        let resolution = self.inner().keymap.borrow().resolve(input, &context);
        match resolution {
            Resolution::Command(command) => {
                // Ctrl+V on the worksheet: the browser's paste event brings the system clipboard's
                // text, with no permission asked, when the key is left to it (dc-drsgm).
                if focus == Focus::Stage && component.is_none()
                    && self.inner().commands.borrow().handler(&command, &context).is_ok()
                    && crate::system_clipboard::defer_paste(self, &command)
                {
                    return false;
                }
                let _ = self.run(&Invocation::of(command));
                true
            }
            Resolution::Text | Resolution::Unbound => {
                let typed = (component.is_none() && focus == Focus::Stage
                    && matches!(context.mode, InputMode::Ready | InputMode::Enter)
                    && !self.passive(&context))
                    .then(|| input.text())
                    .flatten()
                    .zip(self.peek(Client::active));
                let Some((text, at)) = typed else { return false; };
                if context.mode == InputMode::Ready {
                    if text == " " && crate::checkboxes::ticked(self, at).is_some() {
                        let _ = self.command(crate::checkboxes::TOGGLE);
                        return true;
                    }
                    self.begin_edit(at, Some(text.to_owned()));
                    return true;
                }
                // A second key can arrive while the grid still has focus and the cell editor is mounting.
                let Some(mut draft) = self.peek(|client| client.edit()
                    .filter(|draft| draft.at == at && draft.surface == EditSurface::Cell)
                    .map(|draft| draft.text.clone())) else { return false; };
                draft.push_str(text);
                self.edit_text(draft);
                true
            }
        }
    }

    /// Whether `input` opens, saves, prints or closes the workbook's file. No text field has a use of its own for these.
    fn file_key(self, input: &KeyInput, context: &Context) -> bool {
        use crate::files::{CLOSE, NEW, OPEN, SAVE, SAVE_AS};
        // Each view prints with a command of its own.
        let prints = (input.ctrl || input.meta) && !input.alt && !input.shift && input.key.eq_ignore_ascii_case("p");
        matches!(self.inner().keymap.borrow().resolve(input, context), Resolution::Command(command)
            if prints || [NEW, OPEN, SAVE, SAVE_AS, CLOSE].contains(&command.as_str()))
    }

    /// Text that reaches the worksheet without a key press of its own: an IME's composed text,
    /// dictation, the emoji panel, a drop of text. As a typed character does, it starts an entry
    /// in Ready mode and continues the cell's draft in Enter mode; after Enter it waits in the
    /// type-ahead queue with the keys. `true` when the session took it.
    pub fn type_on_stage(self, text: &str) -> bool {
        // Some browsers send the letter of an Alt chord that did nothing as text too.
        let chord = self.inner().alt_letter.borrow().as_ref().is_some_and(|letter| letter.eq_ignore_ascii_case(text));
        if text.is_empty() || chord {
            return false;
        }
        if self.awaiting_input() || self.awaiting_workbook() || self.editor_opens() {
            let text = text.to_owned();
            self.inner().type_ahead.pending.borrow_mut().push_back(AfterEntry::Action(Box::new(move || {
                self.type_on_stage(&text);
            })));
            return true;
        }
        let context = self.context();
        if self.passive(&context) {
            return false;
        }
        let Some(at) = self.peek(Client::active) else { return false };
        match context.mode {
            InputMode::Ready => {
                self.begin_edit(at, Some(text.to_owned()));
                true
            }
            InputMode::Enter | InputMode::Edit | InputMode::Point => {
                if let Some(editor) = self.editor_on_page() {
                    crate::page_key::insert(&editor, text);
                    return true;
                }
                let Some(mut draft) = self.peek(|client| client.edit()
                    .filter(|draft| draft.at == at && draft.surface == EditSurface::Cell)
                    .map(|draft| draft.text.clone())) else { return false };
                draft.push_str(text);
                self.edit_text(draft);
                true
            }
            _ => false,
        }
    }

    /// A view that takes no typed entry: one that says so, or a document that places no worksheet.
    fn passive(self, context: &Context) -> bool {
        let inner = self.inner();
        inner.passive_views.borrow().contains(&context.view)
            || context.view.0.starts_with("custom.") && !context.blocks.iter().any(|block| block == "grid")
    }

    pub(crate) fn disable_stage_entry(self, view: ViewId) {
        self.inner().passive_views.borrow_mut().push(view);
    }

    /// The keys a command answers to now, for a button's hint and the search list.
    pub fn chords_for(self, command: &CommandId) -> Vec<Chord> {
        self.skin.track();
        self.inner()
            .keymap
            .borrow()
            .chords_for(command, &self.context())
    }

    /// The commands that can run now and match `text`.
    pub fn search(self, text: &str) -> Vec<CommandSpec> {
        self.inner()
            .commands
            .borrow()
            .search(text, &self.context())
            .into_iter()
            .filter(|spec| !self.inner().withheld.borrow().contains_key(spec.id.as_str()))
            .cloned()
            .collect()
    }
}

/// A watch that follows a changing query. See [`Session::following`].
pub struct Following<Q: Query> {
    session: Session,
    held: StoredValue<Option<(Q, Watch<Q>)>, LocalStorage>,
    budget: Budget,
}

impl<Q: Query> Clone for Following<Q> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Q: Query> Copy for Following<Q> {}

impl<Q: Query> Following<Q> {
    /// The answer to `query`, re-aiming the watch when the query is not the one held. `None`
    /// drops the watch.
    pub fn at(&self, query: Option<Q>) -> Live<Answer<Q::Answer>> {
        let held = self.held.get_value();
        if held.as_ref().map(|(held, _)| held) != query.as_ref() {
            if let Some((_, watch)) = held {
                self.session.unwatch(watch);
            }
            self.held.set_value(query.map(|query| {
                let watch = self.session.watch_with_budget(query.clone(), self.budget);
                (query, watch)
            }));
        }
        match self.held.get_value() {
            Some((_, watch)) => self.session.read(watch),
            None => Live::Idle,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Default)]
    struct ViewLocalSignal(RwSignal<u32>);

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn session_local_survives_view_owner_cleanup() {
        let root = Owner::new();
        let session = root.with(|| Session::new(ViewId("classic".into()), |_| {}));
        let first_mount = root.with(Owner::new);
        let state = first_mount.with(|| session.local::<ViewLocalSignal>());
        state.0.set(1);
        first_mount.cleanup();
        drop(first_mount);

        let remount = root.with(Owner::new);
        let again = remount.with(|| session.local::<ViewLocalSignal>());
        again.0.set(2);
        assert_eq!(again.0.get_untracked(), 2);
        remount.cleanup();
        root.cleanup();
    }
}

/// A key press of the page, with no DOM type. On a Mac Cmd is what Ctrl is elsewhere (docs/plan/MAC_PLAN.md, step 5).
pub fn key_input(event: &leptos::ev::KeyboardEvent) -> KeyInput {
    let input = KeyInput {
        key: event.key(),
        ctrl: event.ctrl_key(),
        alt: event.alt_key(),
        shift: event.shift_key(),
        meta: event.meta_key(),
        alt_graph: event.get_modifier_state("AltGraph"),
        composing: event.is_composing(),
    };
    if crate::mac::on_mac() { crate::mac::keys(input) } else { input }
}
