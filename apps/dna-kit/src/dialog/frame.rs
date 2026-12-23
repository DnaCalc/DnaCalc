//! The frame every Classic dialog is drawn in, and the commands that open and close it.
//!
//! A dialog family is a [`Family`]: its fields, what it reads from the workbook before it shows
//! them, and the one typed change its OK commits. The frame owns everything else: the modal
//! element, the tab strip, the access keys, Enter and Escape, the alert line and the probe.
//! A session shows one dialog at a time, as Excel does.

use super::model::{Choice, Field, FieldId, Focus, KeyAction, Kind, Spec, State, Value, caption};
use crate::session::DraftInsertion;
use crate::{Live, Seam, Session, ViewCommand};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{Batch, Change, ModelChange, Operation, Revision, SourceRef, WorkbookId};
use dna_skin_runtime::commands::KeyInput;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;

pub const ACCEPT: &str = "dialog.accept";
pub const CANCEL: &str = "dialog.cancel";

/// What a dialog acts on: the selection it was opened over, at the revision it read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub workbook: WorkbookId,
    pub revision: Revision,
    pub sheet: Sheet,
    pub areas: Vec<Area>,
    pub active: Key,
}

impl Target {
    /// The selected worksheet cells.
    pub fn selection(session: Session) -> Result<Self, String> {
        let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
        let selection = session.selection().ok_or("Select worksheet cells first.")?;
        let SourceRef::Cells { sheet, areas } = selection.target else {
            return Err("Select worksheet cells first.".into());
        };
        let first = areas.first().ok_or("Select worksheet cells first.")?;
        let holds = |area: &Area, at: Key| {
            area.0.0 == at.0 && area.0.1 == at.1 && (area.0.2..=area.1.2).contains(&at.2) && (area.0.3..=area.1.3).contains(&at.3)
        };
        let active = selection
            .active
            .filter(|at| areas.iter().any(|area| holds(area, *at)))
            .unwrap_or(first.0);
        Ok(Self {
            workbook: stamp.workbook,
            revision: stamp.model,
            sheet,
            areas,
            active,
        })
    }

    /// The active sheet, for what acts on a whole sheet: a worksheet or a chart sheet. It names A1, not the
    /// selected cells.
    pub fn sheet(session: Session) -> Result<Self, String> {
        let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
        let sheet = session.active_sheet().ok_or("Select a sheet first.")?;
        let active = Key(sheet.0, sheet.1, 1, 1);
        Ok(Self { workbook: stamp.workbook, revision: stamp.model, sheet, areas: vec![Area(active, active)], active })
    }

    /// One workbook change at the revision the dialog read.
    pub fn batch(&self, label: &str, change: ModelChange) -> Batch {
        Batch {
            id: String::new(),
            workbook: Some(self.workbook),
            base: Some(self.revision),
            expects: Vec::new(),
            selection_seq: None,
            label: Some(label.into()),
            changes: vec![Change::Model(change)],
        }
    }
}

/// What OK does.
#[derive(Clone, Debug, PartialEq)]
pub enum Commit {
    /// Nothing was changed: the dialog closes.
    Nothing,
    /// One workbook edit, committed at once and undone in one step.
    Edit(Batch),
    /// Hold the entire Format Cells edit until the merge warning is accepted.
    ConfirmMerge(Batch),
    /// One workbook edit that the review seam shows before it is applied.
    Review(Batch),
    Run(Operation, Option<String>),
    /// Protect or unprotect, or ask for the password again first.
    Protection(crate::dialogs::protection::Step),
    /// Change a range that may be changed on a protected sheet, or give its password.
    EditRange(crate::dialogs::edit_ranges::Step),
    /// Keep these as the user's own fill lists. No workbook changes.
    FillLists(Vec<Vec<String>>),
    /// Move the selection to an address, as Go To does.
    GoTo(String),
    /// Insert text at the formula editor's opening selection, leaving its draft uncommitted.
    InsertDraft(String),
    /// A character at the caret of the draft, or at the end of the active cell's entry.
    Symbol(String),
    /// Begin a call of this function at the editor's opening selection, or as a new entry of the active cell.
    Function(String),
    /// Draw borders in this color from now on.
    LineColor(calc_skin::FormatColor),
    /// Runs a command with its argument once the dialog is closed.
    Command(&'static str, serde_json::Value),
    /// OK presses this button and the dialog stays open, as Find Next does.
    Press(FieldId),
    /// Select the cells of one kind, as Go To Special does. The workbook finds them.
    SelectSpecial { areas: Vec<Area>, active: Key, kind: calc_skin::SpecialCells },
}

/// One Excel dialog on the frame.
pub struct Family {
    /// The dialog's name in the page and the probe: `format-cells`.
    pub id: &'static str,
    /// The command that opens it.
    pub command: &'static str,
    pub label: &'static str,
    pub chords: &'static [&'static str],
    /// When the command can run: `mode:ready && writable`.
    pub when: &'static str,
    pub target: fn(Session) -> Result<Target, String>,
    pub spec: fn(&Target) -> Spec,
    /// Starts what the dialog reads from the workbook.
    pub begin: fn(Session, &Target),
    /// Fills the fields once the workbook has answered.
    pub poll: fn(Session, &Target, &mut State) -> Live<()>,
    pub end: fn(Session),
    pub enabled: fn(&State, FieldId) -> bool,
    pub shown: fn(&State, FieldId) -> bool,
    /// A field changed: the fields that depend on it follow.
    pub changed: fn(&mut State, FieldId),
    /// A button of the dialog was pressed.
    pub press: fn(&mut State, FieldId),
    /// After a button's press: what it does with the session, as Find Next and Go To's
    /// Special do. It is given the dialog as the press left it.
    pub act: fn(Session, &State, FieldId),
    /// Draws a [`Kind::Custom`] field.
    pub custom: fn(Session, FieldId) -> AnyView,
    pub commit: fn(&State, &Target) -> Result<Commit, String>,
    /// Runs after OK closed the dialog, with what it committed.
    pub done: fn(Session, &Target, &Commit),
    /// A modal dialog owns the page until it closes. One that is not is docked above the
    /// stage and leaves the grid live, as Find and Replace is.
    pub modal: bool,
}

impl Family {
    pub fn no_read(_: Session, _: &Target) {}
    pub fn ready(_: Session, _: &Target, _: &mut State) -> Live<()> {
        Live::Ready(())
    }
    pub fn no_end(_: Session) {}
    pub fn always(_: &State, _: FieldId) -> bool {
        true
    }
    pub fn unlinked(_: &mut State, _: FieldId) {}
    pub fn no_custom(_: Session, _: FieldId) -> AnyView {
        ().into_any()
    }
    pub fn no_act(_: Session, _: &State, _: FieldId) {}
    pub fn no_done(_: Session, _: &Target, _: &Commit) {}
}

#[derive(Clone, Copy)]
struct Open {
    family: &'static Family,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Host {
    family: RwSignal<Option<Open>>,
    target: RwSignal<Option<Target>>,
    pub(super) state: RwSignal<Option<State>>,
    pub(super) ready: RwSignal<bool>,
    submitted: RwSignal<bool>,
    confirmation: RwSignal<Option<Batch>>,
    /// Why the dialog cannot show the selection.
    failure: RwSignal<Option<String>>,
    /// The tab each dialog showed when it last closed: Excel reopens a dialog on it.
    last_tab: RwSignal<Vec<(&'static str, &'static str)>>,
    pub(super) element: NodeRef<leptos::html::Dialog>,
}

#[derive(Clone, Copy)]
struct DialogDraft(StoredValue<Option<DraftInsertion>, LocalStorage>);

impl Default for DialogDraft {
    fn default() -> Self {
        Self(StoredValue::new_local(None))
    }
}

impl Host {
    fn family(self) -> Option<&'static Family> {
        self.family.get_untracked().map(|open| open.family)
    }

    pub(super) fn applying(self, session: Session) -> bool {
        self.submitted.get() && !matches!(session.seam(), Seam::Idle)
    }

    fn usable(self, state: &State, id: FieldId) -> bool {
        self.family().is_some_and(|family| (family.shown)(state, id) && (family.enabled)(state, id))
    }

    pub(super) fn change(self, id: FieldId, value: Value) {
        let Some(family) = self.family() else { return };
        self.state.update(|state| {
            if let Some(state) = state {
                state.set(id, value);
                (family.changed)(state, id);
            }
        });
    }

    pub(super) fn press(self, session: Session, id: FieldId) {
        let Some(family) = self.family() else { return };
        self.state.update(|state| {
            if let Some(state) = state {
                state.message = None;
                (family.press)(state, id);
            }
        });
        if let Some(state) = self.state.get_untracked() {
            (family.act)(session, &state, id);
        }
    }

    pub(super) fn switch(self, id: FieldId) {
        let Some(family) = self.family() else { return };
        self.state.update(|state| {
            if let Some(state) = state {
                state.switch(id);
                (family.changed)(state, id);
            }
        });
    }
}

pub(crate) fn open_with_target(
    session: Session,
    family: &'static Family,
    resolve: impl FnOnce() -> Result<Target, String>,
) -> Result<(), String> {
    if !matches!(session.seam(), Seam::Idle) {
        return Err("Finish reviewing the current edit first.".into());
    }
    let target = resolve()?;
    let host = session.local::<Host>();
    close(session);
    session.local::<DialogDraft>().0.set_value(session.draft_insertion());
    let mut state = State::new((family.spec)(&target), []);
    if let Some((_, tab)) = host.last_tab.get_untracked().into_iter().find(|(id, _)| *id == family.id)
        && let Some(index) = state.spec.tabs.iter().position(|candidate| candidate.id == tab)
    {
        state.show(index);
    }
    host.state.set(Some(state));
    host.ready.set(false);
    host.failure.set(None);
    (family.begin)(session, &target);
    host.target.set(Some(target));
    host.family.set(Some(Open { family }));
    session.dismiss_key_tips();
    poll(session);
    Ok(())
}

/// The open commands of these families, with OK and Cancel.
pub fn commands(view: &crate::view::Scope, session: Session, families: &'static [&'static Family]) -> Vec<ViewCommand> {
    let mut commands: Vec<_> = families
        .iter()
        .copied()
        .map(|family| {
            ViewCommand::new(view, family.command, family.label, family.chords, move |_| {
                open_with_target(session, family, || (family.target)(session))
            })
            .when(family.when)
            .in_editor()
        })
        .collect();
    commands.push(ViewCommand::new(view, ACCEPT, "OK", &[], move |_| accept(session)));
    commands.push(ViewCommand::new(view, CANCEL, "Cancel", &[], move |_| {
        cancel(session);
        Ok(())
    }));
    commands
}

/// Fills the open dialog from the workbook's answer when it has arrived.
pub fn poll(session: Session) {
    let host = session.local::<Host>();
    let (Some(family), Some(target)) = (host.family(), host.target.get_untracked()) else {
        return;
    };
    if host.ready.get_untracked() || host.failure.with_untracked(Option::is_some) {
        return;
    }
    let mut outcome = Live::Loading;
    host.state.update(|state| {
        if let Some(state) = state {
            outcome = (family.poll)(session, &target, state);
            if outcome == Live::Ready(()) {
                state.settle();
            }
        }
    });
    match outcome {
        Live::Ready(()) => host.ready.set(true),
        Live::Refused(reason) => host.failure.set(Some(crate::refusal_text(reason))),
        Live::Idle | Live::Loading | Live::Outdated => {}
    }
}

/// The open dialog's name, when one is open.
pub fn open(session: Session) -> Option<&'static str> {
    session.local::<Host>().family.get().map(|open| open.family.id)
}

/// Reads the open dialog, tracking its changes.
pub fn read<T>(session: Session, read: impl FnOnce(&State) -> T) -> Option<T> {
    session.local::<Host>().state.with(|state| state.as_ref().map(read))
}

/// The open dialog as it is now, without tracking it.
pub fn state(session: Session) -> Option<State> {
    session.local::<Host>().state.get_untracked()
}

/// What the open dialog acts on.
pub fn target(session: Session) -> Option<Target> {
    session.local::<Host>().target.get_untracked()
}

/// Shows a tab of the open dialog by its name.
pub fn show(session: Session, tab: &str) {
    session.local::<Host>().state.update(|state| {
        if let Some(state) = state
            && let Some(index) = state.spec.tabs.iter().position(|candidate| candidate.id == tab)
        {
            state.show(index);
        }
    });
}

/// Whether the open dialog has read the workbook and can be used.
pub fn is_ready(session: Session) -> bool {
    let host = session.local::<Host>();
    untrack(|| host.ready.get() && !host.applying(session))
}

/// Sets a field as the person does, so the fields that depend on it follow.
pub fn change(session: Session, id: FieldId, value: Value) {
    session.local::<Host>().change(id, value);
}

/// Presses a button of the open dialog.
pub fn press(session: Session, id: FieldId) {
    session.local::<Host>().press(session, id);
}

/// Gives the open dialog a key. The values follow; the page moves the focus.
pub fn key(session: Session, input: &KeyInput, focus: Focus) -> KeyAction {
    let host = session.local::<Host>();
    let Some(action) = host.state.with_untracked(|state| {
        state.as_ref().map(|state| state.key(input, focus, &|id| host.usable(state, id)))
    }) else {
        return KeyAction::Keep;
    };
    match &action {
        KeyAction::Accept => {
            let _ = accept(session);
        }
        KeyAction::Cancel => {
            cancel(session);
        }
        KeyAction::Show(tab) => host.state.update(|state| {
            if let Some(state) = state {
                state.show(*tab);
            }
        }),
        KeyAction::Switch(id) => host.switch(id),
        KeyAction::Choose(id, value) => host.change(id, Value::Choice(Some(value.clone()))),
        KeyAction::Press(id) => host.press(session, id),
        KeyAction::Keep | KeyAction::Focus(_) => {}
    }
    action
}

/// OK: commits the dialog's one change, or says why it cannot.
pub fn accept(session: Session) -> Result<(), String> {
    let (host, family, target) = ready_dialog(session)?;
    if let Some(batch) = host.confirmation.get_untracked() {
        return complete_dialog(session, host, family, target, Commit::Edit(batch));
    }
    let state = host.state.get_untracked().ok_or("No dialog is open.")?;
    if !state.accepts {
        return Err("Choose what the dialog should do first.".into());
    }
    let commit = match (family.commit)(&state, &target) {
        Ok(commit) => commit,
        Err(message) => {
            host.state.update(|state| {
                if let Some(state) = state {
                    state.message = Some(message.clone());
                }
            });
            return Err(message);
        }
    };
    complete_dialog(session, host, family, target, commit)
}

/// Completes the open dialog with an action already prepared by one of its commands.
pub(crate) fn complete(session: Session, commit: Commit) -> Result<(), String> {
    let (host, family, target) = ready_dialog(session)?;
    complete_dialog(session, host, family, target, commit)
}

fn ready_dialog(session: Session) -> Result<(Host, &'static Family, Target), String> {
    let host = session.local::<Host>();
    let (Some(family), Some(target)) = (host.family(), host.target.get_untracked()) else {
        return Err("No dialog is open.".into());
    };
    if !host.ready.get_untracked() {
        return Err("The dialog is still reading the workbook.".into());
    }
    if untrack(|| host.applying(session)) {
        return Err("The dialog is applying its edit.".into());
    }
    Ok((host, family, target))
}

fn complete_dialog(session: Session, host: Host, family: &'static Family, target: Target, commit: Commit) -> Result<(), String> {
    if let Commit::Press(id) = commit {
        host.press(session, id);
        return Ok(());
    }
    if !matches!(
        commit,
        Commit::Nothing | Commit::LineColor(_) | Commit::FillLists(_) | Commit::GoTo(_) | Commit::SelectSpecial { .. }
    ) {
        if !matches!(session.seam(), Seam::Idle) {
            return Err("Finish reviewing the current edit first.".into());
        }
        if !session.stamp().is_some_and(|stamp| stamp.workbook == target.workbook && stamp.model == target.revision) {
            let message = format!("The workbook changed. Reopen {}.", family.label);
            host.state.update(|state| {
                if let Some(state) = state {
                    state.message = Some(message.clone());
                }
            });
            return Err(message);
        }
    }
    let drafted = matches!(commit, Commit::Function(_) | Commit::Symbol(_)) && session.local::<DialogDraft>().0.with_value(Option::is_some);
    let insertion = if drafted || matches!(commit, Commit::InsertDraft(_)) {
        let Some(draft) = session.local::<DialogDraft>().0.get_value().filter(|draft| draft.current(session)) else {
            let message = format!("The formula draft changed. Reopen {}.", family.label);
            say(session, message.clone());
            return Err(message);
        };
        Some(draft)
    } else {
        None
    };
    let finish = move |target: &Target, commit: &Commit| {
        close(session);
        (family.done)(session, target, commit);
    };
    let confirmed = matches!(commit, Commit::Protection(_)).then(|| crate::dialogs::protection::confirmed(session)).flatten();
    let range = matches!(commit, Commit::EditRange(_)).then(|| crate::dialogs::edit_ranges::confirmed(session)).flatten();
    if !matches!(commit, Commit::Edit(_)) {
        finish(&target, &commit);
    }
    match commit {
        Commit::Nothing => {}
        Commit::Edit(batch) => {
            let applied = Commit::Edit(batch.clone());
            host.submitted.set(true);
            session.submit_then(batch, move || {
                if host.family().is_some_and(|open| open.id == family.id)
                    && host.target.get_untracked().as_ref() == Some(&target)
                {
                    finish(&target, &applied);
                }
            });
        },
        Commit::ConfirmMerge(batch) => {
            open_with_target(session, &crate::dialogs::merge::CELLS_WARNING, || Ok(target))?;
            host.confirmation.set(Some(batch));
        }
        Commit::Review(batch) => session.submit_for_review(batch),
        Commit::Protection(step) => crate::dialogs::protection::proceed(session, target, step, confirmed)?,
        Commit::EditRange(step) => crate::dialogs::edit_ranges::proceed(session, target, step, range)?,
        Commit::Run(operation, notice) => session.operate(operation, notice),
        Commit::FillLists(lists) => crate::fill_lists::set(session, lists),
        Commit::GoTo(address) => session.go_to(address),
        Commit::InsertDraft(text) => {
            insertion.ok_or("Open a formula draft first.")?.insert(session, &text)?;
        }
        Commit::Symbol(text) => match insertion {
            Some(draft) => draft.insert(session, &text)?,
            None => {
                let entry = session.active_entry().map_or_else(String::new, |entry| entry.input);
                session.begin_edit(target.active, Some(entry + &text));
            }
        },
        Commit::Function(function) => crate::functions::enter(session, insertion, &function)?,
        Commit::LineColor(color) => session.local::<crate::border_pen::BorderPen>().choose(|stroke| stroke.color = color),
        Commit::Press(_) => {}
        Commit::Command(command, args) => {
            // The command says in the status bar why it refused.
            let _ = session.run(&crate::commands::Invocation { command: command.into(), args });
        }
        Commit::SelectSpecial { areas, active, kind } =>
            session.select_special(calc_skin::query::SpecialCellsOf { areas, active, kind }),
    }
    Ok(())
}

/// Shows a line in the open dialog's alert place: what a search found, or why it could not run.
pub fn say(session: Session, message: String) {
    session.local::<Host>().state.update(|state| {
        if let Some(state) = state {
            state.message = Some(message);
        }
    });
}

pub(super) fn cancel(session: Session) {
    if session.local::<Host>().family().is_some() && !matches!(session.seam(), Seam::Idle) {
        session.cancel();
    } else {
        close(session);
    }
}

/// Cancel. Returns whether a dialog was open.
pub fn close(session: Session) -> bool {
    let host = session.local::<Host>();
    let Some(family) = host.family() else {
        return false;
    };
    if let Some(element) = host.element.get_untracked() {
        element.close();
    }
    (family.end)(session);
    if let Some(tab) = host.state.with_untracked(|state| {
        state.as_ref().and_then(|state| state.spec.tabs.get(state.tab).map(|tab| tab.id))
    }) {
        host.last_tab.update(|last| {
            last.retain(|(id, _)| *id != family.id);
            last.push((family.id, tab));
        });
    }
    host.family.set(None);
    host.target.set(None);
    host.state.set(None);
    host.ready.set(false);
    host.submitted.set(false);
    host.confirmation.set(None);
    host.failure.set(None);
    session.local::<DialogDraft>().0.set_value(None);
    session.dismiss_key_tips();
    true
}

/// What the page's test probe reports about the open dialog.
pub fn probe(session: Session) -> serde_json::Value {
    let host = session.local::<Host>();
    let Some(mut dialog) = host.state.with_untracked(|state| state.as_ref().map(State::probe)) else {
        return serde_json::Value::Null;
    };
    dialog["ready"] = host.ready.get_untracked().into();
    dialog["failure"] = host.failure.get_untracked().into();
    dialog
}

/// The places on the page that can draw the modal dialog, oldest first.
#[derive(Clone, Copy, Default)]
struct Overlays {
    next: StoredValue<u32>,
    mounted: RwSignal<Vec<u32>>,
}

/// The overlay the open modal dialog is drawn in. The shell mounts one above every view, before any layout
/// mounts, and the oldest overlay draws: a layout that brings its own cannot take a dialog out of the
/// shell's and out of sight.
pub fn mount(session: Session) -> impl IntoView {
    let overlays = session.local::<Overlays>();
    let own = overlays.next.try_update_value(|next| {
        *next += 1;
        *next
    }).expect("session state");
    overlays.mounted.update(|mounted| mounted.push(own));
    on_cleanup(move || {
        overlays.mounted.try_update(|mounted| mounted.retain(|overlay| *overlay != own));
    });
    let drawing = Memo::new(move |_| overlays.mounted.with(|mounted| mounted.first() == Some(&own)));
    Effect::new(move |_| {
        close_left(session);
    });
    crate::dialogs::edit_ranges::follow_refusals(session);
    view! { <Show when=move || drawing.get()>{mount_where(session, true)}</Show> }
}

/// Closes a dialog whose workbook is no longer the open one. It acts on the workbook it read.
pub fn close_left(session: Session) -> bool {
    let host = session.local::<Host>();
    let left = session.stamp().is_some_and(|stamp| {
        host.target.with(|target| target.as_ref().is_some_and(|target| target.workbook != stamp.workbook))
    });
    left && untrack(|| close(session))
}

/// The open docked dialog, drawn. A view mounts this once, above its stage.
pub fn mount_docked(session: Session) -> impl IntoView {
    mount_where(session, false)
}

fn mount_where(session: Session, modal: bool) -> impl IntoView {
    let host = session.local::<Host>();
    let shown = Memo::new(move |_| {
        let stamp = session.stamp()?;
        let open = host.family.get().filter(|open| open.family.modal == modal)?;
        host.target.with(|target| target.as_ref().is_some_and(|target| target.workbook == stamp.workbook))
            .then_some(open.family.id)
    });
    move || shown.get().and_then(|_| host.family()).map(|family| frame(session, host, family))
}

fn label(text: &'static str) -> impl IntoView {
    marked(text.to_owned())
}

/// A caption with its access key underlined.
fn marked(text: String) -> impl IntoView {
    let (plain, key) = caption(&text);
    let at = key.and_then(|_| {
        // The mark is before the first unescaped ampersand's letter.
        let mut index = 0;
        let mut letters = text.chars().peekable();
        while let Some(letter) = letters.next() {
            if letter == '&' {
                match letters.next() {
                    Some('&') => index += 1,
                    Some(_) => return Some(index),
                    None => return None,
                }
            } else {
                index += 1;
            }
        }
        None
    });
    match at {
        Some(at) => {
            let letters: Vec<char> = plain.chars().collect();
            let before: String = letters[..at].iter().collect();
            let key: String = letters[at..=at].iter().collect();
            let after: String = letters[at + 1..].iter().collect();
            view! { <span class="dna-dialog-caption">{before}<u>{key}</u>{after}</span> }.into_any()
        }
        None => view! { <span class="dna-dialog-caption">{plain}</span> }.into_any(),
    }
}

pub(super) fn key_input(event: &leptos::ev::KeyboardEvent) -> KeyInput {
    KeyInput {
        key: event.key(),
        ctrl: event.ctrl_key(),
        alt: event.alt_key(),
        shift: event.shift_key(),
        meta: event.meta_key(),
        alt_graph: event.get_modifier_state("AltGraph"),
        composing: event.is_composing(),
    }
}

pub(super) fn focus_of(event: &leptos::ev::KeyboardEvent, state: &State) -> Focus {
    let Some(element) = event.target().and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok()) else {
        return Focus::Frame;
    };
    if element.get_attribute("role").as_deref() == Some("tab") {
        return Focus::Tabs;
    }
    let named = element
        .closest("[data-field]")
        .ok()
        .flatten()
        .and_then(|field| field.get_attribute("data-field"));
    match named.and_then(|name| state.field(&name).map(|field| field.id)) {
        Some(id) => Focus::Field(id),
        None => Focus::Frame,
    }
}

fn focus(host: Host, selector: String) {
    let Some(dialog) = host.element.get_untracked() else { return };
    if let Ok(Some(element)) = dialog.query_selector(&selector)
        && let Ok(element) = element.dyn_into::<leptos::web_sys::HtmlElement>()
    {
        let _ = element.focus();
    }
}

/// Whether CalcForms draws the dialog. The windows that customize the toolbar and the ribbon have an arrangement
/// of their own, which the layout does not know.
fn on_canvas(spec: &Spec) -> bool {
    !matches!(spec.id, "customize-toolbar" | "customize-ribbon")
}

fn frame(session: Session, host: Host, family: &'static Family) -> AnyView {
    if family.modal {
        super::show_modal(host.element);
    } else {
        super::show_docked(host.element);
    }
    Effect::new(move |_| poll(session));
    let spec: Spec = host.state.with_untracked(|state| state.as_ref().map(|state| state.spec.clone())).unwrap_or(Spec {
        id: family.id,
        title: family.label,
        tabs: Vec::new(),
        accept: "OK",
    });
    let keydown = move |event: leptos::ev::KeyboardEvent| {
        // A modal dialog owns the keyboard: the shell and the grid see none of its keys.
        event.stop_propagation();
        let Some(at) = host.state.with_untracked(|state| state.as_ref().map(|state| focus_of(&event, state))) else {
            return;
        };
        let action = key(session, &key_input(&event), at);
        match &action {
            KeyAction::Keep => return,
            KeyAction::Show(_) if at == Focus::Tabs => {
                if let Some(tab) = read(session, |state| state.spec.tabs[state.tab].id) {
                    focus(host, format!("[data-dialog-tab='{tab}']"));
                }
            }
            KeyAction::Focus(id) | KeyAction::Switch(id) | KeyAction::Press(id) => {
                focus(host, format!("[data-field='{id}']"));
            }
            KeyAction::Choose(id, value) => focus(host, format!("[data-field='{id}'] [value='{value}']")),
            KeyAction::Show(_) | KeyAction::Accept | KeyAction::Cancel => {}
        }
        event.prevent_default();
    };
    // A message with only an acknowledgement has no change to cancel.
    // Escape still dismisses it through the dialog key handler.
    let acknowledgement = spec.accept == "OK" && spec.tabs.len() == 1
        && matches!(spec.tabs[0].fields.as_slice(), [Field { kind: Kind::Note, .. }]);
    let tabbed = spec.tabs.len() > 1;
    let strip = tabbed.then(|| {
        let tabs = spec.tabs.iter().enumerate().map(|(index, tab)| {
            let id = tab.id;
            let selected = move || read(session, |state| state.tab == index).unwrap_or(false);
            view! {
                <button type="button" role="tab" data-dialog-tab=id aria-controls=format!("dna-dialog-panel-{id}")
                    aria-selected=move || if selected() { "true" } else { "false" }
                    tabindex=move || if selected() { "0" } else { "-1" }
                    on:click=move |_| host.state.update(|state| {
                        if let Some(state) = state { state.show(index); }
                    })>{tab.label}</button>
            }
        }).collect_view();
        view! { <div class="dna-dialog-tabs" role="tablist" aria-label=spec.title>{tabs}</div> }
    });
    let panels = spec.tabs.iter().enumerate().map(|(index, tab)| {
        let id = tab.id;
        let mut groups: Vec<(&'static str, Vec<Field>)> = Vec::new();
        for field in &tab.fields {
            match groups.last_mut() {
                Some((group, fields)) if *group == field.group => fields.push(field.clone()),
                _ => groups.push((field.group, vec![field.clone()])),
            }
        }
        let body = groups.into_iter().map(|(group, fields)| {
            let controls = fields.into_iter().map(|field| control(session, host, family, field)).collect_view();
            if group.is_empty() {
                view! { <div class="dna-dialog-fields">{controls}</div> }.into_any()
            } else {
                view! { <fieldset class="dna-dialog-group"><legend>{group}</legend>{controls}</fieldset> }.into_any()
            }
        }).collect_view();
        view! {
            <div class="dna-dialog-panel" id=format!("dna-dialog-panel-{id}") data-dialog-panel=id
                role=if tabbed { "tabpanel" } else { "group" }
                hidden=move || read(session, |state| state.tab != index).unwrap_or(true)>{body}</div>
        }
    }).collect_view();
    let ready = move || host.ready.get() && !host.applying(session);
    let waiting = move || {
        if host.applying(session) {
            return Some("Applying change…".to_owned());
        }
        if let Some(reason) = host.failure.get() {
            return Some(reason);
        }
        (!host.ready.get()).then(|| "Reading the selection…".to_owned())
    };
    let message = move || {
        read(session, |state| state.message.clone()).flatten().or_else(|| {
            if host.submitted.get() && !host.applying(session) {
                session.last_refusal().map(crate::refusal_text)
            } else {
                None
            }
        })
    };
    if on_canvas(&spec) {
        let body = super::canvas::body(session, host, family, waiting.into_any(), message.into_any());
        return view! {
            <dialog class="dna-workbook-dialog dna-dialog dna-dialog-drawn" class:dna-dialog-docked=!family.modal node_ref=host.element
                data-dnacalc="dialog" data-dialog=family.id
                data-dna-action-field aria-labelledby="dna-dialog-title"
                data-dialog-ready=move || if ready() { "true" } else { "false" }
                aria-busy=move || host.applying(session).to_string()
                on:cancel=move |event: leptos::ev::Event| { event.prevent_default(); cancel(session); }
                on:keydown=move |event: leptos::ev::KeyboardEvent| event.stop_propagation()
                on:keyup=move |event: leptos::ev::KeyboardEvent| event.stop_propagation()>
                <h2 id="dna-dialog-title">{spec.title}</h2>
                {body}
            </dialog>
        }.into_any();
    }
    let accept_label = spec.accept;
    let cancel_label = if accept_label.is_empty() { "Close" } else { "Cancel" };
    view! {
        <dialog class="dna-workbook-dialog dna-dialog" class:dna-dialog-docked=!family.modal node_ref=host.element
            data-dnacalc="dialog" data-dialog=family.id
            data-dna-action-field aria-labelledby="dna-dialog-title"
            data-dialog-ready=move || if ready() { "true" } else { "false" }
            aria-busy=move || host.applying(session).to_string()
            on:cancel=move |event: leptos::ev::Event| { event.prevent_default(); cancel(session); }
            on:keydown=keydown
            on:keyup=move |event: leptos::ev::KeyboardEvent| event.stop_propagation()>
            <h2 id="dna-dialog-title">{spec.title}</h2>
            <form on:submit=move |event: leptos::ev::SubmitEvent| {
                event.prevent_default();
                let _ = accept(session);
            }>
                {strip}
                <fieldset class="dna-dialog-body" disabled=move || !ready()>{panels}</fieldset>
                <p class="dna-dialog-status" role="status" data-dnacalc="dialog-status">{waiting}</p>
                <p class="dna-dialog-message" role="alert" data-dnacalc="dialog-message">
                    {message}
                </p>
                <footer>
                    {(!accept_label.is_empty()).then(|| view! {
                        <button type="submit" data-dnacalc="dialog-ok" data-command=ACCEPT
                            disabled=move || !ready() || !read(session, |state| state.accepts).unwrap_or(true)>{accept_label}</button>
                    })}
                    {(!acknowledgement).then(|| view! {
                        <button type="button" data-dnacalc="dialog-cancel" data-command=CANCEL
                            on:click=move |_| cancel(session)>{cancel_label}</button>
                    })}
                </footer>
            </form>
        </dialog>
    }.into_any()
}

fn options(choices: Memo<Vec<Choice>>, chosen: impl Fn() -> Option<String> + Copy + Send + Sync + 'static) -> impl IntoView {
    move || {
        let current = chosen();
        choices.get().into_iter().map(|choice| {
            let selected = current.as_deref() == Some(choice.value.as_str());
            let (text, _) = caption(&choice.label);
            view! { <option value=choice.value selected=selected>{text}</option> }
        }).collect_view()
    }
}

/// The standard colours a colour box lists before More Colors.
pub const STANDARD_COLORS: [(&str, &str); 12] = [
    ("000000", "Black"),
    ("FFFFFF", "White"),
    ("C00000", "Dark Red"),
    ("FF0000", "Red"),
    ("FFC000", "Orange"),
    ("FFFF00", "Yellow"),
    ("92D050", "Light Green"),
    ("00B050", "Green"),
    ("00B0F0", "Light Blue"),
    ("0070C0", "Blue"),
    ("002060", "Dark Blue"),
    ("7030A0", "Purple"),
];

pub(super) fn control(session: Session, host: Host, family: &'static Family, field: Field) -> AnyView {
    let id = field.id;
    let enabled = move || read(session, |state| (family.enabled)(state, id)).unwrap_or(false);
    let hidden = move || !read(session, |state| (family.shown)(state, id)).unwrap_or(false);
    let text = move || read(session, |state| state.text(id).to_owned()).unwrap_or_default();
    let chosen = move || read(session, |state| state.choice(id).map(str::to_owned)).flatten();
    let choices = Memo::new(move |_| {
        read(session, |state| match state.field(id).map(|field| &field.kind) {
            Some(Kind::Options(list) | Kind::DropDown(list) | Kind::List(list, _) | Kind::Combo(list)
                | Kind::Palette { theme: list, .. }) => list.clone(),
            _ => Vec::new(),
        })
        .unwrap_or_default()
    });
    let pick = move |event: leptos::ev::Event| host.change(id, Value::Choice(Some(event_target_value(&event))));
    let class = format!("dna-dialog-field dna-dialog-{}", match field.kind {
        Kind::Check => "check",
        Kind::Options(_) => "options",
        Kind::DropDown(_) => "drop-down",
        Kind::List(..) => "list",
        Kind::Edit { .. } | Kind::Password { .. } | Kind::Multiline { .. } => "edit",
        Kind::Spin { .. } => "spin",
        Kind::Combo(_) => "combo",
        Kind::Color { .. } => "color",
        Kind::Palette { .. } => "palette",
        Kind::Button => "button",
        Kind::Toggle => "toggle",
        Kind::Custom => "custom",
        Kind::Note => "note",
    });
    match field.kind {
        Kind::Check => view! {
            <label class=class hidden=hidden>
                <input type="checkbox" data-field=id disabled=move || !enabled()
                    prop:checked=move || read(session, |state| state.flag(id) == Some(true)).unwrap_or(false)
                    prop:indeterminate=move || read(session, |state| state.flag(id).is_none()).unwrap_or(false)
                    on:click=move |_| host.switch(id)/>
                {label(field.label)}
            </label>
        }.into_any(),
        Kind::Options(_) => view! {
            <fieldset class=class data-field=id role="radiogroup" hidden=hidden disabled=move || !enabled()>
                {(!field.label.is_empty()).then(|| view! { <legend>{label(field.label)}</legend> })}
                {move || choices.get().into_iter().map(|choice| {
                    let value = choice.value.clone();
                    let selected = chosen().as_deref() == Some(choice.value.as_str());
                    view! {
                        <label>
                            <input type="radio" name=id value=choice.value.clone() prop:checked=selected
                                on:change=move |_| host.change(id, Value::Choice(Some(value.clone())))/>
                            {marked(choice.label)}
                        </label>
                    }
                }).collect_view()}
            </fieldset>
        }.into_any(),
        Kind::DropDown(_) => view! {
            <label class=class hidden=hidden>{label(field.label)}
                <select data-field=id disabled=move || !enabled() on:change=pick>{options(choices, chosen)}</select>
            </label>
        }.into_any(),
        Kind::List(_, rows) => view! {
            <label class=class hidden=hidden>{label(field.label)}
                <select data-field=id size=rows.to_string() disabled=move || !enabled() on:change=pick>
                    {options(choices, chosen)}
                </select>
            </label>
        }.into_any(),
        Kind::Edit { max_length } => view! {
            <label class=class hidden=hidden>{label(field.label)}
                <input type="text" data-field=id maxlength=max_length.to_string() disabled=move || !enabled()
                    prop:value=text on:input=move |event| host.change(id, Value::Text(event_target_value(&event)))/>
            </label>
        }.into_any(),
        Kind::Password { max_length } => view! {
            <label class=class hidden=hidden>{label(field.label)}
                <input type="password" autocomplete="off" data-field=id maxlength=max_length.to_string() disabled=move || !enabled()
                    prop:value=text on:input=move |event| host.change(id, Value::Text(event_target_value(&event)))/>
            </label>
        }.into_any(),
        Kind::Multiline { max_length } => view! {
            <label class=class hidden=hidden>{label(field.label)}
                <textarea data-field=id rows="5" maxlength=max_length.to_string() disabled=move || !enabled()
                    prop:value=text on:input=move |event| host.change(id, Value::Text(event_target_value(&event))) />
            </label>
        }.into_any(),
        Kind::Spin { min, max } => view! {
            <label class=class hidden=hidden>{label(field.label)}
                <input type="number" data-field=id min=min.to_string() max=max.to_string() step="1"
                    disabled=move || !enabled() prop:value=text
                    on:input=move |event| host.change(id, Value::Text(event_target_value(&event)))/>
            </label>
        }.into_any(),
        Kind::Combo(_) => view! {
            <label class=class hidden=hidden>{label(field.label)}
                <input type="text" data-field=id maxlength="255" disabled=move || !enabled() prop:value=text
                    on:input=move |event| host.change(id, Value::Text(event_target_value(&event)))/>
                <select size="6" data-field-list=id aria-label=caption(field.label).0 disabled=move || !enabled()
                    on:change=move |event| host.change(id, Value::Text(event_target_value(&event)))>
                    {options(choices, move || Some(text()))}
                </select>
            </label>
        }.into_any(),
        Kind::Color { automatic } => {
            let listed = move || {
                let current = chosen();
                let custom = current.clone().filter(|value| {
                    value != "auto" && !STANDARD_COLORS.iter().any(|(rgb, _)| rgb == value)
                });
                let entry = |value: String, name: String| {
                    let selected = current.as_deref() == Some(value.as_str());
                    view! { <option value=value selected=selected>{name}</option> }
                };
                let mut entries = vec![entry("auto".into(), automatic.into())];
                entries.extend(STANDARD_COLORS.iter().map(|(rgb, name)| entry((*rgb).into(), (*name).into())));
                entries.extend(custom.map(|rgb| entry(rgb.clone(), format!("#{rgb}"))));
                if current.is_none() {
                    // A selection of several colours shows an empty box until one is chosen.
                    entries.insert(0, view! { <option value=String::new() selected=true>{String::new()}</option> });
                }
                entries.collect_view()
            };
            view! {
                <label class=class hidden=hidden>{label(field.label)}
                    <select data-field=id disabled=move || !enabled()
                        on:change=move |event| {
                            let value = event_target_value(&event);
                            if !value.is_empty() { host.change(id, Value::Choice(Some(value))); }
                        }>{listed}</select>
                    <input type="color" data-field-more=id aria-label="More Colors" disabled=move || !enabled()
                        prop:value=move || chosen().filter(|value| value != "auto").map_or_else(|| "#000000".to_owned(), |rgb| format!("#{rgb}"))
                        on:input=move |event| {
                            let value = event_target_value(&event);
                            host.change(id, Value::Choice(Some(value.trim_start_matches('#').to_ascii_uppercase())));
                        }/>
                </label>
            }.into_any()
        }
        Kind::Palette { none, .. } => {
            let swatch = move |value: String, name: String| {
                let digits = value.rsplit(':').next().unwrap_or_default().to_owned();
                let picked = value.clone();
                view! {
                    <input type="radio" name=id value=value aria-label=name.clone() title=name
                        class="dna-dialog-swatch" style:--dna-swatch=format!("#{digits}")
                        disabled=move || !enabled()
                        prop:checked=move || chosen().as_deref() == Some(picked.as_str())
                        on:change=pick/>
                }
            };
            let standard = || STANDARD_COLORS[2..].iter();
            // A color from neither part of the palette shows beside More Colors.
            let custom = move || chosen().filter(|value| {
                value != "none" && !standard().any(|(rgb, _)| rgb == value)
                    && choices.with(|theme| theme.iter().all(|entry| entry.value != *value))
            });
            view! {
                <fieldset class=class data-field=id hidden=hidden>
                    <legend>{label(field.label)}</legend>
                    <label hidden=none.is_empty()><input type="radio" name=id value="none" disabled=move || !enabled()
                        prop:checked=move || chosen().as_deref() == Some("none") on:change=pick/>{none}</label>
                    <p>"Theme Colors"</p>
                    <div class="dna-dialog-swatches">
                        {move || choices.get().into_iter().map(|entry| swatch(entry.value, entry.label)).collect_view()}
                    </div>
                    <p>"Standard Colors"</p>
                    <div class="dna-dialog-swatches">
                        {standard().map(|(rgb, name)| swatch((*rgb).into(), (*name).into())).collect_view()}
                    </div>
                    <label>"More Colors"
                        <input type="color" data-field-more=id disabled=move || !enabled()
                            prop:value=move || format!("#{}", chosen().filter(|value| value != "none")
                                .and_then(|value| value.rsplit(':').next().map(str::to_owned)).unwrap_or_else(|| "000000".into()))
                            on:input=move |event| {
                                let value = event_target_value(&event);
                                host.change(id, Value::Choice(Some(value.trim_start_matches('#').to_ascii_uppercase())));
                            }/>
                        {move || custom().map(|value| {
                            let digits = value.rsplit(':').next().unwrap_or_default().to_owned();
                            swatch(value, format!("Custom color #{digits}"))
                        })}
                    </label>
                </fieldset>
            }.into_any()
        }
        Kind::Button => view! {
            <button type="button" class=class data-field=id hidden=hidden disabled=move || !enabled()
                on:click=move |_| host.press(session, id)>{label(field.label)}</button>
        }.into_any(),
        Kind::Toggle => view! {
            <button type="button" class=class data-field=id hidden=hidden disabled=move || !enabled()
                aria-pressed=move || match chosen().as_deref() {
                    None => "mixed",
                    Some("none") => "false",
                    Some(_) => "true",
                }
                on:click=move |_| host.press(session, id)>{label(field.label)}</button>
        }.into_any(),
        Kind::Custom => view! {
            <div class=class data-field=id hidden=hidden>
                {(!field.label.is_empty()).then(|| label(field.label))}
                {(family.custom)(session, id)}
            </div>
        }.into_any(),
        Kind::Note => view! { <p class=class data-field=id hidden=hidden>{field.label}</p> }.into_any(),
    }
}
