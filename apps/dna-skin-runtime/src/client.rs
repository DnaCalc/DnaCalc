//! The page's end of the workbook wire, with no carrier and no toolkit.
//!
//! One [`Client`] owns everything the page knows about the workbook session: the requests in
//! flight, the tile fragments of the frame being received, the frame store, the typed watches, the
//! one edit draft and the one commit in progress. A carrier hands it packets ([`Client::deliver`])
//! and sends what it queues ([`Client::take_outbox`]). The shell and every view work through it, so
//! a second view needs no new state in the shell and a second carrier needs no new logic.
//!
//! It is plain data and methods. `deliver` and every command return a [`Changes`] saying what
//! moved, so a toolkit binding (dna-kit's `Session`) can update exactly those signals.

use crate::commands::InputMode;
use crate::journal::Draft;
use crate::workbook::FrameStore;
use crate::workbook_tiles::{Finished, TileFrames};
use crate::Live;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::{self, Query};
use calc_skin::{
    Agreement, Answer, Batch, Budget, Capabilities, CellFormatting, Change, CopyMarkArea, DebugFacts, EditReceipt, Envelope, FormulaOperation, FormulaQuery,
    GrantedFile,
    Capability, Offer, SurfaceAnswer, SurfaceEnd, SurfaceFault, SurfaceId, SurfaceInput, SurfaceMessage, SurfaceRequest,
    Event, FormulaReply, Frame, LookOffer, Message, ModelChange, Operation, Packet, Preview, PreviewDepth, Refusal,
    RawValue, Revision, Selection, SourceRef, Stamp, Target, ViewRequest, WatchId, WorkbookId, WorkbookQuery, WorkbookReply,
    WorkbookRequest, WrittenCopy,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::marker::PhantomData;
use std::rc::Rc;

/// The budget of an ordinary page request.
pub const PAGE_BUDGET: Budget = Budget {
    cells: 4096,
    nodes: 4096,
    edges: 4096,
    bytes: 4 * 1024 * 1024,
    millis: 100,
};

/// The budget of a request whose answer holds drawn charts. Drawing takes a slow or busy computer longer than
/// [`PAGE_BUDGET`] allows, and a refused answer is not asked for again, so the charts would stay away. The objects of a
/// worksheet are one answer, so a hundred sparklines over a year of weeks must fit as well.
pub const DRAWING_BUDGET: Budget = Budget { cells: 1 << 20, nodes: 65_536, edges: 65_536, bytes: 32 * 1024 * 1024, millis: 5_000 };

/// The budget of a list of what a whole column or field holds, which a person opened and waits for.
pub const LIST_BUDGET: Budget = Budget { cells: 1 << 21, nodes: 1 << 21, edges: 65_536, bytes: 64 * 1024 * 1024, millis: 30_000 };

/// A watch the page holds, valid from the call that made it. The host's identity for it arrives
/// later and never leaves the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WatchKey(u64);

#[derive(Debug)]
pub struct Watch<Q> {
    key: WatchKey,
    query: PhantomData<fn() -> Q>,
}

impl<Q> Clone for Watch<Q> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Q> Copy for Watch<Q> {}

impl<Q> Watch<Q> {
    pub fn key(&self) -> WatchKey {
        self.key
    }
}

/// The surface where the current worksheet draft is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditSurface {
    Cell,
    FormulaBar,
}

/// The one text draft. A view switch does not end it and nothing commits it implicitly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditSession {
    pub at: Key,
    pub text: String,
    /// `Enter` when typing replaced the cell, `Edit` when the existing entry was opened.
    pub mode: InputMode,
    pub surface: EditSurface,
    /// The UTF-16 caret offset when a pointer opened the draft over its text.
    pub initial_caret: Option<u32>,
    /// Recovered drafts are available to worksheet editors after the workbook reopens.
    pub recovered: bool,
    /// Whether typed characters replace the next character in this open edit.
    pub overtype: bool,
    workbook: WorkbookId,
    base: Revision,
    original: String,
    grouped: Vec<Sheet>,
    copied_value: Option<RawValue>,
    evaluated: Option<DraftEvaluation>,
    wrap_on_commit: bool,
    /// Whether the draft began by typing over the cell, so that a percent cell adds its percent sign.
    pub over: bool,
    /// The mode Point returns to when the person types again: Enter, or Edit after F2.
    point_from: InputMode,
    /// Whether the person has changed the text since the draft was opened.
    typed: bool,
}

impl EditSession {
    /// Notes that the text is the person's now: [`Changes::typed`] for the first time.
    fn type_in(&mut self) -> bool {
        !std::mem::replace(&mut self.typed, true)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DraftEvaluation {
    before: String,
    after: String,
    selection: (usize, usize),
}

#[derive(Clone, Copy)]
enum DraftTarget {
    Cell,
    Selection,
    LegacyArray,
}

/// Where a change stands between the person's intent and the workbook.
#[derive(Clone, Debug, PartialEq)]
pub enum Seam {
    Idle,
    /// Waiting for the host to confirm the selection the change was made against.
    Queued,
    Previewing,
    /// The preview was requested for review or carries warnings: the person applies or cancels.
    Review(Preview),
    Committing,
}

/// What a call changed. Empty when nothing a binding shows moved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub watches: BTreeSet<WatchKey>,
    pub stamp: bool,
    pub selection: bool,
    pub edit: bool,
    pub navigation_flags: bool,
    pub committed: Option<Stamp>,
    pub seam: bool,
    pub notice: bool,
    pub look: bool,
    /// `Application.StatusBar` was told: [`Client::application_status`] is what it is now.
    pub status: bool,
    /// The marked copy was told: [`Client::copy_mark`] is what is marked now. It counts even when nothing was marked
    /// before, because it also ends a mark this page made.
    pub copy_mark: bool,
    /// The person typed the first of an entry. It ends a copy or cut, also when Esc follows (Excel 16.0.20729, 1 January 2027).
    pub typed: bool,
    /// A host surface opened, changed or ended ([`Client::take_surface_messages`]), or the debug facts moved.
    pub surfaces: bool,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Adds what `other` changed to this.
    pub fn merge(&mut self, other: Self) {
        self.watches.extend(other.watches);
        self.stamp |= other.stamp;
        self.selection |= other.selection;
        self.edit |= other.edit;
        self.navigation_flags |= other.navigation_flags;
        self.committed = other.committed.or(self.committed);
        self.seam |= other.seam;
        self.notice |= other.notice;
        self.look |= other.look;
        self.status |= other.status;
        self.copy_mark |= other.copy_mark;
        self.typed |= other.typed;
        self.surfaces |= other.surfaces;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Submission {
    Draft,
    Direct,
    ExternalPaste(Area),
    Review,
    ReviewWithEffects(Budget),
}

type OperationCompletion = Box<dyn FnOnce(Result<Stamp, Refusal>)>;
type PaneContentCompletion = Box<dyn FnOnce(Result<(calc_skin::PaneContent, Vec<u8>), Refusal>)>;
type SaveCopyCompletion = Box<dyn FnOnce(Result<(String, Vec<u8>), Refusal>)>;

/// What happens with a file that needs a password to open.
type LockedFile = Box<dyn FnOnce(String, Vec<u8>)>;

enum Pending {
    Quiet,
    /// `locked` gets the file back when it needs a password to open.
    /// `shown` is the workbook on show when the person opened it.
    Open { name: String, bytes: Vec<u8>, locked: LockedFile, shown: Option<WorkbookId> },
    SaveCopy(SaveCopyCompletion),
    PaneContent(PaneContentCompletion),
    Watch(WatchKey),
    Select { client_seq: u64 },
    Preview,
    Commit { edit: bool },
    Run { notice: Option<String>, operation: Operation, complete: Option<OperationCompletion> },
    /// An address; the answer is gone to as this target.
    Resolve(fn(SourceRef) -> Target),
    Navigate,
    Complete(Box<dyn FnOnce(Result<WorkbookReply, Refusal>)>),
    /// An answer or input for a surface. `ends` says the surface is over once the host takes it.
    Surface { id: SurfaceId, ends: bool, complete: Box<dyn FnOnce(Result<(), Refusal>)> },
}

struct Slot {
    id: Option<WatchId>,
    /// What the watch asked for, to ask again of a host the client reconnects to.
    query: WorkbookQuery,
    budget: Budget,
    /// Why the host does not follow it.
    refused: Option<Refusal>,
}

/// Where the client is in settling the contract with its host (UI_PLAN U0.01).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Link {
    /// Nothing has been sent on this connection.
    #[default]
    Unsent,
    /// The Hello with this request number awaits its Welcome. Other requests wait behind it.
    Greeting(u64),
    Agreed(Agreement),
    /// The host refused the Hello, or does not know one. Nothing more is sent.
    Refused(Refusal),
}

/// A change the workbook accepted, for the crash-recovery journal.
#[derive(Clone, Debug, PartialEq)]
pub enum Accepted {
    Opened { name: String, bytes: Vec<u8>, at: Stamp },
    Committed(Batch, Stamp),
    Ran(Operation, Stamp),
}

#[derive(Default)]
struct NavigationFlags {
    extend: bool,
    add: bool,
    end: bool,
    scroll_lock: bool,
}

#[derive(Default)]
pub struct Client {
    /// What this client speaks: this build's version and features unless a test says otherwise.
    offer: Offer,
    link: Link,
    /// Requests made before the Welcome, in order.
    waiting: VecDeque<Packet>,
    /// What requests that could not be sent changed, until the binding asks ([`Client::settle`]).
    unsettled: Changes,
    capabilities: Option<Capabilities>,
    written_file: Option<Rc<dyn Fn(String, Vec<u8>)>>,
    /// The host runtime the last Welcome named, and the window the connection shows.
    incarnation: Option<u64>,
    window: Option<u32>,
    /// The host surfaces open on this view, as last sent, and the messages a presenter has yet to take. They
    /// are apart from the edit barrier: a prompt arrives and is answered while a commit is in flight.
    surfaces: BTreeMap<SurfaceId, SurfaceRequest>,
    surface_inbox: Vec<SurfaceMessage>,
    /// What the host posted to the pages in open panes, until each takes its own.
    pane_posts: BTreeMap<SurfaceId, Vec<String>>,
    /// Surfaces whose one answer is on its way: a second is not sent.
    answering: BTreeSet<SurfaceId>,
    debug: DebugFacts,
    next_request: u64,
    scroll_seq: u64,
    reported_scroll: Option<(Option<WorkbookId>, Sheet, u32, u32)>,
    next_watch: u64,
    next_batch: u64,
    pending: BTreeMap<u64, Pending>,
    /// The host was asked to go somewhere and its frame with the new selection isn't here yet.
    landing: bool,
    outbox: VecDeque<Packet>,
    tiles: TileFrames,
    store: FrameStore,
    slots: BTreeMap<WatchKey, Slot>,
    /// Watches dropped before the host named them: unwatched the moment it does.
    orphans: BTreeSet<WatchKey>,
    edit: Option<EditSession>,
    navigation: NavigationFlags,
    held: BTreeMap<Key, EditSession>,
    /// The held drafts of the open workbooks that are not on show.
    held_beside: BTreeMap<WorkbookId, BTreeMap<Key, EditSession>>,
    seam: Option<(Seam, Batch, Submission)>,
    queued_group: Vec<Sheet>,
    notice: String,
    last_refusal: Option<Refusal>,
    look_offer: Option<LookOffer>,
    application_status: Option<String>,
    copy_mark: Option<CopyMarkArea>,
    written_copy: Option<WrittenCopy>,
    macro_views: Vec<ViewRequest>,
    completions: Vec<Box<dyn FnOnce()>>,
    accepted: Vec<Accepted>,
}

impl Client {
    /// The packets to send, in order. The carrier calls this after every call into the client.
    pub fn take_outbox(&mut self) -> Vec<Packet> {
        self.outbox.drain(..).collect()
    }

    pub fn ask_formula(&mut self, query: FormulaQuery, complete: FormulaReply) {
        self.formula_request(WorkbookRequest::FormulaQuery(query), complete);
    }

    pub fn operate_formula(&mut self, operation: FormulaOperation, complete: FormulaReply) {
        self.formula_request(WorkbookRequest::FormulaOperation(operation), complete);
    }

    fn formula_request(&mut self, request: WorkbookRequest, complete: FormulaReply) {
        self.complete(request, move |result| {
            complete(result.and_then(|reply| match reply {
                WorkbookReply::Formula(answer) => Ok(answer),
                _ => Err(Refusal::Transport("Expected a formula reply".into())),
            }));
        });
    }

    pub fn preview_proposal(
        &mut self, proposal: calc_skin::ProposalId, units: Vec<calc_skin::UnitId>, depth: PreviewDepth,
        complete: impl FnOnce(Result<Preview, Refusal>) + 'static,
    ) {
        self.preview_request(WorkbookRequest::PreviewProposal { proposal, units, depth }, complete);
    }

    pub fn preview_batch(
        &mut self, batch: Batch, depth: PreviewDepth,
        complete: impl FnOnce(Result<Preview, Refusal>) + 'static,
    ) {
        self.preview_request(WorkbookRequest::Preview { batch, depth }, complete);
    }

    fn preview_request(
        &mut self, request: WorkbookRequest,
        complete: impl FnOnce(Result<Preview, Refusal>) + 'static,
    ) {
        self.complete(request, move |result| {
            complete(result.and_then(|reply| match reply {
                WorkbookReply::Preview(preview) => Ok(preview),
                _ => Err(Refusal::Transport("Expected a workbook preview".into())),
            }));
        });
    }

    pub fn decide_proposal(
        &mut self, proposal: calc_skin::ProposalId, accept: Vec<calc_skin::UnitId>, reject: Vec<calc_skin::UnitId>,
        complete: impl FnOnce(Result<Stamp, Refusal>) + 'static,
    ) {
        self.complete(WorkbookRequest::Run(Operation::Decide { proposal, accept, reject }), move |result| {
            complete(result.and_then(|reply| match reply {
                WorkbookReply::Stamp(stamp) => Ok(stamp),
                _ => Err(Refusal::Transport("Expected a proposal decision receipt".into())),
            }));
        });
    }

    pub fn review_macro(
        &mut self, procedure: Option<String>,
        complete: impl FnOnce(Result<calc_skin::MacroReview, Refusal>) + 'static,
    ) {
        self.complete(WorkbookRequest::ReviewMacro { procedure }, move |result| {
            complete(result.and_then(|reply| match reply {
                WorkbookReply::MacroReview(review) => Ok(review),
                _ => Err(Refusal::Transport("Expected a macro review".into())),
            }));
        });
    }

    pub fn set_macro_security(
        &mut self, mode: calc_skin::MacroSecurity,
        complete: impl FnOnce(Result<Stamp, Refusal>) + 'static,
    ) {
        self.complete(WorkbookRequest::Run(Operation::SetMacroSecurity(mode)), move |result| {
            complete(result.and_then(|reply| match reply {
                WorkbookReply::Stamp(stamp) => Ok(stamp),
                _ => Err(Refusal::Transport("Expected a macro policy receipt".into())),
            }));
        });
    }

    pub fn run_macro(
        &mut self, approval: u64,
        complete: impl FnOnce(Result<calc_skin::MacroRun, Refusal>) + 'static,
    ) {
        self.complete(WorkbookRequest::Run(Operation::RunMacro { approval }), move |result| {
            complete(result.and_then(|reply| match reply {
                WorkbookReply::MacroRun(run) => Ok(run),
                _ => Err(Refusal::Transport("Expected a macro run receipt".into())),
            }));
        });
    }

    /// Asks the host to read a person's Excel settings file (`Excel.officeUI`, or an exported `.exportedUI`).
    /// The host keeps the file; the answer is what it says about tabs, groups, controls and the toolbar.
    pub fn read_customization(
        &mut self, format: calc_skin::CustomizationFormat, bytes: Vec<u8>,
        complete: impl FnOnce(Result<calc_skin::UiCustomization, Refusal>) + 'static,
    ) {
        self.send(WorkbookRequest::ReadCustomization { format }, Some(bytes), Pending::Complete(Box::new(move |result| {
            complete(result.and_then(|reply| match reply {
                WorkbookReply::Customization(file) => Ok(file),
                _ => Err(Refusal::Transport("Expected what the settings file says".into())),
            }));
        })));
    }

    /// Changes the settings file the host keeps, the one of revision `base`, and gets it back with its name.
    pub fn write_customization(
        &mut self, base: String, edits: Vec<calc_skin::UiEdit>, format: calc_skin::CustomizationFormat,
        complete: impl FnOnce(Result<(String, Vec<u8>), Refusal>) + 'static,
    ) {
        self.send(WorkbookRequest::WriteCustomization { base, edits, format }, None, Pending::SaveCopy(Box::new(complete)));
    }

    /// Gives the program an add-in's file to list and load. How the loading goes is on the watched list.
    pub fn offer_addin(
        &mut self, name: String, bytes: Vec<u8>, complete: impl FnOnce(Result<(), Refusal>) + 'static,
    ) {
        self.send(WorkbookRequest::OfferAddin { name }, Some(bytes), Pending::Complete(Box::new(move |result| {
            complete(result.map(drop));
        })));
    }

    fn complete(&mut self, request: WorkbookRequest, callback: impl FnOnce(Result<WorkbookReply, Refusal>) + 'static) {
        self.send(request, None, Pending::Complete(Box::new(callback)));
    }

    /// Invoke completions after releasing the client borrow so a callback can send another request.
    pub fn take_completions(&mut self) -> Vec<Box<dyn FnOnce()>> {
        std::mem::take(&mut self.completions)
    }

    /// Tells the macros and add-ins of a click ([`WorkbookRequest::TellClick`]). `complete` learns whether the page goes on
    /// with it, which it also does when the workbook can't tell anyone now.
    pub fn tell_click(&mut self, areas: Vec<Area>, right: bool, complete: impl FnOnce(bool) + 'static) {
        let Some(stamp) = self.stamp() else {
            self.completions.push(Box::new(move || complete(true)));
            return;
        };
        let request = WorkbookRequest::TellClick { workbook: stamp.workbook, areas, right };
        self.complete(request, move |reply| complete(!matches!(reply, Ok(WorkbookReply::Clicked { goes_on: false }))));
    }

    /// Tells the workbook that the mouse button went down on what it selects, or is up again ([`WorkbookRequest::Press`]).
    pub fn press(&mut self, down: bool) {
        self.send(WorkbookRequest::Press { down }, None, Pending::Quiet);
    }

    /// Tells the macros and add-ins that the link of the cell `at` was followed ([`WorkbookRequest::TellLinkFollowed`]).
    pub fn tell_link_followed(&mut self, at: Key) {
        if let Some(stamp) = self.stamp() {
            self.complete(WorkbookRequest::TellLinkFollowed { workbook: stamp.workbook, at }, |_| {});
        }
    }

    /// Asks once and gives the typed answer to `complete`. A dialog's OK uses this where its
    /// outcome is read from the workbook, as Go To Special's is.
    pub fn ask_once<Q: Query>(&mut self, query: Q, complete: impl FnOnce(Result<Answer<Q::Answer>, Refusal>) + 'static) {
        self.ask_once_with_budget(query, PAGE_BUDGET, complete);
    }

    /// As [`Client::ask_once`], for an answer the user waits for that a page's budget may not cover.
    pub fn ask_once_with_budget<Q: Query>(
        &mut self,
        query: Q,
        budget: Budget,
        complete: impl FnOnce(Result<Answer<Q::Answer>, Refusal>) + 'static,
    ) {
        let request = WorkbookRequest::Ask { query: query.request(), budget };
        self.complete(request, move |reply| {
            complete(reply.and_then(|reply| match reply {
                WorkbookReply::Answer(answer) => Q::decode(answer),
                _ => Err(Refusal::Transport("Unexpected workbook reply".into())),
            }))
        });
    }

    /// What the workbook accepted since the last call, in order.
    pub fn take_accepted(&mut self) -> Vec<Accepted> {
        std::mem::take(&mut self.accepted)
    }

    /// The text typed and not committed: the active draft and the held ones.
    pub fn drafts(&self) -> Vec<Draft> {
        self.held
            .values()
            .chain(self.edit.as_ref())
            .filter(|draft| draft.copied_value.is_some()
                || draft.text != draft.original || (draft.wrap_on_commit && draft.text.contains('\n')))
            .map(|draft| Draft {
                at: draft.at,
                text: draft.text.clone(),
                wrap_on_commit: draft.wrap_on_commit,
                over: draft.over,
                copied_value: draft.copied_value.clone(),
            })
            .collect()
    }

    /// Sends a recorded step again for a recovery. It keeps its command identity, so a
    /// workbook that already holds it answers without applying it twice, and it is not
    /// recorded as a new change.
    pub fn replay(
        &mut self,
        step: crate::journal::Step,
        complete: impl FnOnce(Result<Stamp, Refusal>) + 'static,
    ) {
        let request = match step {
            crate::journal::Step::Commit(mut batch) => {
                // The person accepted the deletion when it was first made.
                confirm_deletion(&mut batch);
                if let Ok(serial) = batch.id.parse::<u64>() {
                    self.next_batch = self.next_batch.max(serial);
                }
                WorkbookRequest::Commit(batch)
            }
            crate::journal::Step::Run(operation) => WorkbookRequest::Run(operation),
            crate::journal::Step::Unreplayable { what } => {
                self.completions.push(Box::new(move || {
                    complete(Err(Refusal::Invalid { reason: format!("{what} cannot be replayed") }))
                }));
                return;
            }
        };
        self.complete(request, move |reply| {
            complete(reply.and_then(|reply| match reply {
                WorkbookReply::Stamp(stamp) | WorkbookReply::Receipt(EditReceipt { stamp, .. }) => Ok(stamp),
                _ => Err(Refusal::Transport("Unexpected workbook reply".into())),
            }))
        });
    }

    /// Opens the workbook a recovery replays onto. The journal it came from stays.
    pub fn reopen(&mut self, name: String, bytes: Vec<u8>, complete: impl FnOnce(Result<Stamp, Refusal>) + 'static) {
        self.edit = None;
        self.seam = None;
        self.send(
            WorkbookRequest::Open { name },
            Some(bytes),
            Pending::Complete(Box::new(move |reply| {
                complete(reply.and_then(|reply| match reply {
                    WorkbookReply::Stamp(stamp) => Ok(stamp),
                    _ => Err(Refusal::Transport("Unexpected workbook reply".into())),
                }))
            })),
        );
    }

    /// Whether a workbook opens beside the others that are open. Else it takes the place of the one on show.
    pub fn opens_beside(&self) -> bool {
        self.capabilities.as_ref().is_some_and(|can| can.supported.contains(&Capability::WorkbooksBeside))
    }

    /// Puts recovered text back as held drafts of the workbook of `stamp`. Nothing is applied: each waits to be resumed.
    pub fn restore_drafts(&mut self, stamp: Stamp, drafts: Vec<Draft>) -> Changes {
        let shown = self.stamp().is_none_or(|now| now.workbook == stamp.workbook);
        for Draft { at, text, wrap_on_commit, over, copied_value } in drafts {
            let held = if shown { &mut self.held } else { self.held_beside.entry(stamp.workbook).or_default() };
            held.insert(at, EditSession {
                at,
                text,
                mode: InputMode::Edit,
                surface: EditSurface::Cell,
                initial_caret: None,
                recovered: true,
                overtype: false,
                workbook: stamp.workbook,
                base: stamp.model,
                original: String::new(),
                grouped: Vec::new(),
                copied_value,
                evaluated: None,
                wrap_on_commit,
                over,
                point_from: InputMode::Edit,
                typed: false,
            });
        }
        Changes { edit: true, ..Changes::default() }
    }

    pub fn take_macro_views(&mut self) -> Vec<ViewRequest> {
        if self.edit.is_some() || !matches!(self.seam(), Seam::Idle) {
            Vec::new()
        } else {
            std::mem::take(&mut self.macro_views)
        }
    }

    pub fn stamp(&self) -> Option<Stamp> {
        self.store.stamp()
    }

    /// The selection to show: the optimistic one while the host has not answered.
    pub fn selection(&self) -> Option<&Selection> {
        self.store.selection()
    }

    pub fn active(&self) -> Option<Key> {
        self.selection().and_then(|selection| selection.active)
    }

    pub fn edit(&self) -> Option<&EditSession> {
        self.edit.as_ref()
    }

    pub fn held_edit(&self, at: Key) -> Option<&EditSession> {
        self.held.get(&at)
    }

    pub fn held_edits(&self) -> usize {
        self.held.len()
    }

    pub fn revert_held(&mut self, at: Key) -> Changes {
        Changes {
            edit: self.held.remove(&at).is_some(),
            ..Changes::default()
        }
    }

    pub fn seam(&self) -> &Seam {
        self.seam.as_ref().map_or(&Seam::Idle, |(seam, ..)| seam)
    }

    pub fn mode(&self) -> InputMode {
        if let Some(edit) = &self.edit {
            return edit.mode;
        }
        if self.selection().is_some_and(|selection| selection.target.object_names().is_some()) {
            InputMode::Object
        } else {
            InputMode::Ready
        }
    }

    /// Whether plain navigation extends the current selection.
    pub fn extending_selection(&self) -> bool {
        self.navigation.extend
    }

    /// F8 switches between extending and moving the worksheet selection.
    pub fn toggle_extend_selection(&mut self) -> Changes {
        if self.stamp().is_none() {
            return Changes::default();
        }
        self.navigation.extend = !self.navigation.extend;
        if self.navigation.extend {
            self.navigation.add = false;
        }
        Changes { navigation_flags: true, ..Changes::default() }
    }

    pub fn adding_selection(&self) -> bool {
        self.navigation.add
    }

    /// Shift+F8 switches between adding an area and the ordinary worksheet selection.
    pub fn toggle_add_selection(&mut self) -> Changes {
        if self.stamp().is_none() {
            return Changes::default();
        }
        self.navigation.add = !self.navigation.add;
        if self.navigation.add {
            self.navigation.extend = false;
        }
        Changes { navigation_flags: true, ..Changes::default() }
    }

    /// Whether the next worksheet arrow jumps to the edge of a data run.
    pub fn end_mode(&self) -> bool {
        self.navigation.end
    }

    pub fn toggle_end_mode(&mut self) -> Changes {
        if self.stamp().is_none() {
            return Changes::default();
        }
        self.navigation.end = !self.navigation.end;
        Changes { navigation_flags: true, ..Changes::default() }
    }

    pub fn consume_end_mode(&mut self) -> Changes {
        Changes {
            navigation_flags: std::mem::take(&mut self.navigation.end),
            ..Changes::default()
        }
    }

    pub fn scroll_lock(&self) -> bool {
        self.navigation.scroll_lock
    }

    pub fn toggle_scroll_lock(&mut self) -> Changes {
        if self.stamp().is_none() {
            return Changes::default();
        }
        self.navigation.scroll_lock = !self.navigation.scroll_lock;
        Changes { navigation_flags: true, ..Changes::default() }
    }

    /// Releases the selection flags. Scroll Lock persists when a selection, view or workbook changes.
    pub fn reset_navigation_flags(&mut self) -> Changes {
        let scroll_lock = self.navigation.scroll_lock;
        let NavigationFlags { extend, add, end, .. } = std::mem::replace(
            &mut self.navigation,
            NavigationFlags { scroll_lock, ..NavigationFlags::default() },
        );
        Changes {
            navigation_flags: extend || add || end,
            ..Changes::default()
        }
    }

    /// The Strip's message: the last refusal or the last undo notice. Empty when there is none.
    pub fn notice(&self) -> &str {
        &self.notice
    }

    pub fn look_offer(&self) -> Option<&LookOffer> {
        self.look_offer.as_ref()
    }

    /// `Application.StatusBar`: the text a macro, an add-in or a COM client set, or `None` for the default status.
    pub fn application_status(&self) -> Option<&str> {
        self.application_status.as_deref()
    }

    /// The marked copy or cut in this workbook, whoever made it.
    pub fn copy_mark(&self) -> Option<CopyMarkArea> {
        self.copy_mark
    }

    /// What a page of the application put on the system clipboard last, as far as this page heard.
    pub fn written_copy(&self) -> Option<&WrittenCopy> {
        self.written_copy.as_ref()
    }

    /// Tell the application's other pages what this one put on the system clipboard.
    pub fn wrote_copy(&mut self, written: WrittenCopy) {
        if let Some(stamp) = self.stamp() {
            self.mark(Operation::WroteCopy { workbook: stamp.workbook, written }, || {});
        }
    }

    /// Another program has the system clipboard: what a page wrote there is gone.
    pub fn forget_written_copy(&mut self) {
        self.written_copy = None;
    }

    /// Mark one rectangle as cut for macros and other faces. `complete` runs once the host holds the mark; a host
    /// that cannot hold it changes nothing on this page.
    pub fn cut_cells(&mut self, workbook: WorkbookId, copy: u64, from: Area, complete: impl FnOnce() + 'static) {
        self.mark(Operation::CutCells { workbook, copy, from }, complete);
    }

    /// End the marked copy or cut, whoever made it.
    pub fn clear_copy_mark(&mut self) {
        self.end_mark(false);
    }

    /// End the marked copy or cut, and leave nothing to paste.
    pub fn end_copy(&mut self) {
        self.end_mark(true);
    }

    fn end_mark(&mut self, all: bool) {
        if let Some(stamp) = self.stamp() {
            self.mark(Operation::ClearCopyMark { workbook: stamp.workbook, all }, || {});
        }
    }

    fn mark(&mut self, operation: Operation, complete: impl FnOnce() + 'static) {
        self.complete(WorkbookRequest::Run(operation), move |result| {
            if result.is_ok() {
                complete();
            }
        });
    }

    pub fn take_look_offer(&mut self) -> Option<LookOffer> {
        self.look_offer.take()
    }

    pub fn last_refusal(&self) -> Option<&Refusal> {
        self.last_refusal.as_ref()
    }

    fn busy(&self) -> bool {
        matches!(self.seam(), Seam::Previewing | Seam::Committing)
    }

    /// Queue a request. Before the Welcome it waits behind the Hello, which the first request sends. A request
    /// the host did not negotiate, or any request after a refused Hello, is answered here and never sent.
    fn send(&mut self, request: WorkbookRequest, bytes: Option<Vec<u8>>, pending: Pending) {
        if matches!(self.link, Link::Unsent) {
            self.next_request += 1;
            self.link = Link::Greeting(self.next_request);
            let Offer { major, minor, features } = self.offer.clone();
            self.outbox.push_back(Packet {
                envelope: Envelope::new(
                    self.next_request,
                    Message::WorkbookRequest(WorkbookRequest::Hello { major, minor, features }),
                ),
                bytes: None,
            });
        }
        self.next_request += 1;
        let packet = Packet {
            envelope: Envelope::new(self.next_request, Message::WorkbookRequest(request)),
            bytes,
        };
        let refused = match &self.link {
            Link::Agreed(agreed) => agreed.admits(&packet.envelope.message).err(),
            Link::Refused(reason) => Some(reason.clone()),
            Link::Unsent | Link::Greeting(_) => {
                self.pending.insert(self.next_request, pending);
                self.waiting.push_back(packet);
                return;
            }
        };
        match refused {
            None => {
                self.pending.insert(self.next_request, pending);
                self.outbox.push_back(packet);
            }
            Some(reason) => {
                let changes = self.reply(pending, Err(reason), None);
                self.unsettled.merge(changes);
            }
        }
    }

    /// What requests that were answered without being sent changed since the last call. A binding
    /// adds this to the changes of each call it makes.
    pub fn settle(&mut self) -> Changes {
        std::mem::take(&mut self.unsettled)
    }

    /// Speak `offer` in place of this build's version and features: how a test stands in for an older or a
    /// newer page. It applies to the next Hello.
    pub fn set_offer(&mut self, offer: Offer) {
        self.offer = offer;
    }

    pub fn link(&self) -> &Link {
        &self.link
    }

    /// What the two sides settled, once the host has said Welcome.
    pub fn agreement(&self) -> Option<&Agreement> {
        match &self.link {
            Link::Agreed(agreed) => Some(agreed),
            _ => None,
        }
    }

    /// What the connection can do: as the Welcome said, then as each workbook summary says.
    pub fn capabilities(&self) -> Option<&Capabilities> {
        self.capabilities.as_ref()
    }

    /// The host runtime the Welcome named.
    pub fn incarnation(&self) -> Option<u64> {
        self.incarnation
    }

    /// The workbook window the connection shows.
    pub fn window(&self) -> Option<u32> {
        self.window
    }

    // Host surfaces

    /// The surfaces open on this view, oldest first.
    pub fn surfaces(&self) -> impl Iterator<Item = &SurfaceRequest> {
        self.surfaces.values()
    }

    /// The modal surface the person must answer first, when one is open.
    pub fn top_modal_surface(&self) -> Option<&SurfaceRequest> {
        self.surfaces.values().rev().find(|surface| surface.modal)
    }

    /// What the host said about surfaces since the last call, in order: for the presenter.
    pub fn take_surface_messages(&mut self) -> Vec<SurfaceMessage> {
        std::mem::take(&mut self.surface_inbox)
    }

    /// Whether a debugger can attach and where a macro is stopped, as the host last published it.
    pub fn debug(&self) -> &DebugFacts {
        &self.debug
    }

    /// Send the one answer of surface `id`. It is sent once: a second answer, one for a surface that is not
    /// open and one that does not fit the surface are refused here and never sent.
    pub fn answer_surface(&mut self, id: SurfaceId, answer: SurfaceAnswer, complete: impl FnOnce(Result<(), Refusal>) + 'static) {
        let fault = match self.surfaces.get(&id) {
            None => Some(SurfaceFault::Unknown),
            Some(_) if self.answering.contains(&id) => Some(SurfaceFault::Unknown),
            Some(surface) if surface.body.persists(surface.modal) || !answer.fits(&surface.body) => Some(SurfaceFault::WrongType),
            Some(_) => None,
        };
        if let Some(why) = fault {
            self.completions.push(Box::new(move || complete(Err(Refusal::SurfaceRefused { id, why }))));
            return;
        }
        let SurfaceRequest { incarnation, revision, .. } = self.surfaces[&id];
        self.answering.insert(id);
        self.send(
            WorkbookRequest::AnswerSurface { id, incarnation, revision, answer },
            None,
            Pending::Surface { id, ends: true, complete: Box::new(complete) },
        );
    }

    /// Hand the host a file the person chose in the file prompt `id`: its content to read, or a name alone to save
    /// under. The answer to the prompt then names what the host granted.
    pub fn grant_file(
        &mut self,
        id: SurfaceId,
        name: String,
        content: Option<Vec<u8>>,
        complete: impl FnOnce(Result<GrantedFile, Refusal>) + 'static,
    ) {
        let Some(SurfaceRequest { incarnation, revision, .. }) = self.surfaces.get(&id).filter(|_| !self.answering.contains(&id)) else {
            self.completions.push(Box::new(move || complete(Err(Refusal::SurfaceRefused { id, why: SurfaceFault::Unknown }))));
            return;
        };
        let request = WorkbookRequest::GrantFile { id, incarnation: *incarnation, revision: *revision, name };
        self.send(request, content, Pending::Complete(Box::new(move |result| {
            complete(result.and_then(|reply| match reply {
                WorkbookReply::Granted(file) => Ok(file),
                _ => Err(Refusal::Transport("The host did not answer with a granted file".into())),
            }));
        })));
    }

    /// Ask for the files of the page the open pane `id` shows, and their content one after the other.
    pub fn pane_content(&mut self, id: SurfaceId, complete: impl FnOnce(Result<(calc_skin::PaneContent, Vec<u8>), Refusal>) + 'static) {
        let Some(SurfaceRequest { incarnation, .. }) = self.surfaces.get(&id) else {
            self.completions.push(Box::new(move || complete(Err(Refusal::SurfaceRefused { id, why: SurfaceFault::Unknown }))));
            return;
        };
        let request = WorkbookRequest::PaneContent { id, incarnation: *incarnation };
        self.send(request, None, Pending::PaneContent(Box::new(complete)));
    }

    /// What the host posted to the page in the pane `id` since the last call, in order.
    pub fn take_pane_posts(&mut self, id: SurfaceId) -> Vec<String> {
        self.pane_posts.remove(&id).unwrap_or_default()
    }

    /// Who takes the files a macro writes under a name this page granted.
    pub fn on_written_file(&mut self, take: impl Fn(String, Vec<u8>) + 'static) {
        self.written_file = Some(Rc::new(take));
    }

    /// Send what the person did on a surface that stays open.
    pub fn surface_input(&mut self, id: SurfaceId, input: SurfaceInput, complete: impl FnOnce(Result<(), Refusal>) + 'static) {
        let Some(surface) = self.surfaces.get(&id).filter(|surface| input.fits(&surface.body)) else {
            let why = if self.surfaces.contains_key(&id) { SurfaceFault::WrongType } else { SurfaceFault::Unknown };
            self.completions.push(Box::new(move || complete(Err(Refusal::SurfaceRefused { id, why }))));
            return;
        };
        let (incarnation, revision) = (surface.incarnation, surface.revision);
        let ends = matches!(input, SurfaceInput::Closed | SurfaceInput::Pane(calc_skin::PaneOutcome::Closed));
        self.send(
            WorkbookRequest::SurfaceInput { id, incarnation, revision, input },
            None,
            Pending::Surface { id, ends, complete: Box::new(complete) },
        );
    }

    fn surface_message(&mut self, message: SurfaceMessage) -> Changes {
        // Outside what was agreed nothing is shown, so nothing can be answered.
        if !self.agreement().is_some_and(|agreed| agreed.has(calc_skin::SURFACES)) {
            return Changes::default();
        }
        let known = |incarnation: u64| self.incarnation.is_none_or(|welcomed| welcomed == incarnation);
        match &message {
            SurfaceMessage::Open(request) => {
                if !known(request.incarnation) {
                    return Changes::default();
                }
                self.surfaces.insert(request.id, request.clone());
            }
            SurfaceMessage::Update { id, incarnation, revision, patch } => {
                let Some(surface) = self.surfaces.get_mut(id).filter(|surface| surface.incarnation == *incarnation) else {
                    return Changes::default();
                };
                if *revision <= surface.revision {
                    return Changes::default();
                }
                surface.revision = *revision;
                surface.body.apply(patch);
            }
            SurfaceMessage::Cancel { id, incarnation, .. } => {
                if !self.surfaces.get(id).is_some_and(|surface| surface.incarnation == *incarnation) {
                    return Changes::default();
                }
                self.surfaces.remove(id);
                self.answering.remove(id);
                self.pane_posts.remove(id);
            }
            SurfaceMessage::Posted { id, incarnation, text } => {
                if self.surfaces.get(id).is_some_and(|surface| surface.incarnation == *incarnation) {
                    self.pane_posts.entry(*id).or_default().push(text.clone());
                }
                return Changes { surfaces: true, ..Changes::default() };
            }
        }
        self.surface_inbox.push(message);
        Changes { surfaces: true, ..Changes::default() }
    }

    /// The connection is gone, and with it every surface it showed: a presenter is told each one ended.
    fn drop_surfaces(&mut self) -> Changes {
        self.pane_posts.clear();
        let dropped: Vec<SurfaceMessage> = std::mem::take(&mut self.surfaces)
            .into_values()
            .map(|surface| SurfaceMessage::Cancel {
                id: surface.id,
                incarnation: surface.incarnation,
                revision: surface.revision,
                reason: SurfaceEnd::Disconnected,
            })
            .collect();
        self.answering.clear();
        let changes = Changes { surfaces: !dropped.is_empty(), ..Changes::default() };
        self.surface_inbox.extend(dropped);
        changes
    }

    /// The carrier has a new connection in place of a lost one. Requests in flight are answered as lost, since
    /// their numbers mean nothing to the new connection. A new Hello goes first and every watch the page still
    /// holds is asked for again behind it.
    pub fn reconnect(&mut self) -> Changes {
        self.outbox.clear();
        self.waiting.clear();
        self.link = Link::Unsent;
        self.tiles = TileFrames::default();
        self.orphans.clear();
        // The host ends what waited on the lost client and sends what persists again after the Hello.
        let mut changes = self.drop_surfaces();
        for (_, pending) in std::mem::take(&mut self.pending) {
            if !matches!(pending, Pending::Quiet | Pending::Watch(_)) {
                changes.merge(self.reply(pending, Err(Refusal::Transport("The connection was lost.".into())), None));
            }
        }
        let watches: Vec<_> = self
            .slots
            .iter_mut()
            .map(|(key, slot)| {
                slot.refused = None;
                (*key, slot.id.take(), slot.query.clone(), slot.budget.clone())
            })
            .collect();
        for (key, id, query, budget) in watches {
            if let Some(id) = id {
                self.store.unwatch(id);
            }
            self.send(WorkbookRequest::Watch { query, budget }, None, Pending::Watch(key));
            changes.watches.insert(key);
        }
        changes
    }

    /// The host said Welcome to the Hello: keep what was settled and send what waited, in order.
    fn welcomed(
        &mut self,
        (major, minor, features): (u32, u32, Vec<String>),
        capabilities: Capabilities,
        incarnation: u64,
        window: u32,
    ) -> Changes {
        let agreed = match self.offer.agree(major, minor, &features) {
            Ok(agreed) => agreed,
            Err(reason) => return self.unwelcome(reason),
        };
        let mut changes = Changes::default();
        if self.incarnation.is_some_and(|known| known != incarnation) {
            // Another runtime: its stamps, selection and workbook are not the ones this client knew.
            self.store = FrameStore::default();
            changes.merge(self.reset_navigation_flags());
            changes.edit = self.edit.take().is_some() || !self.held.is_empty();
            self.held.clear();
            self.held_beside.clear();
            self.landing = false;
            changes.seam = self.seam.take().is_some();
            self.macro_views.clear();
            changes.status = self.application_status.take().is_some();
            changes.copy_mark = true;
            self.copy_mark = None;
            self.written_copy = None;
            changes.stamp = true;
            changes.selection = true;
        }
        self.capabilities = Some(capabilities);
        self.incarnation = Some(incarnation);
        self.window = Some(window);
        self.link = Link::Agreed(agreed.clone());
        for packet in std::mem::take(&mut self.waiting) {
            match agreed.admits(&packet.envelope.message) {
                Ok(()) => self.outbox.push_back(packet),
                Err(reason) => {
                    if let Some(pending) = self.pending.remove(&packet.envelope.request) {
                        changes.merge(self.reply(pending, Err(reason), None));
                    }
                }
            }
        }
        changes
    }

    /// The Hello was refused. Everything that waited behind it is answered with the reason.
    fn unwelcome(&mut self, reason: Refusal) -> Changes {
        self.link = Link::Refused(reason.clone());
        let mut changes = Changes::default();
        for packet in std::mem::take(&mut self.waiting) {
            if let Some(pending) = self.pending.remove(&packet.envelope.request) {
                changes.merge(self.reply(pending, Err(reason.clone()), None));
            }
        }
        changes.merge(self.refuse(reason));
        changes
    }

    pub fn say(&mut self, text: impl Into<String>) -> Changes {
        let text = text.into();
        // A later success ends the refusal, whatever either of them says.
        let refused = self.last_refusal.take().is_some();
        let notice = self.notice != text || refused;
        self.notice = text;
        Changes {
            notice,
            ..Changes::default()
        }
    }

    pub fn refuse(&mut self, reason: Refusal) -> Changes {
        let text = refusal_text(reason.clone());
        self.record_refusal(reason, text)
    }

    /// Keep a refusal reported by a modal dialog out of the status strip.
    pub fn refuse_in_dialog(&mut self, reason: Refusal) -> Changes {
        self.record_refusal(reason, String::new())
    }

    fn record_refusal(&mut self, reason: Refusal, text: String) -> Changes {
        let notice = self.notice != text || self.last_refusal.as_ref() != Some(&reason);
        self.notice = text;
        self.last_refusal = Some(reason);
        Changes { notice, ..Changes::default() }
    }

    // Watches

    pub fn watch<Q: Query>(&mut self, query: Q) -> Watch<Q> {
        self.watch_with_budget(query, PAGE_BUDGET)
    }

    pub fn watch_with_budget<Q: Query>(&mut self, query: Q, budget: Budget) -> Watch<Q> {
        self.next_watch += 1;
        let key = WatchKey(self.next_watch);
        let query = query.request();
        self.slots.insert(key, Slot { id: None, query: query.clone(), budget: budget.clone(), refused: None });
        self.send(
            WorkbookRequest::Watch {
                query,
                budget,
            },
            None,
            Pending::Watch(key),
        );
        Watch {
            key,
            query: PhantomData,
        }
    }

    pub fn unwatch<Q>(&mut self, watch: Watch<Q>) {
        let Some(slot) = self.slots.remove(&watch.key) else {
            return;
        };
        match slot.id {
            Some(id) => {
                self.store.unwatch(id);
                self.send(WorkbookRequest::Unwatch(id), None, Pending::Quiet);
            }
            None => {
                self.orphans.insert(watch.key);
            }
        }
    }

    /// The watch's current answer, typed. `Loading` until the first frame names it.
    pub fn read<Q: Query>(&self, watch: Watch<Q>) -> Live<Answer<Q::Answer>> {
        let slot = self.slots.get(&watch.key);
        if let Some(reason) = slot.and_then(|slot| slot.refused.as_ref()) {
            return Live::Refused(reason.clone());
        }
        let live = slot.and_then(|slot| slot.id).and_then(|id| self.store.live(id));
        match live {
            None | Some(Live::Loading) => Live::Loading,
            Some(Live::Idle) => Live::Idle,
            Some(Live::Outdated) => Live::Outdated,
            Some(Live::Refused(reason)) => Live::Refused(reason.clone()),
            Some(Live::Ready(answer)) => match Q::read(answer) {
                Ok(answer) => Live::Ready(answer),
                Err(reason) => Live::Refused(reason),
            },
        }
    }

    // Selection and navigation

    pub fn select(&mut self, mut selection: Selection) -> Changes {
        // A grid gesture, including a second click on the active cell, keeps the group.
        if let Some(shown) = self.selection()
            && matches!((&shown.target, &selection.target),
                (SourceRef::Cells { sheet: a, .. }, SourceRef::Cells { sheet: b, .. }) if a == b)
            && selection.grouped.is_empty()
        {
            selection.grouped.clone_from(&shown.grouped);
        }
        self.send_selection(selection)
    }

    /// Change the worksheet group around the current cell selection.
    pub fn group_worksheets(&mut self, sheets: Vec<Sheet>) -> Changes {
        let Some(mut selection) = self.selection().cloned() else { return Changes::default() };
        selection.grouped = sheets;
        self.send_selection(selection)
    }

    fn send_selection(&mut self, selection: Selection) -> Changes {
        if self.selection().is_some_and(|shown| {
            shown.target == selection.target && shown.active == selection.active && shown.grouped == selection.grouped
        }) {
            return Changes::default();
        }
        let client_seq = self.store.select(selection.clone());
        self.send(
            WorkbookRequest::Select {
                selection,
                client_seq,
            },
            None,
            Pending::Select { client_seq },
        );
        Changes {
            selection: true,
            ..Changes::default()
        }
    }

    /// Reports the settled top left cell (1-based) of `sheet` to the runtime (HOST_LAYERS 5.7). The grid calls
    /// this when a scroll has settled, not per scroll event; a report equal to the last one is not sent again.
    pub fn report_scroll(&mut self, sheet: Sheet, row: u32, column: u32) {
        let workbook = self.stamp().map(|stamp| stamp.workbook);
        if self.reported_scroll == Some((workbook, sheet, row, column)) {
            return;
        }
        self.reported_scroll = Some((workbook, sheet, row, column));
        self.scroll_seq += 1;
        let client_seq = self.scroll_seq;
        self.send(WorkbookRequest::ReportScroll { sheet, row, column, client_seq, workbook }, None, Pending::Quiet);
    }

    /// Asks the runtime where this connection's window is scrolled on `sheet`; `restore` gets the 1-based top left cell
    /// and the zoom in percent (a reloaded page puts the sheet back where the person left it), or `None` on a refusal.
    pub fn ask_scroll(&mut self, sheet: Sheet, restore: impl FnOnce(Option<(u32, u32, u16)>) + 'static) {
        self.complete(WorkbookRequest::AskScroll { sheet }, move |reply| {
            restore(match reply {
                Ok(WorkbookReply::Scroll { row, column, zoom, .. }) => Some((row, column, zoom)),
                _ => None,
            });
        });
    }

    pub fn select_cell(&mut self, at: Key) -> Changes {
        self.select(Selection {
            seq: 0,
            target: cell_source(at),
            active: Some(at),
            grouped: Vec::new(),
            item: None,
        })
    }

    /// Goes to what an address names: the Name Box and the command search.
    pub fn go_to(&mut self, address: String) {
        self.resolve(address, Target::Source);
    }

    /// Goes to what a person typed in the Name Box or in Go To ([`Target::Typed`]).
    pub fn go_to_typed(&mut self, address: String) {
        self.resolve(address, Target::Typed);
    }

    fn resolve(&mut self, address: String, target: fn(SourceRef) -> Target) {
        self.send(
            WorkbookRequest::Ask {
                query: query::Resolve { address }.request(),
                budget: PAGE_BUDGET,
            },
            None,
            Pending::Resolve(target),
        );
    }

    pub fn navigate(&mut self, target: Target) {
        // These always answer with a selection, also the one that was there.
        self.landing |= matches!(target, Target::Source(SourceRef::Cells { .. }) | Target::Typed(SourceRef::Cells { .. })
            | Target::Sheet(_) | Target::Boundary(_) | Target::ExtendToBoundary(_) | Target::DataEdge { .. });
        self.send(WorkbookRequest::Navigate(target), None, Pending::Navigate);
    }

    /// A change, or the Undo or Redo of one, was sent to the workbook and hasn't been answered yet.
    pub fn changing(&self) -> bool {
        self.pending.values().any(|pending| matches!(pending, Pending::Preview | Pending::Commit { .. }
            | Pending::Run { operation: Operation::Undo | Operation::Redo | Operation::PasteCut { .. }, .. }))
    }

    /// The workbook was asked to go somewhere, and the selection shown is still the one from before.
    pub fn travelling(&self) -> bool {
        self.landing || self.pending.values().any(|pending| matches!(pending, Pending::Resolve(_) | Pending::Navigate))
    }

    // The draft and the seam

    /// Starts a draft at `at`. `text` replaces the entry (typing into a cell); `None` opens
    /// `current`, the cell's entry, for editing.
    pub fn begin_edit(&mut self, at: Key, text: Option<String>, current: &str) -> Changes {
        self.begin_draft(at, text, current, EditSurface::Cell, None)
    }

    /// Replace the draft with an entry copied from the preceding row, retaining a literal's type.
    pub fn copy_into_edit(&mut self, at: Key, text: String, value: Option<RawValue>, current: &str) -> Changes {
        let mut changes = if self.edit.is_none() {
            self.open_cell_edit(at, current, None)
        } else {
            Changes::default()
        };
        if !self.busy() && let Some(edit) = self.edit.as_mut().filter(|edit| edit.at == at) {
            edit.text = text;
            edit.mode = InputMode::Edit;
            edit.copied_value = value;
            edit.evaluated = None;
            edit.overtype = false;
            edit.wrap_on_commit = false;
            edit.over = false;
            changes.edit = true;
            changes.typed |= edit.type_in();
        }
        changes
    }

    pub fn open_cell_edit(&mut self, at: Key, current: &str, caret: Option<u32>) -> Changes {
        self.begin_draft(at, None, current, EditSurface::Cell, caret)
    }

    pub fn open_formula_bar_edit(&mut self, at: Key, current: &str) -> Changes {
        self.begin_draft(at, None, current, EditSurface::FormulaBar, None)
    }

    pub fn begin_formula_bar_edit(&mut self, at: Key, text: String) -> Changes {
        self.begin_draft(at, Some(text), "", EditSurface::FormulaBar, None)
    }

    fn begin_draft(
        &mut self,
        at: Key,
        text: Option<String>,
        current: &str,
        surface: EditSurface,
        initial_caret: Option<u32>,
    ) -> Changes {
        let Some(stamp) = self.stamp() else {
            return Changes::default();
        };
        if self.busy() {
            return Changes::default();
        }
        let mut changes = if self.active() == Some(at) {
            Changes::default()
        } else {
            self.select_cell(at)
        };
        // Backspace opens an empty draft, and a number typed there gets no percent sign.
        let over = text.as_ref().is_some_and(|text| !text.is_empty()) && surface == EditSurface::Cell;
        let typed = text.is_some();
        self.edit = Some(EditSession {
            at,
            mode: if text.is_some() {
                InputMode::Enter
            } else {
                InputMode::Edit
            },
            surface,
            initial_caret,
            recovered: false,
            overtype: false,
            text: text.unwrap_or_else(|| current.to_owned()),
            workbook: stamp.workbook,
            base: stamp.model,
            original: current.to_owned(),
            grouped: self.selection().map(|selection| selection.grouped.clone()).unwrap_or_default(),
            copied_value: None,
            evaluated: None,
            wrap_on_commit: false,
            over,
            point_from: InputMode::Enter,
            typed,
        });
        changes.edit = true;
        changes.typed = typed;
        changes
    }

    /// Continue the open in-cell draft in the Formula Bar.
    pub fn move_draft_to_formula_bar(&mut self) -> Changes {
        let Some(edit) = self.edit.as_mut().filter(|edit| edit.surface == EditSurface::Cell) else {
            return Changes::default();
        };
        edit.surface = EditSurface::FormulaBar;
        Changes { edit: true, ..Changes::default() }
    }

    /// Toggle overtyping for this draft while it is in Edit mode.
    pub fn toggle_overtype(&mut self) -> Changes {
        let Some(edit) = self.edit.as_mut().filter(|edit| edit.mode == InputMode::Edit) else {
            return Changes::default();
        };
        edit.overtype = !edit.overtype;
        Changes { edit: true, ..Changes::default() }
    }

    pub fn edit_text(&mut self, text: String) -> Changes {
        match &mut self.edit {
            Some(edit) if edit.text != text => {
                edit.text = text;
                edit.copied_value = None;
                // What the workbook asked was about the text before.
                let seam = matches!(&self.seam, Some((Seam::Review(_), _, Submission::Draft)));
                if seam {
                    self.seam = None;
                }
                Changes {
                    edit: true,
                    seam,
                    typed: edit.type_in(),
                    ..Changes::default()
                }
            }
            _ => Changes::default(),
        }
    }

    /// Takes a text that already has the percent sign a percent cell would add, or had it removed.
    pub fn edit_completed_text(&mut self, text: String) -> Changes {
        if let Some(edit) = &mut self.edit {
            edit.over = false;
        }
        self.edit_text(text)
    }

    /// A manual line break also requests Wrap Text when the draft is accepted.
    pub fn edit_with_line_break(&mut self, text: String) -> Changes {
        let Some(edit) = self.edit.as_mut() else {
            return Changes::default();
        };
        edit.text = text;
        edit.copied_value = None;
        edit.wrap_on_commit = true;
        Changes { edit: true, typed: edit.type_in(), ..Changes::default() }
    }

    /// Keep the text and selection that the latest F9 replacement can restore.
    pub fn apply_draft_evaluation(&mut self, text: String, selection: (usize, usize)) -> Changes {
        let Some(edit) = self.edit.as_mut() else {
            return Changes::default();
        };
        if edit.text == text {
            return self.say("");
        }
        edit.copied_value = None;
        let before = std::mem::replace(&mut edit.text, text.clone());
        edit.evaluated = Some(DraftEvaluation { before, after: text, selection });
        Changes { edit: true, ..self.say("") }
    }

    pub fn has_evaluated_draft(&self) -> bool {
        self.edit.as_ref().is_some_and(|edit| {
            edit.evaluated.as_ref().is_some_and(|evaluated| evaluated.after == edit.text)
        })
    }

    pub fn can_unbake_formula_bar(&self) -> bool {
        self.has_evaluated_draft()
            && self.edit.as_ref().is_some_and(|edit| edit.surface == EditSurface::FormulaBar)
    }

    /// Undo the part replacement in the formula bar and return its original selection.
    pub fn unbake_formula_bar(&mut self) -> Option<(usize, usize)> {
        if !self.can_unbake_formula_bar() || !matches!(self.seam(), Seam::Idle) {
            return None;
        }
        let edit = self.edit.as_mut()?;
        let evaluated = edit.evaluated.take()?;
        edit.text = evaluated.before;
        Some(evaluated.selection)
    }

    /// Native caret motion leaves formula Enter mode for Edit.
    pub fn start_caret_edit(&mut self) -> Changes {
        let Some(edit) = self.edit.as_mut().filter(|edit| edit.mode == InputMode::Enter) else {
            return Changes::default();
        };
        edit.mode = InputMode::Edit;
        Changes { edit: true, ..Changes::default() }
    }

    /// Takes a reference pick in an edited formula into Point without committing the draft.
    pub fn start_pointing_from_draft(&mut self) -> Changes {
        let Some(edit) = self.edit.as_mut() else {
            return Changes::default();
        };
        if !matches!(edit.mode, InputMode::Enter | InputMode::Edit)
            || !calc_skin::drafts_formula(&edit.text)
        {
            return Changes::default();
        }
        edit.point_from = edit.mode;
        edit.mode = InputMode::Point;
        Changes { edit: true, ..Changes::default() }
    }

    /// A character typed after a pointed reference ends Point: the draft goes back to the mode
    /// it pointed from (Enter, or Edit after F2), as Excel's status bar shows.
    pub fn resume_entry_after_point(&mut self) -> Changes {
        let Some(edit) = self.edit.as_mut().filter(|edit| edit.mode == InputMode::Point) else {
            return Changes::default();
        };
        edit.mode = edit.point_from;
        Changes { edit: true, ..Changes::default() }
    }

    /// F2 in a draft, as in Excel (16.0.20625, dc-kiafv): Enter goes to Edit, and Edit back to Enter in a
    /// formula as in other text. Point begins only when an arrow or a click picks a cell, and goes to Edit.
    pub fn toggle_point_mode(&mut self) -> Changes {
        let Some(edit) = self.edit.as_mut() else {
            return Changes::default();
        };
        edit.mode = match edit.mode {
            InputMode::Enter => InputMode::Edit,
            InputMode::Edit => InputMode::Enter,
            InputMode::Point => InputMode::Edit,
            _ => return Changes::default(),
        };
        Changes { edit: true, ..Changes::default() }
    }

    /// Esc: drops the draft and any change waiting or under review. A change the host is already
    /// working on cannot be cancelled here.
    pub fn cancel(&mut self) -> Changes {
        let mut changes = self.reset_navigation_flags();
        if self.busy() {
            return changes;
        }
        changes.merge(self.say(""));
        if self.mode() == InputMode::Object {
            self.navigate(Target::ReturnToCells);
        }
        changes.edit = self.edit.take().is_some();
        changes.seam = self.seam.take().is_some();
        changes
    }

    /// Restore a held draft without rebasing it on changes since it was written.
    pub fn resume_edit(&mut self, at: Key) -> Changes {
        if self.busy() {
            return Changes::default();
        }
        let Some(draft) = self.held.remove(&at) else {
            return Changes::default();
        };
        self.edit = Some(EditSession { typed: false, ..draft });
        Changes { edit: true, ..Changes::default() }
    }

    /// Return to command mode, retaining unsent text against its original revision.
    pub fn hold_edit(&mut self) -> Changes {
        if self.busy() {
            return Changes::default();
        }
        let Some(draft) = self.edit.take() else {
            return self.cancel();
        };
        let mut changes = self.cancel();
        if draft.text != draft.original || (draft.wrap_on_commit && draft.text.contains('\n')) {
            self.held.insert(draft.at, draft);
        }
        changes.edit = true;
        changes
    }

    /// Enter: sends the draft through the seam.
    pub fn commit_edit(&mut self) -> Changes {
        self.commit_draft(DraftTarget::Cell)
    }

    /// Ctrl+Enter: apply the draft to the worksheet selection in one transaction.
    pub fn commit_edit_selection(&mut self) -> Changes {
        self.commit_draft(DraftTarget::Selection)
    }

    /// Ctrl+Shift+Enter: author one fixed legacy array in the selection.
    pub fn commit_legacy_array(&mut self) -> Changes {
        self.commit_draft(DraftTarget::LegacyArray)
    }

    fn commit_draft(&mut self, target: DraftTarget) -> Changes {
        let Some(edit) = self.edit.clone() else {
            return Changes::default();
        };
        // The same entry once more accepts what its review says.
        if matches!(&self.seam, Some((Seam::Review(_), _, Submission::Draft))) {
            return self.apply_review();
        }
        if !matches!(self.seam(), Seam::Idle | Seam::Queued) {
            return Changes::default();
        }
        let wrapped = edit.wrap_on_commit && edit.text.contains('\n');
        let copied_value = edit.copied_value;
        if copied_value.is_some() && matches!(target, DraftTarget::LegacyArray) {
            return self.refuse(Refusal::NotModelled {
                owner: "dc-s2xup".into(), what: "Array entry on a copied worksheet value".into(),
            });
        }
        let (change, wrap_areas, label) = match target {
            DraftTarget::Cell => (
                match copied_value {
                    Some(value) => ModelChange::EnterLiteral { at: edit.at, areas: vec![Area(edit.at, edit.at)], value },
                    None => ModelChange::Enter { at: edit.at, text: edit.text, over: edit.over },
                },
                wrapped.then(|| vec![Area(edit.at, edit.at)]),
                None,
            ),
            DraftTarget::Selection => {
                let Some(SourceRef::Cells { areas, .. }) = self.selection().map(|selection| &selection.target) else {
                    return self.refuse(Refusal::StaleSelection);
                };
                (
                    match copied_value {
                        Some(value) => ModelChange::EnterLiteral { at: edit.at, areas: areas.clone(), value },
                        None => ModelChange::EnterSelection { at: edit.at, areas: areas.clone(), text: edit.text, over: edit.over },
                    },
                    wrapped.then(|| areas.clone()),
                    Some("Enter Selection".into()),
                )
            }
            DraftTarget::LegacyArray => {
                let Some(SourceRef::Cells { areas, .. }) = self.selection().map(|selection| &selection.target) else {
                    return self.refuse(Refusal::StaleSelection);
                };
                let [area] = areas.as_slice() else {
                    return self.refuse(Refusal::Excel { reason: "Select one rectangular area for an array formula.".into() });
                };
                if area.0 != edit.at {
                    return self.refuse(Refusal::NotModelled {
                        owner: "dc-s2xup".into(), what: "Array entry from a different selection corner".into(),
                    });
                }
                (
                    ModelChange::EnterLegacyArray { area: *area, text: edit.text },
                    wrapped.then(|| vec![*area]),
                    Some("Enter Array Formula".into()),
                )
            }
        };
        let mut changes = vec![Change::Model(change)];
        if let Some(areas) = wrap_areas {
            changes.push(Change::Model(ModelChange::FormatCells {
                areas,
                format: Box::new(CellFormatting { wrap: Some(true), ..Default::default() }),
            }));
        }
        let batch = Batch {
            id: String::new(),
            workbook: Some(edit.workbook),
            base: Some(edit.base),
            expects: vec![cell_source(edit.at)],
            selection_seq: None,
            label,
            changes,
        };
        self.start(batch, Submission::Draft)
    }

    /// Sends any batch through the seam: preview, then commit when the preview is clean, or
    /// [`Seam::Review`] when it carries warnings. The client fills in the batch identity and the
    /// selection it was made against.
    pub fn submit(&mut self, batch: Batch) -> Changes {
        self.submit_batch(batch, Submission::Direct)
    }

    /// Only external clipboard entries follow the selected tabs. A tool can also
    /// submit Enter changes, but those name their own destinations.
    pub fn paste_external(&mut self, batch: Batch, selected: Area) -> Changes {
        self.submit_batch(batch, Submission::ExternalPaste(selected))
    }

    /// Previews the change through the same seam and waits for an explicit Apply.
    pub fn submit_for_review(&mut self, batch: Batch) -> Changes {
        self.submit_batch(batch, Submission::Review)
    }

    /// Review the staged writes and the effects calculated within the supplied budget.
    pub fn submit_for_review_with_effects(&mut self, batch: Batch, budget: Budget) -> Changes {
        self.submit_batch(batch, Submission::ReviewWithEffects(budget))
    }

    fn submit_batch(&mut self, batch: Batch, submission: Submission) -> Changes {
        if !matches!(self.seam(), Seam::Idle) {
            return self.say("Finish the change in progress first.");
        }
        self.start(batch, submission)
    }

    fn start(&mut self, mut batch: Batch, submission: Submission) -> Changes {
        let Some(selection) = self.store.confirmed_selection().cloned() else {
            // A keystroke can outrun the host's echo of the selection it was typed at.
            self.queued_group = self.selection().map(|s| s.grouped.clone()).unwrap_or_default();
            self.seam = Some((Seam::Queued, batch, submission));
            return Changes {
                seam: true,
                ..Changes::default()
            };
        };
        let changed_fill_target = matches!(
            batch.changes.as_slice(),
            [Change::Model(ModelChange::EnterSelection { areas, .. })]
                if !matches!(&selection.target, SourceRef::Cells { areas: confirmed, .. } if confirmed == areas)
        );
        if submission == Submission::Draft
            && (selection.active != self.edit.as_ref().map(|e| e.at) || changed_fill_target
                || self.edit.as_ref().is_some_and(|draft| draft.grouped != selection.grouped))
        {
            self.seam = None;
            let mut changes = self.refuse(Refusal::StaleSelection);
            changes.seam = true;
            return changes;
        }
        let prepared = match submission {
            Submission::ExternalPaste(area) => prepare_external_paste(&mut batch, &selection, area),
            _ if !selection.grouped.is_empty() => expand_grouped_change(&mut batch, &selection, submission),
            _ => Ok(()),
        };
        if let Err(reason) = prepared {
            self.seam = None;
            let mut changes = self.refuse(reason);
            changes.seam = true;
            return changes;
        }
        self.next_batch += 1;
        batch.id = self.next_batch.to_string();
        // A page's own control names its cell, so a selection that moves meanwhile does not matter.
        let bound_only = batch.changes.iter().all(|change| {
            matches!(change, Change::Model(ModelChange::EnterBound { .. } | ModelChange::IncrementBound { .. }))
        });
        batch.selection_seq = (!bound_only).then_some(selection.seq);
        self.send(
            WorkbookRequest::Preview {
                batch: batch.clone(),
                depth: match submission {
                    Submission::ReviewWithEffects(budget) => PreviewDepth::WithEffects { budget },
                    _ => PreviewDepth::WritesOnly,
                },
            },
            None,
            Pending::Preview,
        );
        self.seam = Some((Seam::Previewing, batch, submission));
        Changes {
            seam: true,
            ..Changes::default()
        }
    }

    /// The sheet a deletion under review removes, and what the host asks; `None` for every other change.
    pub fn reviewed_deletion(&self) -> Option<(Sheet, String)> {
        let (Seam::Review(preview), batch, _) = self.seam.as_ref()? else { return None };
        batch.changes.iter().find_map(|change| match change {
            Change::Model(ModelChange::DeleteSheet { sheet, .. }) => Some((*sheet, preview.warnings.join(" "))),
            _ => None,
        })
    }

    /// Applies the change under review.
    pub fn apply_review(&mut self) -> Changes {
        match self.seam.take() {
            Some((Seam::Review(_), mut batch, submission)) => {
                confirm_deletion(&mut batch);
                self.commit(batch, submission)
            }
            other => {
                self.seam = other;
                Changes::default()
            }
        }
    }

    fn commit(&mut self, batch: Batch, submission: Submission) -> Changes {
        self.send(
            WorkbookRequest::Commit(batch.clone()),
            None,
            Pending::Commit { edit: submission == Submission::Draft },
        );
        self.seam = Some((Seam::Committing, batch, submission));
        Changes {
            seam: true,
            ..Changes::default()
        }
    }

    // Operations

    /// Runs a session operation. `notice` is what the Strip says when it succeeds
    /// ("Undid · Entered Sheet1!B2").
    pub fn run(&mut self, operation: Operation, notice: Option<String>) {
        self.run_with_reply(operation, notice, None);
    }

    /// Run an operation and deliver its receipt after releasing the client borrow.
    pub fn run_then(
        &mut self,
        operation: Operation,
        notice: Option<String>,
        complete: impl FnOnce(Result<Stamp, Refusal>) + 'static,
    ) {
        self.run_with_reply(operation, notice, Some(Box::new(complete)));
    }

    fn run_with_reply(
        &mut self, operation: Operation, notice: Option<String>, complete: Option<OperationCompletion>,
    ) {
        self.send(
            WorkbookRequest::Run(operation.clone()),
            None,
            Pending::Run { notice, operation, complete },
        );
    }

    pub fn open(&mut self, name: String, bytes: Vec<u8>) -> Changes {
        self.open_with(name, bytes, None, |_, _| {})
    }

    /// Opens a workbook, with the password it was saved with if the person gave one. `locked` gets the file back
    /// when it needs a password and none came.
    pub fn open_with(
        &mut self, name: String, bytes: Vec<u8>, password: Option<String>, locked: impl FnOnce(String, Vec<u8>) + 'static,
    ) -> Changes {
        if self.edit.is_some() || !matches!(self.seam(), Seam::Idle) {
            return self.say("Finish or cancel the cell edit before opening a workbook.");
        }
        let pending = Pending::Open { name: name.clone(), bytes: bytes.clone(), locked: Box::new(locked), shown: self.stamp().map(|stamp| stamp.workbook) };
        if let Some(password) = password {
            self.send(WorkbookRequest::HoldSecret, Some(password.into_bytes()), Pending::Quiet);
        }
        self.send(WorkbookRequest::Open { name }, Some(bytes), pending);
        Changes::default()
    }

    /// Gives the host a password for the next operation, which names it by the handle that comes back.
    pub fn hold_secret(&mut self, password: String, complete: impl FnOnce(Result<calc_skin::SecretHandle, Refusal>) + 'static) {
        self.send(WorkbookRequest::HoldSecret, Some(password.into_bytes()), Pending::Complete(Box::new(move |result| {
            complete(result.and_then(|reply| match reply {
                WorkbookReply::SecretHeld(handle) => Ok(handle),
                _ => Err(Refusal::Transport("The host did not hold the password".into())),
            }));
        })));
    }

    /// Asks for an empty workbook's name and package. Nothing opens.
    pub fn blank_workbook(&mut self, complete: impl FnOnce(Result<(String, Vec<u8>), Refusal>) + 'static) {
        self.send(WorkbookRequest::BlankWorkbook, None, Pending::SaveCopy(Box::new(complete)));
    }

    pub fn save_copy(&mut self, complete: impl FnOnce(Result<(String, Vec<u8>), Refusal>) + 'static) -> Changes {
        let pending = Pending::SaveCopy(Box::new(complete));
        let Some(stamp) = self.stamp() else {
            return self.reply(pending, Err(Refusal::Invalid { reason: "The workbook is unavailable.".into() }), None);
        };
        if self.edit.is_some() || !matches!(self.seam(), Seam::Idle) {
            let reason = Refusal::Invalid { reason: "Finish or cancel the current edit before downloading.".into() };
            return self.reply(pending, Err(reason), None);
        }
        self.send(WorkbookRequest::SaveCopy { workbook: stamp.workbook }, None, pending);
        Changes::default()
    }

    // The carrier side

    pub fn deliver(&mut self, packet: Packet) -> Changes {
        let request = packet.envelope.request;
        let greeting = match self.link {
            Link::Greeting(hello) => Some(hello),
            _ => None,
        };
        match packet.envelope.message {
            Message::WorkbookReply(WorkbookReply::Welcome { major, minor, features, capabilities, incarnation, window }) => {
                if greeting == Some(request) {
                    self.welcomed((major, minor, features), capabilities, incarnation, window)
                } else {
                    Changes::default()
                }
            }
            Message::Failure(reason) if greeting == Some(request) => self.unwelcome(reason),
            // A host from before the contract cannot read a Hello, and says so without a request number.
            Message::Failure(Refusal::Transport(_)) if greeting.is_some() && request == 0 => {
                self.unwelcome(Refusal::ContractMismatch { expected: self.offer.major, received: 0 })
            }
            Message::Frame(frame) => {
                let Finished { frame, transaction, lost } = self.tiles.finish(frame);
                if lost {
                    // The host sends every window again, so there is nothing to tell the person.
                    self.send(WorkbookRequest::ResetTiles, None, Pending::Quiet);
                } else if let Some(transaction) = transaction {
                    self.send(
                        WorkbookRequest::AcknowledgeTiles { transaction },
                        None,
                        Pending::Quiet,
                    );
                }
                self.frame(frame)
            }
            Message::Tile(stamp) => {
                let result = packet
                    .bytes
                    .ok_or_else(|| Refusal::Transport("Tile data is missing".into()))
                    .and_then(|bytes| self.tiles.fragment(stamp, &bytes));
                match result {
                    Ok(()) => Changes::default(),
                    Err(reason) => self.refuse(reason),
                }
            }
            Message::WorkbookReply(reply) => match self.pending.remove(&request) {
                Some(pending) => self.reply(pending, Ok(reply), packet.bytes),
                None => Changes::default(),
            },
            Message::Failure(reason) => match self.pending.remove(&request) {
                Some(pending) => self.reply(pending, Err(reason), None),
                None => self.refuse(reason),
            },
            Message::WorkbookRequest(_) => {
                self.refuse(Refusal::Transport("Unexpected workbook request".into()))
            }
            Message::Surface(message) => self.surface_message(message),
            Message::FileWritten(file) => match (self.written_file.clone(), packet.bytes) {
                (Some(take), Some(bytes)) => {
                    self.completions.push(Box::new(move || take(file.name, bytes)));
                    Changes::default()
                }
                _ => self.refuse(Refusal::Transport("Unexpected written file".into())),
            },
        }
    }

    fn frame(&mut self, frame: Frame) -> Changes {
        let before = (self.stamp(), self.selection().cloned());
        let touched: BTreeSet<WatchId> = frame
            .updates
            .iter()
            .map(|update| match update {
                calc_skin::Update::Ready { watch, .. }
                | calc_skin::Update::Tiles { watch, .. }
                | calc_skin::Update::Outdated { watch, .. }
                | calc_skin::Update::Refused { watch, .. } => *watch,
            })
            .collect();
        let offered_at = frame.stamp;
        if frame.events.iter().any(|event| matches!(event, Event::Selection { cause: calc_skin::SelectionCause::Open, .. })) {
            self.landing = false;
        }
        let look = frame.events.iter().rev().find_map(|event| match event {
            Event::TryOn(offer) => Some(offer.clone()),
            _ => None,
        });
        let debug = frame.events.iter().rev().find_map(|event| match event {
            Event::Debug(facts) => Some(facts.clone()),
            _ => None,
        });
        let macro_views = frame.events.iter().filter_map(|event| match event {
            Event::MacroView(request) => Some(request.clone()),
            _ => None,
        }).collect::<Vec<_>>();
        // The last of each: what the application says now.
        let status = frame.events.iter().rev().find_map(|event| match event {
            Event::StatusBar { text } => Some(text.clone()),
            _ => None,
        });
        let written = frame.events.iter().rev().find_map(|event| match event {
            Event::ClipboardWritten { written } => Some(written.clone()),
            _ => None,
        });
        let copy_mark = frame.events.iter().rev().find_map(|event| match event {
            Event::CopyMark { mark } => Some(*mark),
            _ => None,
        });
        if !self.store.apply(frame) {
            return Changes::default();
        }
        // The workbook summary says what the workbook allows now. Who the connection is stays as welcomed.
        let summary = self.slots.values().find_map(|slot| {
            let id = slot.id.filter(|id| slot.query == WorkbookQuery::Summary && touched.contains(id))?;
            match self.store.live(id)? {
                Live::Ready(answer) => serde_json::from_value::<Capabilities>(answer.body.get("capabilities")?.clone()).ok(),
                _ => None,
            }
        });
        if let Some(now) = summary {
            let known = self.capabilities.take().unwrap_or_default();
            self.capabilities = Some(Capabilities { origin: known.origin, write: known.write, ..now });
        }
        let mut changes = Changes {
            stamp: before.0 != self.stamp(),
            selection: before.1.as_ref() != self.selection(),
            ..Changes::default()
        };
        if let Some(debug) = debug.filter(|facts| *facts != self.debug) {
            self.debug = debug;
            changes.surfaces = true;
        }
        let current = |offer: &LookOffer| {
            offer.at.workbook == offered_at.workbook
                && offer.at.model == offered_at.model
                && offer.at.view == offered_at.view
        };
        if let Some(offer) = look.filter(current) {
            changes.look = self.look_offer.as_ref() != Some(&offer);
            self.look_offer = Some(offer);
        } else if self.look_offer.as_ref().is_some_and(|offer| !current(offer)) {
            changes.look = self.look_offer.take().is_some();
        }
        let another_workbook = before
            .0
            .zip(self.stamp())
            .is_some_and(|(old, new)| old.workbook != new.workbook);
        if another_workbook {
            changes.merge(self.reset_navigation_flags());
            // Nothing drafted against the old workbook can be applied to the new one. It waits until that one is back.
            let back = self.stamp().and_then(|stamp| self.held_beside.remove(&stamp.workbook)).unwrap_or_default();
            let typed = self.edit.take();
            changes.edit = typed.is_some() || !self.held.is_empty() || !back.is_empty();
            let mut left = std::mem::replace(&mut self.held, back);
            left.extend(typed.filter(|edit| edit.text != edit.original).map(|edit| (edit.at, edit)));
            if let Some((old, _)) = before.0.zip(self.stamp())
                && !left.is_empty()
                && self.opens_beside()
            {
                self.held_beside.insert(old.workbook, left);
            }
            self.landing = false;
            changes.seam = self.seam.take().is_some();
            self.macro_views.clear();
            // The mark was on a sheet of the old workbook. The status is the application's, and stays.
            changes.copy_mark = self.copy_mark.take().is_some();
            changes.watches.extend(self.slots.keys().copied());
        } else {
            changes.watches.extend(
                self.slots
                    .iter()
                    .filter(|(_, slot)| slot.id.is_some_and(|id| touched.contains(&id)))
                    .map(|(key, _)| *key),
            );
        }
        self.macro_views.extend(macro_views);
        if let Some(text) = status {
            changes.status = true;
            self.application_status = text;
        }
        if let Some(written) = written {
            self.written_copy = written;
        }
        if let Some(mark) = copy_mark {
            changes.copy_mark = true;
            self.copy_mark = mark;
        }
        if matches!(self.seam(), Seam::Queued)
            && let Some(confirmed) = self.store.confirmed_selection()
        {
            let (_, batch, submission) = self.seam.take().expect("a queued change");
            if confirmed.grouped == std::mem::take(&mut self.queued_group) {
                changes.merge(self.start(batch, submission));
            } else {
                changes.merge(self.refuse(Refusal::StaleSelection));
                changes.seam = true;
            }
        }
        changes
    }

    fn reply(&mut self, pending: Pending, result: Result<WorkbookReply, Refusal>, bytes: Option<Vec<u8>>) -> Changes {
        match (pending, result) {
            (Pending::SaveCopy(callback), result) => {
                let file = result.and_then(|reply| match (reply, bytes) {
                    (WorkbookReply::SaveCopy { name } | WorkbookReply::CustomizationFile { name, .. }, Some(bytes)) => Ok((name, bytes)),
                    _ => Err(Refusal::Transport("The answer did not contain a file".into())),
                });
                self.completions.push(Box::new(move || callback(file)));
                Changes::default()
            }
            (Pending::PaneContent(callback), result) => {
                let content = result.and_then(|reply| match (reply, bytes) {
                    (WorkbookReply::PaneContent(content), Some(bytes)) => Ok((content, bytes)),
                    _ => Err(Refusal::Transport("The answer did not contain the pane's files".into())),
                });
                self.completions.push(Box::new(move || callback(content)));
                Changes::default()
            }
            (Pending::Complete(callback), result) => {
                self.completions.push(Box::new(move || callback(result)));
                Changes::default()
            }
            (Pending::Quiet, _) => Changes::default(),
            (Pending::Surface { id, ends, complete }, result) => {
                self.answering.remove(&id);
                // The surface is over when the host took what ended it, and when the host no longer knows it.
                let gone = match &result {
                    Ok(_) => ends,
                    Err(Refusal::SurfaceRefused { why, .. }) => matches!(why, SurfaceFault::Unknown | SurfaceFault::Foreign),
                    Err(_) => false,
                };
                let removed = gone && self.surfaces.remove(&id).is_some();
                self.completions.push(Box::new(move || complete(result.map(|_| ()))));
                Changes { surfaces: removed, ..Changes::default() }
            }
            (Pending::Watch(key), Ok(WorkbookReply::Watching(id))) => {
                if self.orphans.remove(&key) {
                    self.send(WorkbookRequest::Unwatch(id), None, Pending::Quiet);
                } else if let Some(slot) = self.slots.get_mut(&key) {
                    slot.id = Some(id);
                    self.store.watch(id);
                }
                Changes::default()
            }
            (Pending::Watch(key), Err(reason)) => {
                self.orphans.remove(&key);
                let mut changes = Changes::default();
                if let Some(slot) = self.slots.get_mut(&key) {
                    slot.refused = Some(reason.clone());
                    changes.watches.insert(key);
                }
                changes.merge(self.refuse(reason));
                changes
            }
            (Pending::Select { client_seq }, Err(reason)) => {
                self.store.refuse_selection(client_seq);
                // A click on a cell that protection keeps from being selected does nothing, as in Excel.
                let mut changes = match reason {
                    Refusal::Protected(_) => Changes::default(),
                    reason => self.refuse(reason),
                };
                if matches!(self.seam(), Seam::Queued) && self.store.confirmed_selection().is_some() {
                    self.seam = None;
                    self.queued_group.clear();
                    changes.seam = true;
                }
                changes.selection = true;
                changes
            }
            (Pending::Preview, result) => self.previewed(result),
            (Pending::Commit { edit }, Ok(reply @ (WorkbookReply::Stamp(_) | WorkbookReply::Receipt(_)))) => {
                let (stamp, selected, notice) = match reply {
                    WorkbookReply::Receipt(EditReceipt { stamp, selection, notice, .. }) => {
                        (stamp, self.store.adopt(stamp.workbook, selection), notice)
                    }
                    WorkbookReply::Stamp(stamp) => (stamp, false, None),
                    _ => unreachable!("the arm takes a stamp or a receipt"),
                };
                if let Some((_, batch, _)) = self.seam.take() {
                    self.accepted.push(Accepted::Committed(batch, stamp));
                }
                let mut changes = self.say(notice.as_deref().unwrap_or_default());
                changes.selection = selected;
                changes.seam = true;
                changes.edit = edit && self.edit.take().is_some();
                changes.committed = Some(stamp);
                changes
            }
            (Pending::Commit { .. }, Err(reason)) => {
                // The draft stays: the person corrects it or cancels.
                self.seam = None;
                let mut changes = self.refuse(reason);
                changes.seam = true;
                changes
            }
            (Pending::Run { notice, operation, complete }, result) => {
                let result = result.and_then(|reply| match reply {
                    WorkbookReply::Stamp(stamp) => Ok(stamp),
                    _ => Err(Refusal::Transport("Unexpected workbook reply".into())),
                });
                if let Some(complete) = complete {
                    let receipt = result.clone();
                    self.completions.push(Box::new(move || complete(receipt)));
                }
                match result {
                    Ok(stamp) => {
                        self.accepted.push(Accepted::Ran(operation, stamp));
                        self.say(notice.unwrap_or_default())
                    }
                    Err(reason) => self.refuse(reason),
                }
            }
            (Pending::Resolve(target), Ok(WorkbookReply::Answer(answer))) => {
                match query::Resolve::decode(answer) {
                    Ok(answer) => {
                        self.navigate(target(answer.body));
                        Changes::default()
                    }
                    Err(reason) => self.refuse(reason),
                }
            }
            // It opened in a window of its own, or its window came forward. The page there keeps its journal.
            (Pending::Open { shown, .. }, Ok(WorkbookReply::Stamp(stamp))) if shown == Some(stamp.workbook) => self.say(""),
            (Pending::Open { name, bytes, .. }, Ok(WorkbookReply::Stamp(stamp))) => {
                self.accepted.push(Accepted::Opened { name, bytes, at: stamp });
                self.say("")
            }
            (Pending::Open { name, bytes, locked, .. }, Err(Refusal::PasswordNeeded)) => {
                self.completions.push(Box::new(move || locked(name, bytes)));
                Changes::default()
            }
            (Pending::Select { .. } | Pending::Navigate, Ok(_)) => Changes::default(),
            (Pending::Navigate, Err(reason)) => {
                self.landing = false;
                self.refuse(reason)
            }
            (_, Err(reason)) => self.refuse(reason),
            (_, Ok(_)) => self.refuse(Refusal::Transport("Unexpected workbook reply".into())),
        }
    }

    fn previewed(&mut self, result: Result<WorkbookReply, Refusal>) -> Changes {
        let Some((Seam::Previewing, batch, submission)) = self.seam.take() else {
            return Changes::default();
        };
        let refusal = match result {
            Ok(WorkbookReply::Preview(mut preview)) => {
                if matches!(submission, Submission::ReviewWithEffects(_))
                    && preview.kind().is_some()
                    && let Some(refusal) = preview.refusal.take()
                {
                    preview.warnings.push(format!(
                        "Calculation effects unavailable · {}",
                        refusal_text(refusal),
                    ));
                }
                match preview.refusal.take() {
                    Some(reason) => reason,
                    None if matches!(submission, Submission::Draft | Submission::Direct | Submission::ExternalPaste(_))
                        && preview.warnings.is_empty() =>
                    {
                        return self.commit(batch, submission);
                    }
                    None => {
                        self.seam = Some((Seam::Review(preview), batch, submission));
                        return Changes {
                            seam: true,
                            ..Changes::default()
                        };
                    }
                }
            }
            Ok(_) => Refusal::Transport("Expected a preview reply".into()),
            Err(reason) => reason,
        };
        let mut changes = self.refuse(refusal);
        changes.seam = true;
        changes
    }
}

/// The person accepted what the preview said a deletion loses.
fn confirm_deletion(batch: &mut Batch) {
    for change in &mut batch.changes {
        if let Change::Model(ModelChange::DeleteSheet { confirmed, .. }) = change {
            *confirmed = true;
        }
    }
}

/// Home border commands name one rectangle. Express their strokes as a range format
/// so grouped sheets share one style table, including their neighbours' facing edges.
fn grouped_border_format(change: &ModelChange) -> Option<ModelChange> {
    use calc_skin::{BorderLine, BorderSide, BorderStroke, EdgeStroke, FormatColor, RangeBorders};

    let stroke = |line| Some(EdgeStroke { line, color: FormatColor::Automatic });
    let thin = stroke(BorderLine::Thin);
    let outside = |edge| RangeBorders {
        left: edge, top: edge, right: edge, bottom: edge, ..Default::default()
    };
    let all = |edge| RangeBorders {
        inside_horizontal: edge, inside_vertical: edge, ..outside(edge)
    };
    let (selected, borders) = match change {
        ModelChange::SetAllBorders { selected } => (selected, all(thin)),
        ModelChange::ClearBorders { selected } => (selected, all(Some(EdgeStroke::NONE)).with_diagonals(EdgeStroke::NONE)),
        ModelChange::SetOutlineBorder { selected } => (selected, outside(thin)),
        ModelChange::SetThickOutlineBorder { selected } => (selected, outside(stroke(BorderLine::Thick))),
        ModelChange::SetHorizontalBorders { selected, top, bottom } => {
            let bottom = match bottom {
                BorderStroke::Thin => thin,
                BorderStroke::Thick => stroke(BorderLine::Thick),
                BorderStroke::Double => stroke(BorderLine::Double),
            };
            (selected, RangeBorders { top: if *top { thin } else { None }, bottom, ..Default::default() })
        }
        ModelChange::SetSideBorder { selected, side } => {
            let mut borders = RangeBorders::default();
            match side {
                BorderSide::Left => borders.left = thin,
                BorderSide::Top => borders.top = thin,
                BorderSide::Right => borders.right = thin,
                BorderSide::Bottom => borders.bottom = thin,
            }
            (selected, borders)
        }
        _ => return None,
    };
    Some(ModelChange::FormatCells {
        areas: vec![*selected],
        format: Box::new(CellFormatting { borders, ..Default::default() }),
    })
}

/// Check the selection again after a queued paste. The pasted rectangle can
/// exceed the selection, but its first field always lands at the top left.
fn prepare_external_paste(batch: &mut Batch, selection: &Selection, selected: Area) -> Result<(), Refusal> {
    use calc_skin::clipboard::{COPY_CELL_LIMIT, grouped};

    let SourceRef::Cells { sheet, areas } = &selection.target else { return Err(Refusal::StaleSelection) };
    let Area(a, b) = selected;
    let first = Key(sheet.0, sheet.1, a.2.min(b.2), a.3.min(b.3));
    let members = &selection.grouped;
    if areas.as_slice() != [selected] || (!members.is_empty() && !members.contains(sheet)) {
        return Err(Refusal::StaleSelection);
    }
    let count = batch.changes.len().saturating_mul(members.len().max(1));
    if count > COPY_CELL_LIMIT {
        return Err(Refusal::Invalid {
            reason: format!("This paste would change {} cells. Paste at most {} at a time.", grouped(count), grouped(COPY_CELL_LIMIT)),
        });
    }
    for (index, change) in batch.changes.iter().enumerate() {
        let Change::Model(ModelChange::PasteText { at, .. } | ModelChange::EnterStyled { at, .. }) = change else {
            return Err(Refusal::Invalid { reason: "Paste only clipboard entries together.".into() });
        };
        if Sheet(at.0, at.1) != *sheet || (index == 0 && *at != first) {
            return Err(Refusal::StaleSelection);
        }
    }
    // Record explicit cells in one batch. The journal can replay it without
    // the original tab selection, and the host prepares one shared style table.
    let fields = batch.changes.len();
    for &member in members {
        if member == *sheet {
            continue;
        }
        for i in 0..fields {
            let mut field = batch.changes[i].clone();
            let Change::Model(ModelChange::PasteText { at, .. } | ModelChange::EnterStyled { at, .. }) = &mut field else {
                unreachable!("checked clipboard entries")
            };
            *at = Key(member.0, member.1, at.2, at.3);
            batch.changes.push(field);
        }
    }
    Ok(())
}

/// Expand the confirmed selection before preview so conflict checks, recovery and Undo see
/// exactly the same destinations. Explicit references from other tools stay explicit.
fn expand_grouped_change(batch: &mut Batch, selection: &Selection, submission: Submission) -> Result<(), Refusal> {
    let unsupported = || Refusal::NotModelled {
        owner: "dc-971p.74".into(),
        what: "This operation on grouped worksheets".into(),
    };
    let Some(active) = selection.active else { return Err(Refusal::StaleSelection) };
    let source = Sheet(active.0, active.1);
    if !selection.grouped.contains(&source) {
        return Err(Refusal::StaleSelection);
    }
    // Each sheet's fit comes from its own contents, so the page measured them one by one.
    let mut fitted = std::collections::BTreeSet::new();
    if !batch.changes.is_empty() && batch.changes.iter().all(|change| matches!(change,
        Change::Model(ModelChange::FitAxisSizes { sheet, .. }) if selection.grouped.contains(sheet) && fitted.insert(*sheet)))
    {
        return Ok(());
    }
    if batch.changes.iter().all(|change| matches!(change, Change::Model(ModelChange::FitPivotColumns { .. }))) {
        return Ok(());
    }
    let [Change::Model(change)] = batch.changes.as_slice() else {
        return if batch.changes.iter().any(|change| matches!(change, Change::Model(_))) {
            Err(unsupported())
        } else {
            Ok(())
        };
    };
    let key = |sheet: Sheet, at: Key| Key(sheet.0, sheet.1, at.2, at.3);
    let areas_on_sheet = |sheet, areas: &[Area]| -> Result<Vec<Area>, Refusal> {
        if areas.iter().any(|Area(a, b)| Sheet(a.0, a.1) != source || Sheet(b.0, b.1) != source) {
            return Err(Refusal::StaleSelection);
        }
        Ok(areas.iter().map(|Area(a, b)| Area(key(sheet, *a), key(sheet, *b))).collect())
    };
    let border = grouped_border_format(change);
    let change = border.as_ref().unwrap_or(change);
    if let ModelChange::PasteCopied { to, .. } = change
        && !matches!(&selection.target, SourceRef::Cells { areas, .. } if areas.as_slice() == [*to])
    {
        return Err(Refusal::StaleSelection);
    }
    if let ModelChange::FormatCells { areas, format } = change {
        if submission != Submission::Direct {
            return Err(unsupported());
        }
        if !matches!(&selection.target, SourceRef::Cells { areas: confirmed, .. } if confirmed == areas) {
            return Err(Refusal::StaleSelection);
        }
        // Merging plans each sheet by its own merged cells and contents.
        if format.merge.is_some() {
            batch.changes = selection.grouped.iter().map(|&sheet| Ok(Change::Model(ModelChange::FormatCells {
                areas: areas_on_sheet(sheet, areas)?, format: format.clone(),
            }))).collect::<Result<_, Refusal>>()?;
            return Ok(());
        }
        // All members must patch the same style table. Keep the explicit rectangles
        // in one change so recovery can replay it without the original tab selection.
        let mut selected = Vec::new();
        for &sheet in &selection.grouped {
            selected.extend(areas_on_sheet(sheet, areas)?);
        }
        batch.changes = vec![Change::Model(ModelChange::FormatCells { areas: selected, format: format.clone() })];
        return Ok(());
    }
    // One change fills them all from the active worksheet.
    if let ModelChange::FillAcross { areas, what, .. } = change {
        let change = ModelChange::FillAcross { areas: areas.clone(), sheets: selection.grouped.clone(), what: *what };
        batch.changes = vec![Change::Model(change)];
        return Ok(());
    }
    if let ModelChange::StepIndent { areas, more } = change {
        let mut selected = Vec::new();
        for &sheet in &selection.grouped {
            selected.extend(areas_on_sheet(sheet, areas)?);
        }
        batch.changes = vec![Change::Model(ModelChange::StepIndent { areas: selected, more: *more })];
        return Ok(());
    }
    if let Some(repeated) = selection.grouped.iter().map(|&sheet| repeated_on(change, source, sheet)).collect::<Option<Vec<_>>>() {
        batch.changes = repeated.into_iter().map(Change::Model).collect();
        return Ok(());
    }
    let mut changes = Vec::new();
    for &sheet in &selection.grouped {
        let edit = match change {
            ModelChange::Enter { at, text, over } if submission == Submission::Draft && *at == active => {
                ModelChange::Enter { at: key(sheet, *at), text: text.clone(), over: *over }
            }
            ModelChange::EnterSelection { at, areas, text, over } if submission == Submission::Draft && *at == active => {
                ModelChange::EnterSelection { at: key(sheet, *at), areas: areas_on_sheet(sheet, areas)?, text: text.clone(), over: *over }
            }
            ModelChange::EnterLiteral { at, areas, value } if submission == Submission::Draft && *at == active => {
                ModelChange::EnterLiteral { at: key(sheet, *at), areas: areas_on_sheet(sheet, areas)?, value: value.clone() }
            }
            ModelChange::ClearContents { areas } if submission == Submission::Direct => {
                ModelChange::ClearContents { areas: areas_on_sheet(sheet, areas)? }
            }
            ModelChange::PasteCopied { copy, to, contents } if submission == Submission::Direct => {
                ModelChange::PasteCopied { copy: *copy, to: Area(key(sheet, to.0), key(sheet, to.1)), contents: *contents }
            }
            // The color goes to every selected tab; the dialog names the active one.
            ModelChange::SetTabColor { sheet: at, color } if submission == Submission::Direct && *at == source => {
                ModelChange::SetTabColor { sheet, color: color.clone() }
            }
            _ => return Err(unsupported()),
        };
        changes.push(Change::Model(edit));
    }
    batch.changes = changes;
    Ok(())
}

/// A change of `source`'s rows, columns or cells, as it stands on another sheet of the group: Excel repeats
/// these on every selected worksheet. `None` for any other change, or one that names other cells.
fn repeated_on(change: &ModelChange, source: Sheet, sheet: Sheet) -> Option<ModelChange> {
    let area = |area: &Area| {
        let on = |at: Key| (Sheet(at.0, at.1) == source).then_some(Key(sheet.0, sheet.1, at.2, at.3));
        Some(Area(on(area.0)?, on(area.1)?))
    };
    let areas = |areas: &[Area]| areas.iter().map(area).collect::<Option<Vec<_>>>();
    let mut repeated = change.clone();
    match &mut repeated {
        ModelChange::InsertCells { selected, .. }
        | ModelChange::DeleteCells { selected, .. }
        | ModelChange::FillRange { selected, .. }
        | ModelChange::FillSeries { selected, .. }
        | ModelChange::FlashFill { selected } => *selected = area(selected)?,
        ModelChange::ExtendFill { from, to, .. } | ModelChange::MoveRange { from, to, .. } | ModelChange::ExtendFillWithChoice { from, to, .. } => {
            (*from, *to) = (area(from)?, area(to)?);
        }
        ModelChange::MergeAcross { areas: selected } | ModelChange::Clear { areas: selected, .. }
        | ModelChange::Checkboxes { areas: selected, .. } => *selected = areas(selected)?,
        ModelChange::SetRowsHidden { sheet: at, .. }
        | ModelChange::SetColumnsHidden { sheet: at, .. }
        | ModelChange::SetAxisSize { sheet: at, .. }
        | ModelChange::DefaultColumnWidth { sheet: at, .. }
        | ModelChange::GroupBands { sheet: at, .. }
        | ModelChange::OutlineDetail { sheet: at, .. }
        | ModelChange::OutlineLevel { sheet: at, .. } if *at == source => *at = sheet,
        // The print area, titles and page breaks name cells of one sheet: Excel does not offer them for a group.
        ModelChange::PageSetup { sheet: at, settings } if *at == source && settings.print_area.is_none()
            && settings.print_titles.is_none() && settings.row_breaks.is_none() && settings.column_breaks.is_none() =>
        {
            *at = sheet;
        }
        _ => return None,
    }
    Some(repeated)
}

pub fn cell_source(at: Key) -> SourceRef {
    SourceRef::Cells {
        sheet: Sheet(at.0, at.1),
        areas: vec![Area(at, at)],
    }
}

/// What Excel says when a password does not unprotect.
const WRONG_PASSWORD: &str = "The password you supplied is not correct. Verify that the CAPS LOCK key is off and be sure to use \
                              the correct capitalization.";

/// A refusal in the words the Strip shows.
pub fn refusal_text(reason: Refusal) -> String {
    match reason {
        Refusal::Excel { reason }
        | Refusal::Invalid { reason }
        | Refusal::Validation { reason, .. }
        | Refusal::Transport(reason)
        | Refusal::Irreversible { reason } => reason,
        Refusal::Conflict { .. } => {
            "The workbook changed. Check the cell and start the edit again.".into()
        }
        Refusal::StaleSelection => "The selection changed during this edit.".into(),
        Refusal::ReadOnly => "This workbook is read-only.".into(),
        Refusal::Protected(_) => {
            "The cell or chart you're trying to change is on a protected sheet. To make a change, unprotect the sheet. You might be requested to enter a password.".into()
        }
        Refusal::NotModelled { what, owner } => {
            // A caption that ends in dots names a command that asks for more.
            format!("{} is unavailable ({owner})", what.trim_end_matches("..."))
        },
        Refusal::OverBudget { .. } => "Choose a smaller worksheet area.".into(),
        Refusal::SchemaMismatch { .. } | Refusal::HelloRequired { .. } | Refusal::ContractMismatch { .. } => {
            "This page and DNA Calc are different versions. Reload the page.".into()
        }
        Refusal::NotNegotiated { what, .. } => format!("{what} is not available on this connection."),
        Refusal::PasswordNeeded => "This protection has a password. Enter it to go on.".into(),
        Refusal::WrongPassword => WRONG_PASSWORD.into(),
        Refusal::SurfaceRefused { .. } => "That prompt is no longer waiting for an answer.".into(),
        reason => format!("{reason:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::query::{CalcActivity, CalcMode, CalcState, CalcStatus};
    use calc_skin::{CalcGeneration, Coverage, Event, SelectionCause, Update};

    const A1: Key = Key(0, 0, 1, 1);
    const B2: Key = Key(0, 0, 2, 2);

    fn stamp(workbook: u64, model: u64) -> Stamp {
        Stamp {
            workbook: WorkbookId(workbook),
            model: Revision(model),
            view: Revision(0),
            calc: CalcGeneration(0),
        }
    }

    fn selection(seq: u64, at: Key) -> Selection {
        Selection {
            seq,
            target: cell_source(at),
            active: Some(at),
            grouped: Vec::new(),
            item: None,
        }
    }

    fn frame(stamp: Stamp, events: Vec<Event>, updates: Vec<Update>) -> Packet {
        Packet {
            envelope: Envelope::new(
                0,
                Message::Frame(Frame {
                    stamp,
                    events,
                    updates,
                }),
            ),
            bytes: None,
        }
    }

    fn reply(request: u64, reply: WorkbookReply) -> Packet {
        Packet {
            envelope: Envelope::new(request, Message::WorkbookReply(reply)),
            bytes: None,
        }
    }

    fn failure(request: u64, reason: Refusal) -> Packet {
        Packet {
            envelope: Envelope::new(request, Message::Failure(reason)),
            bytes: None,
        }
    }

    /// A client its host has already welcomed at this build's version, so request numbers start at 1.
    fn agreed() -> Client {
        let Offer { major, minor, features } = Offer::current();
        Client { link: Link::Agreed(Offer::current().agree(major, minor, &features).unwrap()), ..Client::default() }
    }

    fn welcome(request: u64, minor: u32, features: &[&str], incarnation: u64) -> Packet {
        reply(request, WorkbookReply::Welcome {
            major: 1,
            minor,
            features: features.iter().map(|name| (*name).to_owned()).collect(),
            capabilities: Capabilities {
                origin: Some(calc_skin::Origin::User { view: calc_skin::ViewId("classic".into()) }),
                write: Some(calc_skin::WritePolicy::Commit),
                ..Capabilities::default()
            },
            incarnation,
            window: 1,
        })
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_first_request_sends_a_hello_and_the_rest_wait_for_the_welcome() {
        let mut client = Client::default();
        let calc = client.watch(query::CalcState);
        client.report_scroll(Sheet(0, 0), 40, 3);
        let first = sent(&mut client);
        let Offer { major, minor, features } = Offer::current();
        assert_eq!(first, [(1, WorkbookRequest::Hello { major, minor, features })]);
        assert_eq!(client.link(), &Link::Greeting(1));
        assert!(sent(&mut client).is_empty());

        // A Welcome for another request number is not this Hello's.
        client.deliver(welcome(9, 0, &[], 5));
        assert!(sent(&mut client).is_empty());

        // A newer host's Welcome carries a field this client does not know.
        let mut newer = serde_json::to_value(welcome(1, 0, &[], 5).envelope).unwrap();
        newer["message"]["WorkbookReply"]["Welcome"]["motd"] = "hello".into();
        newer["message"]["WorkbookReply"]["Welcome"]["capabilities"]["touch"] = true.into();
        let packet = calc_skin::decode(newer.to_string().as_bytes(), None).unwrap();
        client.deliver(packet);
        assert_eq!(client.agreement().map(|agreed| (agreed.major, agreed.minor)), Some((1, 0)));
        assert_eq!((client.incarnation(), client.window()), (Some(5), Some(1)));
        assert_eq!(client.capabilities().unwrap().write, Some(calc_skin::WritePolicy::Commit));
        let rest = sent(&mut client);
        assert!(matches!(rest[0], (2, WorkbookRequest::Watch { query: WorkbookQuery::CalcState, .. })));
        assert!(matches!(rest[1], (3, WorkbookRequest::ReportScroll { row: 40, .. })));
        client.deliver(reply(2, WorkbookReply::Watching(WatchId(7))));
        assert!(matches!(client.read(calc), Live::Loading));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_refused_hello_answers_what_waited_and_sends_nothing_more() {
        for (refusal, expected) in [
            // The host speaks another major.
            (failure(1, Refusal::ContractMismatch { expected: 2, received: 1 }), Refusal::ContractMismatch { expected: 2, received: 1 }),
            // A host from before the contract cannot decode a Hello and answers without a request number.
            (failure(0, Refusal::Transport("unknown variant `Hello`".into())), Refusal::ContractMismatch { expected: 1, received: 0 }),
        ] {
            let mut client = Client::default();
            let answered = std::rc::Rc::new(std::cell::RefCell::new(None));
            let seen = answered.clone();
            client.ask_once(query::CalcState, move |result| *seen.borrow_mut() = Some(result.map(|_| ())));
            assert_eq!(sent(&mut client).len(), 1);
            let changes = client.deliver(refusal);
            assert!(changes.notice);
            assert_eq!(client.link(), &Link::Refused(expected.clone()));
            assert!(expected.offers_reload());
            assert_eq!(client.notice(), "This page and DNA Calc are different versions. Reload the page.");
            client.take_completions().into_iter().for_each(|complete| complete());
            assert_eq!(answered.borrow_mut().take(), Some(Err(expected.clone())));

            // Nothing is sent to a host the client has no agreement with.
            client.open("Book.xlsx".into(), vec![1]);
            client.run(Operation::Undo, None);
            assert!(sent(&mut client).is_empty());
            client.settle();
            assert_eq!(client.last_refusal(), Some(&expected));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_welcome_from_another_major_is_refused_by_the_client_too() {
        let mut client = Client::default();
        client.report_scroll(Sheet(0, 0), 2, 2);
        sent(&mut client);
        let mut other = welcome(1, 0, &[], 5);
        if let Message::WorkbookReply(WorkbookReply::Welcome { major, .. }) = &mut other.envelope.message {
            *major = 2;
        }
        client.deliver(other);
        assert_eq!(client.link(), &Link::Refused(Refusal::ContractMismatch { expected: 1, received: 2 }));
        assert!(sent(&mut client).is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_older_and_a_newer_side_settle_on_what_both_speak() {
        // A newer page (1.4 with two features) on an older host (1.2 with one of them and one of its own).
        let mut client = Client::default();
        client.set_offer(Offer { major: 1, minor: 4, features: vec!["surfaces".into(), "ink".into()] });
        client.report_scroll(Sheet(0, 0), 2, 2);
        assert_eq!(
            sent(&mut client),
            [(1, WorkbookRequest::Hello { major: 1, minor: 4, features: vec!["surfaces".into(), "ink".into()] })]
        );
        client.deliver(welcome(1, 2, &["ink", "arrangements"], 5));
        let agreed = client.agreement().unwrap();
        assert_eq!((agreed.minor, agreed.features.as_slice()), (2, &["ink".to_owned()][..]));
        assert_eq!(sent(&mut client).len(), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_reconnect_answers_what_was_in_flight_says_hello_again_and_watches_again() {
        let mut client = opened();
        let calc = client.watch(query::CalcState);
        let dropped = client.watch(query::CalcState);
        client.deliver(reply(1, WorkbookReply::Watching(WatchId(4))));
        client.unwatch(dropped);
        let lost = std::rc::Rc::new(std::cell::RefCell::new(None));
        let seen = lost.clone();
        client.ask_scroll(Sheet(0, 0), move |scroll| *seen.borrow_mut() = Some(scroll));
        sent(&mut client);

        let changes = client.reconnect();
        assert!(changes.watches.contains(&calc.key()));
        client.take_completions().into_iter().for_each(|complete| complete());
        assert_eq!(lost.borrow_mut().take(), Some(None));
        assert!(matches!(client.read(calc), Live::Loading));
        let hello = sent(&mut client);
        assert!(matches!(hello[..], [(4, WorkbookRequest::Hello { .. })]));

        // The same runtime: what the client knew of the workbook stands.
        client.deliver(welcome(4, 0, &[], 5));
        assert_eq!(client.stamp(), Some(stamp(1, 0)));
        let again = sent(&mut client);
        assert!(matches!(again[..], [(5, WorkbookRequest::Watch { query: WorkbookQuery::CalcState, .. })]));
        // An answer to a request of the lost connection is nobody's.
        assert!(client.deliver(reply(2, WorkbookReply::Watching(WatchId(9)))).is_empty());
        client.deliver(reply(5, WorkbookReply::Watching(WatchId(1))));
        assert!(sent(&mut client).is_empty());

        // Another runtime: its stamps start over, so the old ones must not make its frames look stale.
        client.reconnect();
        sent(&mut client);
        let changes = client.deliver(welcome(6, 0, &[], 6));
        assert!(changes.stamp && changes.selection);
        assert_eq!((client.stamp(), client.incarnation()), (None, Some(6)));
    }

    /// The requests the client queued, with their request numbers.
    fn sent(client: &mut Client) -> Vec<(u64, WorkbookRequest)> {
        client
            .take_outbox()
            .into_iter()
            .map(|packet| match packet.envelope.message {
                Message::WorkbookRequest(request) => (packet.envelope.request, request),
                other => panic!("the client sent {other:?}"),
            })
            .collect()
    }

    /// A client on workbook 1 with the host's selection at A1.
    fn opened() -> Client {
        let mut client = agreed();
        client.deliver(frame(
            stamp(1, 0),
            vec![Event::Selection {
                selection: selection(1, A1),
                cause: SelectionCause::Open,
            }],
            Vec::new(),
        ));
        client
    }

    fn preview(warnings: &[&str], refusal: Option<Refusal>) -> WorkbookReply {
        WorkbookReply::Preview(Preview {
            base: stamp(1, 0),
            writes: Vec::new(),
            properties: Vec::new(),
            effects: Vec::new(),
            presentation: Vec::new(),
            warnings: warnings.iter().map(|w| (*w).to_owned()).collect(),
            refusal,
        })
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_coi23__a_watch_that_the_host_turns_down_says_so() {
        let mut client = opened();
        let calc = client.watch(CalcState);
        let request = sent(&mut client)[0].0;
        let reason = Refusal::Transport("Too many workbook watches".into());
        let changes = client.deliver(failure(request, reason.clone()));
        assert!(changes.watches.contains(&calc.key()));
        assert_eq!(client.read(calc), Live::Refused(reason));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_watch_reads_its_typed_answer_and_reports_only_its_own_changes() {
        let mut client = opened();
        let calc = client.watch(CalcState);
        let other = client.watch(query::History);
        let requests = sent(&mut client);
        assert!(matches!(
            requests[0].1,
            WorkbookRequest::Watch {
                query: calc_skin::WorkbookQuery::CalcState,
                ..
            }
        ));
        assert_eq!(client.read(calc), Live::Loading);
        client.deliver(reply(requests[0].0, WorkbookReply::Watching(WatchId(7))));
        client.deliver(reply(requests[1].0, WorkbookReply::Watching(WatchId(8))));
        let status = CalcStatus {
            mode: CalcMode::Automatic,
            activity: CalcActivity::Pending,
            circular: None,
            running: None,
        };
        let changes = client.deliver(frame(
            stamp(1, 0),
            Vec::new(),
            vec![Update::Ready {
                watch: WatchId(7),
                coverage: Coverage::Complete,
                body: CalcState::encode(&status).unwrap(),
            }],
        ));
        assert_eq!(changes.watches, BTreeSet::from([calc.key()]));
        assert!(!changes.selection && !changes.stamp);
        assert!(matches!(client.read(calc), Live::Ready(answer) if answer.body == status));
        assert_eq!(client.read(other), Live::Loading);

        // A body of the wrong shape is a refusal, never a default value.
        client.deliver(frame(
            stamp(1, 0),
            Vec::new(),
            vec![Update::Ready {
                watch: WatchId(8),
                coverage: Coverage::Complete,
                body: serde_json::json!({"mode": "Manual"}),
            }],
        ));
        assert!(matches!(client.read(other), Live::Refused(Refusal::Transport(_))));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_watch_dropped_before_the_host_names_it_is_unwatched_when_it_does() {
        let mut client = opened();
        let early = client.watch(CalcState);
        let request = sent(&mut client)[0].0;
        client.unwatch(early);
        assert!(sent(&mut client).is_empty());
        client.deliver(reply(request, WorkbookReply::Watching(WatchId(3))));
        assert_eq!(
            sent(&mut client)
                .into_iter()
                .map(|(_, r)| r)
                .collect::<Vec<_>>(),
            [WorkbookRequest::Unwatch(WatchId(3))]
        );
        assert_eq!(client.read(early), Live::Loading);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn status_and_the_copy_mark_tell_a_clear_from_no_update_and_end_with_their_owner() {
        let mark = |copy| CopyMarkArea { sheet: Sheet(0, 0), top: 2, left: 2, bottom: 3, right: 3, cut: false, copy, elsewhere: false };
        let mut client = opened();
        let told = client.deliver(frame(
            stamp(1, 0),
            vec![Event::StatusBar { text: Some("Working".into()) }, Event::CopyMark { mark: Some(mark(None)) }],
            vec![],
        ));
        assert!(told.status && told.copy_mark && !told.selection && !told.notice);
        assert_eq!((client.application_status(), client.copy_mark()), (Some("Working"), Some(mark(None))));
        // A frame that says nothing of them changes nothing.
        let quiet = client.deliver(frame(stamp(1, 1), vec![], vec![]));
        assert!(!quiet.status && !quiet.copy_mark);
        assert_eq!((client.application_status(), client.copy_mark()), (Some("Working"), Some(mark(None))));
        // The last event of a frame counts, and a clear is an update.
        let cleared = client.deliver(frame(
            stamp(1, 1),
            vec![Event::StatusBar { text: Some("Almost".into()) }, Event::StatusBar { text: None }, Event::CopyMark { mark: None }],
            vec![],
        ));
        assert!(cleared.status && cleared.copy_mark);
        assert_eq!((client.application_status(), client.copy_mark()), (None, None));

        // Another workbook in the same application takes the mark away and leaves the status.
        client.deliver(frame(
            stamp(1, 1),
            vec![Event::StatusBar { text: Some("Loading".into()) }, Event::CopyMark { mark: Some(mark(Some(4))) }],
            vec![],
        ));
        assert!(client.deliver(frame(stamp(2, 0), vec![], vec![])).copy_mark);
        assert_eq!((client.application_status(), client.copy_mark()), (Some("Loading"), None));

        // Another application has its own.
        client.watch(query::CalcState);
        for (incarnation, told) in [(5, false), (5, false), (99, true)] {
            assert_eq!(client.application_status(), Some("Loading"));
            client.reconnect();
            let hello = sent(&mut client)[0].0;
            assert_eq!(client.deliver(welcome(hello, 0, &[], incarnation)).status, told);
        }
        assert_eq!(client.application_status(), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_page_control_does_not_depend_on_the_selection() {
        let bound = || calc_skin::Bound {
            anchor: calc_skin::AnchorId(std::num::NonZeroU128::MIN),
            address: "A1".into(),
        };
        let count = Change::Model(ModelChange::IncrementBound { bound: bound() });
        let clear = Change::Model(ModelChange::ClearContents { areas: vec![Area(A1, A1)] });
        for (changes, seq) in [(vec![count.clone()], None), (vec![count, clear], Some(1))] {
            let mut client = opened();
            client.submit(Batch {
                id: String::new(),
                workbook: Some(WorkbookId(1)),
                base: Some(Revision(0)),
                expects: Vec::new(),
                selection_seq: None,
                label: None,
                changes,
            });
            let (_, request) = sent(&mut client).pop().unwrap();
            let WorkbookRequest::Preview { batch, .. } = request else { panic!("expected a preview") };
            assert_eq!(batch.selection_seq, seq);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_clean_edit_previews_then_commits_and_keeps_the_draft_when_refused() {
        let mut client = opened();
        let changes = client.begin_edit(A1, Some("=21*2".into()), "old");
        assert!(changes.typed);
        assert!(changes.edit && !changes.selection);
        assert_eq!(client.mode(), InputMode::Enter);
        assert!(!client.edit_text("=21*2+0".into()).typed, "only the first of an entry");
        assert!(!client.changing());
        client.commit_edit();
        assert_eq!(client.seam(), &Seam::Previewing);
        assert!(client.changing());
        let (request, preview_request) = sent(&mut client).pop().unwrap();
        let WorkbookRequest::Preview { batch, depth } = preview_request else {
            panic!("expected a preview")
        };
        assert_eq!(depth, PreviewDepth::WritesOnly);
        assert_eq!(batch.selection_seq, Some(1));
        assert_eq!(batch.base, Some(Revision(0)));
        assert_eq!(batch.expects, [cell_source(A1)]);
        // A second Enter while the host works changes nothing.
        assert!(client.commit_edit().is_empty());
        assert!(client.cancel().is_empty());

        client.deliver(reply(request, preview(&[], None)));
        assert_eq!(client.seam(), &Seam::Committing);
        assert!(client.changing());
        let (request, commit) = sent(&mut client).pop().unwrap();
        assert_eq!(commit, WorkbookRequest::Commit(batch));
        let changes = client.deliver(failure(request, Refusal::ReadOnly));
        assert!(changes.seam && changes.notice && !changes.edit);
        assert_eq!(client.notice(), "This workbook is read-only.");
        assert_eq!(client.edit().unwrap().text, "=21*2+0");

        client.commit_edit();
        let request = sent(&mut client).pop().unwrap().0;
        client.deliver(reply(request, preview(&[], None)));
        let request = sent(&mut client).pop().unwrap().0;
        let changes = client.deliver(reply(request, WorkbookReply::Stamp(stamp(1, 1))));
        assert!(changes.edit && changes.seam);
        assert!(client.edit().is_none());
        assert_eq!((client.seam(), client.notice()), (&Seam::Idle, ""));
        assert!(!client.changing());
        assert_eq!(client.mode(), InputMode::Ready);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_preview_with_warnings_waits_for_the_person() {
        let mut client = opened();
        client.begin_edit(A1, None, "=A2");
        assert_eq!(client.mode(), InputMode::Edit);
        assert_eq!(client.edit().unwrap().text, "=A2");
        client.commit_edit();
        let request = sent(&mut client).pop().unwrap().0;
        client.deliver(reply(request, preview(&["Closes a cycle"], None)));
        assert!(matches!(client.seam(), Seam::Review(p) if p.warnings == ["Closes a cycle"]));
        assert!(sent(&mut client).is_empty(), "nothing commits unasked");
        // Another text is another entry, with a preview of its own. The same one again is a yes.
        client.edit_text("=A3".into());
        assert_eq!(client.seam(), &Seam::Idle);
        client.commit_edit();
        let request = sent(&mut client).pop().unwrap().0;
        client.deliver(reply(request, preview(&["Closes a cycle"], None)));
        client.commit_edit();
        assert!(matches!(
            sent(&mut client).pop().unwrap().1,
            WorkbookRequest::Commit(_)
        ));

        // A refusal inside the preview ends the attempt and keeps the draft.
        let mut client = opened();
        client.begin_edit(A1, Some("x".into()), "");
        client.commit_edit();
        let request = sent(&mut client).pop().unwrap().0;
        client.deliver(reply(request, preview(&[], Some(Refusal::ReadOnly))));
        assert_eq!(client.seam(), &Seam::Idle);
        assert!(client.edit().is_some());
        // Esc drops it.
        assert!(client.cancel().edit);
        assert!(client.edit().is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_entry_says_whether_it_was_typed_over_the_cell() {
        let entered = |begin: &dyn Fn(&mut Client)| {
            let mut client = opened();
            begin(&mut client);
            client.commit_edit();
            let request = sent(&mut client).pop().unwrap().1;
            let WorkbookRequest::Preview { batch, .. } = request else { panic!("{request:?}") };
            let [Change::Model(ModelChange::Enter { over, .. })] = batch.changes.as_slice() else { panic!("{batch:?}") };
            *over
        };
        assert!(entered(&|client| {
            client.begin_edit(A1, Some("7".into()), "");
            client.edit_text("75".into());
        }));
        // F2, the formula bar, and a draft that got its percent sign there.
        assert!(!entered(&|client| {
            client.begin_edit(A1, None, "50%");
            client.edit_text("7".into());
        }));
        assert!(!entered(&|client| { client.begin_formula_bar_edit(A1, "7".into()); }));
        assert!(!entered(&|client| {
            client.begin_edit(A1, Some("7".into()), "");
            client.edit_completed_text("7%".into());
        }));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_settled_scroll_is_reported_once_with_a_rising_sequence() {
        let mut client = opened();
        let sheet = Sheet(0, 0);
        client.report_scroll(sheet, 40, 3);
        client.report_scroll(sheet, 40, 3);
        client.report_scroll(sheet, 80, 3);
        // The report names its workbook: another one may be open when it arrives.
        let workbook = client.stamp().map(|stamp| stamp.workbook);
        assert!(workbook.is_some());
        let sent: Vec<_> = sent(&mut client).into_iter().map(|(_, request)| request).collect();
        assert_eq!(
            sent,
            vec![
                WorkbookRequest::ReportScroll { sheet, row: 40, column: 3, client_seq: 1, workbook },
                WorkbookRequest::ReportScroll { sheet, row: 80, column: 3, client_seq: 2, workbook },
            ]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_reloaded_page_asks_where_its_window_was_scrolled_and_restores_it() {
        let mut client = opened();
        let sheet = Sheet(0, 0);
        let got = std::rc::Rc::new(std::cell::Cell::new(None));
        let slot = got.clone();
        client.ask_scroll(sheet, move |at| slot.set(at));
        let (request, message) = sent(&mut client).pop().unwrap();
        assert_eq!(message, WorkbookRequest::AskScroll { sheet });
        client.deliver(reply(request, WorkbookReply::Scroll { sheet, row: 40, column: 3, zoom: 125 }));
        for done in client.take_completions() {
            done();
        }
        assert_eq!(got.get(), Some((40, 3, 125)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn external_paste_checks_the_echoed_range_and_group_and_keeps_tool_writes_separate() {
        let group = vec![Sheet(0, 0), Sheet(1, 0)];
        let batch = Batch {
            id: String::new(),
            workbook: Some(WorkbookId(1)),
            base: Some(Revision(0)),
            expects: Vec::new(),
            selection_seq: None,
            label: Some("Paste".into()),
            changes: vec![Change::Model(ModelChange::Enter { at: A1, text: "7".into(), over: false })],
        };
        for changed_group in [false, true] {
            let mut client = opened();
            client.group_worksheets(group.clone());
            let (select, _) = sent(&mut client).pop().unwrap();
            client.paste_external(batch.clone(), Area(A1, A1));
            assert_eq!(client.seam(), &Seam::Queued);
            client.deliver(reply(select, WorkbookReply::Accepted));
            let mut echoed = selection(2, A1);
            if !changed_group {
                echoed.grouped.clone_from(&group);
                echoed.target = SourceRef::Cells { sheet: group[0], areas: vec![Area(A1, B2)] };
            }
            client.deliver(frame(stamp(1, 0), vec![Event::Selection {
                selection: echoed, cause: SelectionCause::ClientEcho { client_seq: 1 },
            }], Vec::new()));
            assert_eq!(client.seam(), &Seam::Idle);
            assert_eq!(client.last_refusal, Some(Refusal::StaleSelection));
            assert!(sent(&mut client).is_empty());
            if !changed_group {
                // Even with the same label and cell, a direct edit is not a clipboard event.
                client.submit(batch.clone());
                assert!(matches!(client.last_refusal, Some(Refusal::NotModelled { .. })));
                assert!(sent(&mut client).is_empty());
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn external_paste_limits_the_combined_destination_before_copying_fields() {
        let mut client = opened();
        let mut selected = selection(2, A1);
        selected.grouped = (0..501).map(|i| Sheet(i, 0)).collect();
        client.deliver(frame(stamp(1, 0), vec![Event::Selection {
            selection: selected, cause: SelectionCause::Open,
        }], Vec::new()));
        let batch = Batch {
            id: String::new(),
            workbook: Some(WorkbookId(1)),
            base: Some(Revision(0)),
            expects: Vec::new(),
            selection_seq: None,
            label: None,
            changes: (1..=500).map(|row| Change::Model(ModelChange::Enter {
                at: Key(0, 0, row, 1), text: "7".into(),
                over: false,
            })).collect(),
        };
        client.paste_external(batch, Area(A1, A1));
        assert!(matches!(&client.last_refusal,
            Some(Refusal::Invalid { reason }) if reason.contains("250,500") && reason.contains("250,000")));
        assert!(sent(&mut client).is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_group_change_before_the_echo_cannot_retarget_an_entry_or_delete() {
        for draft in [false, true] {
            let mut client = opened();
            client.group_worksheets(vec![Sheet(0, 0), Sheet(1, 0)]);
            let (select, _) = sent(&mut client).pop().unwrap();
            if draft {
                client.begin_edit(A1, Some("7".into()), "");
                client.commit_edit();
            } else {
                client.submit(Batch {
                    id: String::new(),
                    workbook: Some(WorkbookId(1)),
                    base: Some(Revision(0)),
                    expects: vec![cell_source(A1)],
                    selection_seq: None,
                    label: None,
                    changes: vec![Change::Model(ModelChange::ClearContents { areas: vec![Area(A1, A1)] })],
                });
            }
            assert_eq!(client.seam(), &Seam::Queued);
            client.deliver(reply(select, WorkbookReply::Accepted));
            client.deliver(frame(
                stamp(1, 0),
                vec![Event::Selection {
                    selection: selection(2, A1),
                    cause: SelectionCause::ClientEcho { client_seq: 1 },
                }],
                Vec::new(),
            ));
            assert!(sent(&mut client).is_empty(), "a stale group must never reach preview");
            assert_eq!(client.seam(), &Seam::Idle);
            assert_eq!(client.last_refusal, Some(Refusal::StaleSelection));
            assert_eq!(client.edit.is_some(), draft);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn enter_typed_ahead_of_the_selection_echo_waits_for_it_and_lands_on_that_cell() {
        let mut client = opened();
        client.select_cell(B2);
        let (select, _) = sent(&mut client).pop().unwrap();
        client.begin_edit(B2, Some("7".into()), "");
        client.commit_edit();
        assert_eq!(client.seam(), &Seam::Queued);
        assert!(sent(&mut client).is_empty(), "no preview before the echo");
        client.deliver(reply(select, WorkbookReply::Accepted));
        let changes = client.deliver(frame(
            stamp(1, 0),
            vec![Event::Selection {
                selection: selection(2, B2),
                cause: SelectionCause::ClientEcho { client_seq: 1 },
            }],
            Vec::new(),
        ));
        assert!(changes.seam);
        let (_, request) = sent(&mut client).pop().unwrap();
        assert!(matches!(
            request,
            WorkbookRequest::Preview { batch, .. } if batch.selection_seq == Some(2)
        ));

        // A macro moves the selection while the draft waits: the edit refuses, it does not land
        // on the macro's cell.
        let mut client = opened();
        client.select_cell(B2);
        sent(&mut client);
        client.begin_edit(B2, Some("7".into()), "");
        client.commit_edit();
        client.deliver(frame(
            stamp(1, 0),
            vec![Event::Selection {
                selection: selection(5, A1),
                cause: SelectionCause::Macro {
                    procedure: "Jump".into(),
                },
            }],
            Vec::new(),
        ));
        assert_eq!(client.seam(), &Seam::Idle);
        assert_eq!(client.notice(), "The selection changed during this edit.");
        assert!(sent(&mut client).is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn another_workbook_drops_the_draft_and_marks_every_watch() {
        let mut client = opened();
        let calc = client.watch(CalcState);
        let request = sent(&mut client)[0].0;
        client.deliver(reply(request, WorkbookReply::Watching(WatchId(1))));
        client.begin_edit(A1, Some("x".into()), "");
        assert!(client.open("b.xlsx".into(), vec![1]).notice);
        assert!(sent(&mut client).is_empty(), "an open never discards a draft");
        let changes = client.deliver(frame(stamp(2, 0), Vec::new(), Vec::new()));
        assert!(changes.edit && changes.stamp);
        assert_eq!(changes.watches, BTreeSet::from([calc.key()]));
        assert!(client.edit().is_none());
        assert_eq!(client.read(calc), Live::Loading);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_address_resolves_then_navigates_and_an_undo_reports_what_it_undid() {
        let mut client = opened();
        client.go_to("B2".into());
        let (request, _) = sent(&mut client).pop().unwrap();
        client.deliver(reply(
            request,
            WorkbookReply::Answer(Answer {
                stamp: stamp(1, 0),
                coverage: Coverage::Complete,
                body: serde_json::to_value(cell_source(B2)).unwrap(),
            }),
        ));
        assert_eq!(
            sent(&mut client).pop().unwrap().1,
            WorkbookRequest::Navigate(Target::Source(cell_source(B2)))
        );
        client.run(Operation::Undo, Some("Undid · Entered Sheet1!B2".into()));
        assert!(client.changing());
        let (request, _) = sent(&mut client).pop().unwrap();
        assert!(client.deliver(reply(request, WorkbookReply::Stamp(stamp(1, 2)))).notice);
        assert_eq!(client.notice(), "Undid · Entered Sheet1!B2");
        client.run(Operation::Redo, None);
        let (request, _) = sent(&mut client).pop().unwrap();
        client.deliver(failure(
            request,
            Refusal::Invalid {
                reason: "Nothing to redo".into(),
            },
        ));
        assert_eq!(client.notice(), "Nothing to redo");
    }

    fn surface_packet(message: SurfaceMessage) -> Packet {
        Packet { envelope: Envelope::new(0, Message::Surface(message)), bytes: None }
    }

    fn surface(id: u64, modal: bool, body: calc_skin::SurfaceBody) -> SurfaceRequest {
        SurfaceRequest {
            id: SurfaceId(id),
            parent: None,
            incarnation: 9,
            window: 1,
            workbook: WorkbookId(1),
            owner: calc_skin::SurfaceOwner::Application,
            revision: 1,
            modal,
            body,
        }
    }

    fn msgbox() -> calc_skin::SurfaceBody {
        calc_skin::SurfaceBody::Prompt(calc_skin::Prompt::MsgBox {
            title: None,
            text: "Go on?".into(),
            buttons: calc_skin::MsgBoxButtons::OkCancel,
            icon: None,
            default_button: 1,
            help: None,
        })
    }

    fn side_pane() -> calc_skin::SurfaceBody {
        calc_skin::SurfaceBody::Pane(calc_skin::Pane {
            instance: 1,
            provider: "acme".into(),
            title: "Prices".into(),
            side: calc_skin::PaneSide::Right,
            size: 300.0,
            content: calc_skin::ContentHandle("acme/prices".into()),
            visible: true,
            focus: false,
        })
    }

    type Answers = std::rc::Rc<std::cell::RefCell<Vec<Result<(), Refusal>>>>;

    fn run(client: &mut Client) {
        client.take_completions().into_iter().for_each(|complete| complete());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_prompt_reaches_the_presenter_during_an_edit_and_is_answered_once() {
        let mut client = opened();
        client.begin_edit(A1, Some("=1+".into()), "");
        sent(&mut client);
        let changes = client.deliver(surface_packet(SurfaceMessage::Open(surface(3, true, msgbox()))));
        assert!(changes.surfaces);
        assert!(client.edit().is_some(), "a prompt does not end the draft");
        assert_eq!(client.top_modal_surface().map(|surface| surface.id), Some(SurfaceId(3)));
        assert!(matches!(client.take_surface_messages()[..], [SurfaceMessage::Open(_)]));
        assert!(client.take_surface_messages().is_empty());

        let answers = Answers::default();
        let seen = answers.clone();
        // Text does not fit a MsgBox, nor a button it does not show: neither is sent.
        client.answer_surface(SurfaceId(3), SurfaceAnswer::Button(6), { let seen = seen.clone(); move |result| seen.borrow_mut().push(result) });
        client.answer_surface(SurfaceId(8), SurfaceAnswer::Button(1), { let seen = seen.clone(); move |result| seen.borrow_mut().push(result) });
        run(&mut client);
        assert_eq!(*answers.borrow(), [
            Err(Refusal::SurfaceRefused { id: SurfaceId(3), why: SurfaceFault::WrongType }),
            Err(Refusal::SurfaceRefused { id: SurfaceId(8), why: SurfaceFault::Unknown }),
        ]);
        assert!(sent(&mut client).is_empty());
        answers.borrow_mut().clear();

        client.answer_surface(SurfaceId(3), SurfaceAnswer::Button(1), { let seen = seen.clone(); move |result| seen.borrow_mut().push(result) });
        // A second click before the host has replied.
        client.answer_surface(SurfaceId(3), SurfaceAnswer::Button(2), { let seen = seen.clone(); move |result| seen.borrow_mut().push(result) });
        let requests = sent(&mut client);
        let [(request, WorkbookRequest::AnswerSurface { id: SurfaceId(3), incarnation: 9, revision: 1, answer: SurfaceAnswer::Button(1) })] = &requests[..] else {
            panic!("one answer, got {requests:?}");
        };
        run(&mut client);
        assert_eq!(*answers.borrow(), [Err(Refusal::SurfaceRefused { id: SurfaceId(3), why: SurfaceFault::Unknown })]);
        let changes = client.deliver(reply(*request, WorkbookReply::Accepted));
        assert!(changes.surfaces);
        run(&mut client);
        assert_eq!(answers.borrow().last(), Some(&Ok(())));
        assert_eq!(client.surfaces().count(), 0);
        assert!(client.edit().is_some());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_chosen_file_is_granted_to_an_open_prompt_and_a_written_one_goes_to_its_taker() {
        let mut client = opened();
        let prompt = calc_skin::SurfaceBody::FilePrompt(calc_skin::FilePrompt {
            kind: calc_skin::FileKind::Open,
            filters: Vec::new(),
            filter_index: 1,
            suggested_name: None,
            multi_select: false,
            title: None,
        });
        client.deliver(surface_packet(SurfaceMessage::Open(surface(3, true, prompt))));
        let granted = Rc::new(std::cell::RefCell::new(Vec::new()));
        for id in [3, 8] {
            let seen = granted.clone();
            client.grant_file(SurfaceId(id), "a.txt".into(), Some(b"one".to_vec()), move |file| seen.borrow_mut().push(file));
        }
        run(&mut client);
        assert_eq!(granted.take(), [Err(Refusal::SurfaceRefused { id: SurfaceId(8), why: SurfaceFault::Unknown })]);
        let packets = client.take_outbox();
        let [packet] = &packets[..] else { panic!("one grant, got {packets:?}") };
        assert_eq!(packet.bytes.as_deref(), Some(&b"one"[..]));
        assert!(matches!(&packet.envelope.message, Message::WorkbookRequest(WorkbookRequest::GrantFile { id: SurfaceId(3), incarnation: 9, revision: 1, name }) if name == "a.txt"));
        let file = GrantedFile { handle: "file-1".into(), name: "a.txt".into() };
        client.deliver(reply(packet.envelope.request, WorkbookReply::Granted(file.clone())));
        run(&mut client);
        assert_eq!(granted.take(), [Ok(file.clone())]);
        assert_eq!(client.surfaces().count(), 1, "the prompt waits for its answer");

        let written = Packet { envelope: Envelope::new(0, Message::FileWritten(file)), bytes: Some(b"two".to_vec()) };
        assert!(client.deliver(written.clone()).notice, "nobody takes files here");
        let taken = Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = taken.clone();
        client.on_written_file(move |name, bytes| seen.borrow_mut().push((name, bytes)));
        client.deliver(written);
        run(&mut client);
        assert_eq!(taken.take(), [("a.txt".to_owned(), b"two".to_vec())]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_standing_surface_is_patched_takes_input_and_ends_when_the_host_says_so() {
        let mut client = opened();
        client.deliver(surface_packet(SurfaceMessage::Open(surface(4, false, side_pane()))));
        assert!(client.top_modal_surface().is_none());
        let patch = calc_skin::SurfacePatch::Pane { title: Some("Prices (live)".into()), size: None, visible: None, focus: None };
        let update = SurfaceMessage::Update { id: SurfaceId(4), incarnation: 9, revision: 2, patch };
        assert!(client.deliver(surface_packet(update.clone())).surfaces);
        // The same update again, and one from another runtime, change nothing.
        assert!(!client.deliver(surface_packet(update.clone())).surfaces);
        let SurfaceMessage::Update { id, revision, patch, .. } = update else { unreachable!() };
        assert!(!client.deliver(surface_packet(SurfaceMessage::Update { id, incarnation: 10, revision: revision + 1, patch })).surfaces);
        let shown = client.surfaces().next().unwrap();
        assert!(matches!(&shown.body, calc_skin::SurfaceBody::Pane(pane) if pane.title == "Prices (live)" && shown.revision == 2));
        assert_eq!(client.take_surface_messages().len(), 2);

        // What the host posts to its page waits for that page alone.
        for (id, incarnation) in [(4, 9), (4, 10), (5, 9)] {
            let text = format!("{id} {incarnation}");
            client.deliver(surface_packet(SurfaceMessage::Posted { id: SurfaceId(id), incarnation, text }));
        }
        assert!(client.take_surface_messages().is_empty());
        assert_eq!(client.take_pane_posts(SurfaceId(4)), ["4 9"]);
        assert!(client.take_pane_posts(SurfaceId(4)).is_empty() && client.take_pane_posts(SurfaceId(5)).is_empty());

        // A pane has no one answer; its input carries the revision the page last saw.
        let answers = Answers::default();
        let seen = answers.clone();
        client.answer_surface(SurfaceId(4), SurfaceAnswer::Closed, { let seen = seen.clone(); move |result| seen.borrow_mut().push(result) });
        client.surface_input(SurfaceId(4), SurfaceInput::Pane(calc_skin::PaneOutcome::Resized { size: 280.0 }), { let seen = seen.clone(); move |result| seen.borrow_mut().push(result) });
        let requests = sent(&mut client);
        let [(request, WorkbookRequest::SurfaceInput { id: SurfaceId(4), incarnation: 9, revision: 2, .. })] = &requests[..] else {
            panic!("one input, got {requests:?}");
        };
        client.deliver(reply(*request, WorkbookReply::Accepted));
        run(&mut client);
        assert_eq!(*answers.borrow(), [Err(Refusal::SurfaceRefused { id: SurfaceId(4), why: SurfaceFault::WrongType }), Ok(())]);
        assert_eq!(client.surfaces().count(), 1, "input that does not close leaves the pane open");

        // A cancel from another runtime is not for this surface; the host's own ends it.
        let cancel = |incarnation| SurfaceMessage::Cancel { id: SurfaceId(4), incarnation, revision: 2, reason: SurfaceEnd::ProviderUnloaded };
        assert!(!client.deliver(surface_packet(cancel(10))).surfaces);
        assert!(client.deliver(surface_packet(cancel(9))).surfaces);
        assert_eq!(client.surfaces().count(), 0);
        assert!(matches!(client.take_surface_messages()[..], [SurfaceMessage::Cancel { reason: SurfaceEnd::ProviderUnloaded, .. }]));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_lost_connection_ends_every_surface_and_a_late_answer_is_not_sent() {
        let mut client = opened();
        client.deliver(surface_packet(SurfaceMessage::Open(surface(3, true, msgbox()))));
        client.deliver(surface_packet(SurfaceMessage::Open(surface(4, false, side_pane()))));
        client.take_surface_messages();
        let answers = Answers::default();
        let seen = answers.clone();
        client.answer_surface(SurfaceId(3), SurfaceAnswer::Button(1), { let seen = seen.clone(); move |result| seen.borrow_mut().push(result) });
        sent(&mut client);

        assert!(client.reconnect().surfaces);
        run(&mut client);
        assert!(matches!(answers.borrow()[..], [Err(Refusal::Transport(_))]));
        let ended = client.take_surface_messages();
        assert_eq!(ended.len(), 2);
        assert!(ended.iter().all(|message| matches!(message, SurfaceMessage::Cancel { reason: SurfaceEnd::Disconnected, .. })));
        assert_eq!(client.surfaces().count(), 0);
        client.answer_surface(SurfaceId(3), SurfaceAnswer::Button(1), move |result| seen.borrow_mut().push(result));
        run(&mut client);
        assert_eq!(answers.borrow().last(), Some(&Err(Refusal::SurfaceRefused { id: SurfaceId(3), why: SurfaceFault::Unknown })));
        assert!(!sent(&mut client).iter().any(|(_, request)| matches!(request, WorkbookRequest::AnswerSurface { .. })));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_surface_request_is_never_sent_on_a_connection_that_did_not_agree_surfaces() {
        let mut client = Client::default();
        client.report_scroll(Sheet(0, 0), 1, 1);
        sent(&mut client);
        // The host is a 1.0 build, of the runtime the surface below names.
        client.deliver(welcome(1, 0, &[], 9));
        sent(&mut client);
        // A surface from such a host is outside what was agreed: the page shows nothing and answers nothing.
        assert!(!client.deliver(surface_packet(SurfaceMessage::Open(surface(3, true, msgbox())))).surfaces);
        assert_eq!(client.surfaces().count(), 0);
        assert!(client.take_surface_messages().is_empty());
        let answers = Answers::default();
        let seen = answers.clone();
        client.answer_surface(SurfaceId(3), SurfaceAnswer::Button(1), move |result| seen.borrow_mut().push(result));
        run(&mut client);
        assert_eq!(*answers.borrow(), [Err(Refusal::SurfaceRefused { id: SurfaceId(3), why: SurfaceFault::Unknown })]);
        assert!(sent(&mut client).is_empty());
    }
}
