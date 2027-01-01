//! The runtime's application commands and its one change feed (HOST_LAYERS 5.5, 5.6, dc-rnn68).
//!
//! `HostRuntime::execute_app(actor, command)` is the one place a `StatusBar`, `ScreenUpdating`, `DisplayAlerts`
//! or marked-copy change takes effect, whoever asks (a macro, a COM client, an XLL, a person). Each change is
//! published on the runtime's feed to every subscriber; a page connection, the COM face and an embedder are
//! subscribers of the same feed and none keeps a copy of the state. Names are provisional.
use super::exec::Actor;
use calc_object_model::AutoError;
use calc_object_model::geometry::ReferenceStyle;
use crate::automation::{HostRuntime, clipboard};
use calc_value::{GridArea, SheetId};
use crate::copy as calc_host_copy;
use std::{cell::Cell, cell::RefCell, rc::Rc};
use std::collections::VecDeque;

/// Excel's application mouse pointer (XlMousePointer).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum MousePointer {
    /// Let the current view decide the pointer.
    #[default]
    Default = -4143,
    /// Use the ordinary arrow.
    Arrow = 1,
    /// Use the busy pointer.
    Wait = 2,
    /// Use the text selection pointer.
    IBeam = 3,
}

/// A command on application state (HOST_LAYERS 5.5).
#[derive(Debug)]
pub enum AppCommand {
    /// `Application.StatusBar`: text, or `None` for the default status.
    SetStatusBar(Option<String>),
    /// `Application.Caption`: text, or `None` to restore the default.
    SetCaption(Option<calc_value::ExcelText>),
    /// `Application.ReferenceStyle`.
    SetReferenceStyle(ReferenceStyle),
    /// `Application.Cursor`.
    SetMousePointer(MousePointer),
    /// Set worksheet Focus Cell highlighting.
    SetFocusCell(bool),
    /// `Application.ScreenUpdating`.
    SetScreenUpdating(bool),
    /// `Application.DisplayAlerts`.
    SetDisplayAlerts(bool),
    /// Mark what `Range.Copy` or `Range.Cut` left on the clipboard (the marching ants).
    MarkCopy(MarkedCopy),
    /// `Application.CutCopyMode = False`, or a pasted cut: nothing is marked any more.
    ClearMark,
    /// Esc on the page: nothing is marked any more, and the page keeps its own copy to paste again.
    Unmark,
}

/// What a `Range.Copy` or `Range.Cut` left: the area marked and the snapshot a paste writes.
pub struct MarkedCopy {
    area: MarkedArea,
    clip: clipboard::Clip,
}

impl std::fmt::Debug for MarkedCopy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("MarkedCopy").field(&self.area).finish()
    }
}

impl MarkedCopy {
    /// What a page showing workbook `workbook` of the runtime copied or cut: one immutable snapshot per source
    /// sheet. The active sheet supplies the visible mark.
    pub fn from_page(
        workbook: u64,
        snapshots: Vec<calc_host_copy::CopySnapshot>,
        page: clipboard::PageCopy,
        cut: bool,
    ) -> Option<Self> {
        let area = snapshots.first()?.area();
        Some(Self::new(workbook, area, clipboard::Clip::from_page(snapshots, page, cut)))
    }

    pub(crate) fn new(workbook: u64, area: GridArea, clip: clipboard::Clip) -> Self {
        let area = MarkedArea {
            workbook,
            sheet: area.sheet(),
            top: area.first().row(),
            left: area.first().column(),
            bottom: area.last().row(),
            right: area.last().column(),
            cut: clip.is_cut(),
        };
        Self { area, clip }
    }
}

/// A copy or cut that a page put on the system clipboard, for the application's other pages to know it by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenCopy {
    /// The number its page gave it.
    pub id: u64,
    /// A name for its text, as the pages make it.
    pub text: String,
    /// Whether it was a cut, whose cells can be pasted once.
    pub cut: bool,
}

/// The marked area of a copy or cut, in 1-based rows and columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkedArea {
    /// The runtime's identity of the workbook that holds the sheet: sheet identities repeat between workbooks.
    pub workbook: u64,
    /// The sheet.
    pub sheet: SheetId,
    /// First row.
    pub top: u32,
    /// First column.
    pub left: u32,
    /// Last row.
    pub bottom: u32,
    /// Last column.
    pub right: u32,
    /// Whether it was a cut.
    pub cut: bool,
}

impl MarkedArea {
    /// The marked cells.
    pub fn area(&self) -> calc_value::GridArea {
        let corner = |row, column| calc_value::CellKey::new(self.sheet, row, column).expect("a marked cell");
        calc_value::GridArea::new(corner(self.top, self.left), corner(self.bottom, self.right)).expect("one sheet")
    }
}

/// One change of application state, as the feed carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuntimeEvent {
    /// The status bar text, or `None` for the default status.
    StatusBar(Option<String>),
    /// The main window's custom title, or `None` after restoring its default.
    Caption(Option<calc_value::ExcelText>),
    /// The reference style used by the workbook display.
    ReferenceStyle(ReferenceStyle),
    /// The application mouse pointer changed.
    MousePointer(MousePointer),
    /// Worksheet Focus Cell highlighting changed.
    FocusCell(bool),
    /// `ScreenUpdating` changed.
    ScreenUpdating(bool),
    /// `DisplayAlerts` changed.
    DisplayAlerts(bool),
    /// The marked copy: `None` when it was cleared.
    CopyMark(Option<MarkedArea>),
    /// The selection of workbook `workbook` changed (a view event: the page follows it).
    Selection {
        /// The runtime's workbook identity.
        workbook: u64,
        /// The window whose selection changed (the workbook's first is 1).
        window: u32,
    },
    /// Code scrolled a window (a view event: the page follows it). [`HostRuntime::window_view`] says where to. A
    /// person's own scroll is not told.
    Scroll {
        /// The runtime's workbook identity.
        workbook: u64,
        /// The window that was scrolled.
        window: u32,
        /// The sheet it was scrolled on.
        sheet: calc_value::SheetId,
    },
    /// Code saved workbook `workbook`, which may have given it another name, or set its `Saved` property.
    Saved {
        /// The runtime's workbook identity.
        workbook: u64,
    },
}

impl RuntimeEvent {
    /// A view event is one a screen shows (the marked copy); `ScreenUpdating = False` withholds it. Status events
    /// pass (HOST_LAYERS 5.6).
    pub fn is_view(&self) -> bool {
        matches!(
            self,
            RuntimeEvent::CopyMark(_) | RuntimeEvent::Selection { .. } | RuntimeEvent::Scroll { .. } | RuntimeEvent::ReferenceStyle(_)
                | RuntimeEvent::FocusCell(_)
        )
    }
}

/// The most events one subscriber's queue holds (dc-svebc); beyond it the oldest are dropped.
const MAX_QUEUED_EVENTS: usize = 4096;

/// An event with the actor that caused it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedEvent {
    /// Who caused it.
    pub actor: Actor,
    /// What changed.
    pub event: RuntimeEvent,
}

/// One subscriber's queue on the runtime's feed. Dropping it unsubscribes.
pub struct Subscription {
    queue: RefCell<VecDeque<FeedEvent>>,
    screen_updating: Rc<Cell<bool>>,
    /// The ScreenUpdating value this subscriber was last told. The session resets the shared cell itself
    /// when a macro's checkpoint is restored; `next_batch` publishes the difference (dc-nddci).
    told_screen_updating: Cell<bool>,
}

impl Subscription {
    /// Whether [`Self::next_batch`] would release anything now. View events held back while `ScreenUpdating` is
    /// False do not count.
    pub fn has_pending(&self) -> bool {
        let now = self.screen_updating.get();
        self.told_screen_updating.get() != now
            || self.queue.borrow().iter().any(|entry| now || !entry.event.is_view())
    }

    /// The events since the last call, in order. While `ScreenUpdating` is False the view events stay queued
    /// (the status events still pass); the batch that follows the reset releases them.
    pub fn next_batch(&self) -> Vec<FeedEvent> {
        let mut queue = self.queue.borrow_mut();
        let now = self.screen_updating.get();
        let mut released: Vec<FeedEvent> = if now {
            queue.drain(..).collect()
        } else {
            let (view, pass): (Vec<_>, Vec<_>) = queue.drain(..).partition(|entry| entry.event.is_view());
            *queue = view.into();
            pass
        };
        if self.told_screen_updating.replace(now) != now {
            released.push(FeedEvent { actor: Actor::Macro, event: RuntimeEvent::ScreenUpdating(now) });
        }
        released
    }
}

impl HostRuntime {
    /// Subscribe to the runtime's change feed from now on.
    pub fn subscribe(&self) -> Rc<Subscription> {
        let subscription = Rc::new(Subscription {
            queue: RefCell::default(),
            screen_updating: self.app.screen_updating.clone(),
            told_screen_updating: Cell::new(self.app.screen_updating.get()),
        });
        let mut feed = self.feed.borrow_mut();
        feed.retain(|held| held.strong_count() > 0);
        feed.push(Rc::downgrade(&subscription));
        subscription
    }

    /// What the marked copy holds for the page of `workbook`: the page's token and the snapshots a paste writes.
    /// `None` with nothing marked, or when that page neither made it nor took it over ([`Self::give_copy_to_page`]).
    pub fn page_copy(&self, workbook: u64) -> Option<(clipboard::PageCopy, Rc<[crate::CopySnapshot]>)> {
        let clipboard = self.app.clipboard.borrow();
        let clip = clipboard.as_ref().filter(|clip| !clip.is_cut())?;
        Some((clip.page_of(workbook)?.clone(), clip.snapshots()))
    }

    /// The cells `marked` in an open workbook as they are now, which `taken` was copied from.
    pub(crate) fn marked_beside(self: &Rc<Self>, marked: MarkedArea, taken: &crate::CopySnapshot) -> Option<crate::CopySnapshot> {
        let book = self.open_beside(None).into_iter().find(|book| book.id == marked.workbook)?;
        book.look(|source| {
            let host = source.host();
            taken.is_of(host).then(|| crate::CopySnapshot::capture(host, marked.area()).ok()).flatten()
        })?
        .map(|now| now.of_copy(taken))
    }

    /// Takes the marked cells of a page's copy again when they changed since Copy, as a calculation or a macro changes them:
    /// a paste gives them as they are then. `session` is the page's own workbook.
    pub fn renew_page_copy(self: &Rc<Self>, workbook: u64, session: &crate::HostSession) {
        let (marked, snapshots) = {
            let clipboard = self.app.clipboard.borrow();
            let Some(clip) = clipboard.as_ref().filter(|clip| !clip.is_cut()) else { return };
            let (Some(page), Some(marked)) = (clip.page_of(workbook), clip.marked()) else { return };
            if page.areas.len() != 1 {
                return;
            }
            (marked, clip.snapshots())
        };
        let [taken] = &*snapshots else { return };
        let now = if marked.workbook == workbook {
            let host = session.host();
            (taken.is_of(host) && !taken.is_as_copied(host)).then(|| crate::CopySnapshot::capture(host, marked.area()).ok()).flatten()
        } else {
            let source = self.open_beside(None).into_iter().find(|book| book.id == marked.workbook);
            let changed = source.and_then(|book| book.look(|source| !taken.is_as_copied(source.host()))) == Some(true);
            changed.then(|| self.marked_beside(marked, taken)).flatten()
        };
        if let (Some(now), Some(clip)) = (now, self.app.clipboard.borrow_mut().as_mut()) {
            clip.renew(now.of_copy(taken));
        }
    }

    /// The number of the page copy or cut that is held, `None` when anyone else made what is held.
    pub fn page_copy_id(&self) -> Option<u64> {
        Some(self.app.clipboard.borrow().as_ref()?.page()?.id)
    }

    /// The number the page of `workbook` gave what is held, when it made it or took it over.
    pub fn page_copy_id_of(&self, workbook: u64) -> Option<u64> {
        Some(self.app.clipboard.borrow().as_ref()?.page_of(workbook)?.id)
    }

    /// Give the marked copy to a page, whoever made it: `page` becomes its token and its snapshots stay. `false` when
    /// no copy is marked. What is marked does not change, so the feed says nothing.
    pub fn give_copy_to_page(&self, page: clipboard::PageCopy) -> bool {
        let mut clipboard = self.app.clipboard.borrow_mut();
        let Some(clip) = clipboard.as_mut().filter(|clip| !clip.is_cut() && clip.marked().is_some()) else {
            return false;
        };
        clip.give_to(page);
        true
    }

    /// `Application.StatusBar`: the text set, or `None` for the default status.
    pub fn status_bar(&self) -> Option<String> {
        self.app.status_bar.borrow().clone()
    }

    /// The copy or cut that is marked now, whichever face made it.
    pub fn marked_copy(&self) -> Option<MarkedArea> {
        self.app.clipboard.borrow().as_ref()?.marked()
    }

    /// A page put this copy or cut on the system clipboard. A page that is told late that the clipboard took its older
    /// copy changes nothing once another page's is marked.
    pub fn wrote_copy(&self, written: WrittenCopy) {
        let newer = self.app.clipboard.borrow().as_ref()
            .is_some_and(|clip| clip.marked().is_some() && clip.page().is_some_and(|page| page.id != written.id));
        if !newer {
            *self.app.written.borrow_mut() = Some(written);
        }
    }

    /// What a page put on the system clipboard last. It stays when the mark ends. `None` from a new Copy or Cut until
    /// its page has written it.
    pub fn written_copy(&self) -> Option<WrittenCopy> {
        self.app.written.borrow().clone()
    }

    pub(crate) fn publish(&self, actor: Actor, event: RuntimeEvent) {
        for subscription in self.feed.borrow().iter().filter_map(std::rc::Weak::upgrade) {
            if let RuntimeEvent::ScreenUpdating(enabled) = &event {
                subscription.told_screen_updating.set(*enabled);
            }
            let mut queue = subscription.queue.borrow_mut();
            if queue.len() >= MAX_QUEUED_EVENTS {
                // A subscriber that stopped draining keeps the newest events: each kind supersedes its predecessor.
                queue.pop_front();
            }
            queue.push_back(FeedEvent { actor, event: event.clone() });
        }
    }

    /// The title to project on the face when VBA has overridden its default.
    pub fn custom_caption(&self) -> Option<String> {
        self.app.caption.borrow().as_ref().map(calc_value::ExcelText::to_string_lossy)
    }

    /// Whether the workbook display uses R1C1 references.
    pub fn r1c1_references(&self) -> bool {
        self.app.reference_style.get() == ReferenceStyle::R1C1
    }

    /// The appearance requested for the application mouse pointer.
    pub fn mouse_pointer(&self) -> MousePointer {
        self.app.mouse_pointer.get()
    }

    /// Whether worksheet Focus Cell highlighting is enabled for this application.
    pub fn focus_cell(&self) -> bool {
        self.app.focus_cell.get()
    }

    /// Run an application command as `actor`: change the state once and publish it on the feed. A command that
    /// changes nothing publishes nothing.
    pub fn execute_app(&self, actor: Actor, command: AppCommand) -> Result<(), AutoError> {
        let event = match command {
            AppCommand::SetStatusBar(text) => {
                let changed = *self.app.status_bar.borrow() != text;
                changed.then(|| {
                    *self.app.status_bar.borrow_mut() = text.clone();
                    RuntimeEvent::StatusBar(text)
                })
            }
            AppCommand::SetCaption(caption) => {
                let caption = caption.filter(|text| !text.utf16_code_units().is_empty());
                let mut current = self.app.caption.borrow_mut();
                if *current == caption {
                    None
                } else {
                    *current = caption.clone();
                    Some(RuntimeEvent::Caption(caption))
                }
            }
            AppCommand::SetReferenceStyle(style) => {
                (self.app.reference_style.replace(style) != style)
                    .then_some(RuntimeEvent::ReferenceStyle(style))
            }
            AppCommand::SetMousePointer(pointer) => {
                (self.app.mouse_pointer.replace(pointer) != pointer)
                    .then_some(RuntimeEvent::MousePointer(pointer))
            }
            AppCommand::SetFocusCell(enabled) => (self.app.focus_cell.replace(enabled) != enabled)
                .then_some(RuntimeEvent::FocusCell(enabled)),
            AppCommand::SetScreenUpdating(enabled) => (self.app.screen_updating.replace(enabled) != enabled)
                .then_some(RuntimeEvent::ScreenUpdating(enabled)),
            AppCommand::SetDisplayAlerts(enabled) => (self.app.display_alerts.replace(enabled) != enabled)
                .then_some(RuntimeEvent::DisplayAlerts(enabled)),
            AppCommand::MarkCopy(MarkedCopy { area, mut clip }) => {
                clip.mark(area);
                *self.app.clipboard.borrow_mut() = Some(clip);
                self.app.written.borrow_mut().take();
                self.app.copied_objects.borrow_mut().take();
                Some(RuntimeEvent::CopyMark(Some(area)))
            }
            AppCommand::ClearMark => self
                .app
                .clipboard
                .borrow_mut()
                .take()
                .map(|_| RuntimeEvent::CopyMark(None)),
            AppCommand::Unmark => {
                let mut held = self.app.clipboard.borrow_mut();
                let marked = held.as_ref().is_some_and(|clip| clip.marked().is_some());
                if held.as_mut().is_some_and(|clip| !clip.unmark()) {
                    *held = None;
                }
                marked.then_some(RuntimeEvent::CopyMark(None))
            }
        };
        if let Some(event) = event {
            self.publish(actor, event);
        }
        Ok(())
    }
}
