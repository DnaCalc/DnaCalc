//! The frame every Classic dialog is drawn in, and the commands that open and close it.
//!
//! A dialog family is a [`Family`]: its fields, what it reads from the workbook before it shows
//! them, and the one typed change its OK commits. The frame owns everything else: the modal
//! element, the tab strip, the access keys, Enter and Escape, the alert line and the probe.
//! A session shows one dialog at a time, as Excel does.

use super::model::{FieldId, Focus, KeyAction, Spec, State, Value};
use crate::session::DraftInsertion;
use crate::{Live, Seam, Session, ViewCommand};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{Batch, Change, ModelChange, Operation, Revision, SourceRef, Stamp, WorkbookId};
use dna_skin_runtime::commands::KeyInput;
use leptos::prelude::*;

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

    /// Whether an answer fills a dialog that opens on this target. A program, a macro or live data can change the
    /// workbook between the command and the answer, and the dialog then shows the later state.
    pub fn opens_on(&self, stamp: Stamp) -> bool {
        stamp.workbook == self.workbook && stamp.model >= self.revision
    }

    /// Whether an answer tells of a change after the dialog opened. The workbook sends an answer again only when it
    /// differs, so an earlier one still holds.
    pub fn changed_by(&self, stamp: Stamp) -> bool {
        stamp.workbook != self.workbook || stamp.model > self.revision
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
    /// A Goal Seek: in its own window when it calls macros or add-in functions, and else as this edit.
    Seek(Batch),
    /// The number that the search in that window has found.
    Found,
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
    /// The person's own settings for what depends on the computer: whether Aptos is shown in Morrow Sans, whether the card
    /// for a missing font is shown, and as which processor and version of Excel to calculate. What is absent stays.
    Compatibility { own: Option<bool>, card: Option<bool>, processor: Option<calc_skin::Processor>, excel: Option<u32> },
    /// Change what macros may do, in the open workbook and in those the person has not decided about.
    MacroSecurity(crate::dialogs::macro_security::Change),
    /// Let tables do this by themselves, and keep that as the person's own setting.
    TableTyping(calc_skin::TableTyping),
    /// Send the person's report. The workbook has no part in it.
    Report { note: String, doing: String, email: String, remember: bool },
    /// Move the selection to an address, as Go To does.
    GoTo(String),
    /// Insert text at the formula editor's opening selection, leaving its draft uncommitted.
    InsertDraft(String),
    /// A character at the caret of the draft, or at the end of the active cell's entry.
    Symbol(String),
    /// Begin a call of this function at the editor's opening selection, or as a new entry of the active cell.
    Function(String),
    /// Go on typing this in the active cell.
    Draft(String),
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
    /// The first field has the focus: the dialog hears its own keys.
    pub(super) hears: RwSignal<bool>,
    /// The keys that were pressed before that.
    pub(super) early: RwSignal<Vec<KeyInput>>,
    /// The tab each dialog showed when it last closed: Excel reopens a dialog on it.
    last_tab: RwSignal<Vec<(&'static str, &'static str)>>,
    /// The size that the person gave the dialog, in points. It isn't smaller than what it shows needs.
    pub(super) size: RwSignal<Option<(f64, f64)>>,
    /// The sizes of the dialogs that were open before, which they have again.
    sizes: RwSignal<Vec<(&'static str, (f64, f64))>>,
    pub(super) element: NodeRef<leptos::html::Dialog>,
    /// The dialog is folded to the box that takes cells.
    pub(super) folded: RwSignal<bool>,
    /// The box that takes cells now.
    pub(super) pointing: RwSignal<Option<FieldId>>,
    /// The box for cells that had the focus last.
    pub(super) focused: RwSignal<Option<FieldId>>,
    /// Counts how often OK became the answer that is next, and so gets the focus.
    pub(super) to_accept: RwSignal<u32>,
}

/// Whether the dialog has a box that takes cells: it leaves the worksheet in reach.
pub(super) fn picks(spec: &Spec) -> bool {
    spec.tabs.iter().flat_map(|tab| &tab.fields).any(|field| field.picks.is_some())
}

#[derive(Clone, Copy)]
struct DialogDraft(StoredValue<Option<DraftInsertion>, LocalStorage>);

impl Default for DialogDraft {
    fn default() -> Self {
        Self(StoredValue::new_local(None))
    }
}

impl Host {
    pub(super) fn family(self) -> Option<&'static Family> {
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

/// Keeps a key for a dialog that is still opening. Escape needs no field to have the focus.
pub(crate) fn opening_takes(session: Session, input: &KeyInput) -> bool {
    let host = session.local::<Host>();
    if host.family().is_none() || host.hears.get_untracked() {
        return false;
    }
    if input.key == "Escape" {
        cancel(session);
    } else if !matches!(input.key.as_str(), "Shift" | "Control" | "Alt" | "Meta") {
        host.early.update(|early| early.push(input.clone()));
    }
    true
}

/// Opens a dialog over `resolve`'s target, whatever is selected.
pub fn open_with_target(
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
    let sheets = untrack(|| session.summary()).map(|book| book.sheets).unwrap_or_default();
    state.sheets = sheets.into_iter().filter(|sheet| sheet.worksheet).map(|sheet| (sheet.sheet, sheet.name)).collect();
    if let Some((_, tab)) = host.last_tab.get_untracked().into_iter().find(|(id, _)| *id == family.id)
        && let Some(index) = state.spec.tabs.iter().position(|candidate| candidate.id == tab)
    {
        state.show(index);
    }
    host.size.set(host.sizes.with_untracked(|sizes| sizes.iter().find(|(id, _)| *id == family.id).map(|(_, size)| *size)));
    host.state.set(Some(state));
    host.ready.set(false);
    host.failure.set(None);
    // Only a page has the canvas whose first field takes the focus.
    host.hears.set(!cfg!(target_arch = "wasm32"));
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
                if std::ptr::eq(family, &crate::dialogs::insert_function::FAMILY) {
                    return crate::dialogs::insert_function::open(session);
                }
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
        Live::Ready(()) => {
            // The fields show the workbook as it is now, so OK acts on this revision.
            if let Some(stamp) = untrack(|| session.stamp()).filter(|stamp| target.opens_on(*stamp)) {
                host.target.set(Some(Target { revision: stamp.model, ..target }));
            }
            host.ready.set(true);
        }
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

/// Writes what the dialog itself found out beside a field. What it says about an entry stays.
pub(crate) fn note(session: Session, id: FieldId, text: String) {
    let host = session.local::<Host>();
    if host.state.with_untracked(|state| state.as_ref().is_some_and(|state| state.text(id) != text)) {
        host.state.update(|state| {
            if let Some(state) = state {
                let message = state.message.take();
                state.set_text(id, text);
                state.message = message;
            }
        });
    }
}

/// The box for cells that has the focus, or had it last.
pub(crate) fn focused(session: Session) -> Option<FieldId> {
    session.local::<Host>().focused.get()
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
        Commit::Nothing | Commit::LineColor(_) | Commit::FillLists(_) | Commit::GoTo(_) | Commit::Report { .. } | Commit::SelectSpecial { .. }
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
    let commit = match commit {
        Commit::Seek(batch) => match crate::dialogs::goal_seek::proceed(session, &target, batch) {
            Some(commit) => commit,
            None => return Ok(()),
        },
        Commit::Found => crate::dialogs::goal_seek_status::accept(session).ok_or("The search is still going on.")?,
        commit => commit,
    };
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
    if family.id != "report" {
        crate::steps::note(session, "Pressed OK in ", family.label.trim_end_matches(['…', '.']));
    }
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
        Commit::Compatibility { own, card, processor, excel } => {
            if let Some(own) = own {
                crate::fonts::choose(own);
            }
            if let Some(card) = card {
                crate::notice::show(crate::fonts::NOTICE, card);
            }
            if let Some(processor) = processor {
                crate::processor::choose(session, processor);
            }
            if let Some(version) = excel {
                crate::excel_version::choose(session, version);
            }
        }
        Commit::MacroSecurity(change) => crate::dialogs::macro_security::apply(session, change),
        Commit::TableTyping(typing) => crate::table_typing::choose(session, typing),
        Commit::Report { note, doing, email, remember } => crate::dialogs::report::submit(session, note, doing, email, remember),
        Commit::GoTo(address) => session.go_to_typed(address),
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
        Commit::Draft(text) => session.begin_edit(target.active, Some(text)),
        Commit::LineColor(color) => session.local::<crate::border_pen::BorderPen>().choose(|stroke| stroke.color = color),
        Commit::Press(_) | Commit::Seek(_) | Commit::Found => {}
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

/// Whether the open dialog's OK can be pressed. Once it can, it has the focus.
pub(crate) fn allow(session: Session, accepts: bool) {
    let host = session.local::<Host>();
    host.state.update(|state| {
        if let Some(state) = state {
            state.accepts = accepts;
        }
    });
    if accepts {
        host.to_accept.update(|count| *count += 1);
    }
}

pub(super) fn cancel(session: Session) {
    if session.local::<Host>().family().is_some() && !matches!(session.seam(), Seam::Idle) {
        session.cancel();
    } else {
        let typed = crate::dialogs::function_arguments::typed(session);
        if let Some(family) = session.local::<Host>().family().filter(|family| family.id != "report") {
            crate::steps::note(session, "Closed ", family.label.trim_end_matches(['…', '.']));
        }
        close(session);
        if let Some((at, text)) = typed {
            session.begin_edit(at, Some(text));
        }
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
    host.sizes.update(|sizes| {
        sizes.retain(|(id, _)| *id != family.id);
        sizes.extend(host.size.get_untracked().map(|size| (family.id, size)));
    });
    host.family.set(None);
    host.target.set(None);
    host.state.set(None);
    host.ready.set(false);
    host.submitted.set(false);
    host.confirmation.set(None);
    host.failure.set(None);
    host.early.set(Vec::new());
    host.folded.set(false);
    host.pointing.set(None);
    host.focused.set(None);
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

fn frame(session: Session, host: Host, family: &'static Family) -> AnyView {
    let picks = host.state.with_untracked(|state| state.as_ref().is_some_and(|state| self::picks(&state.spec)));
    if family.modal && !picks {
        super::show_modal(host.element);
    } else {
        super::show_docked(host.element);
    }
    Effect::new(move |_| poll(session));
    let pick = session.local::<crate::range_pick::RangePick>();
    let folded = Memo::new(move |was| {
        let folded = picks && (host.folded.get() || pick.drawing());
        if folded && was != Some(&true) {
            super::pin(host.element);
        }
        folded
    });
    let spec: Spec = host.state.with_untracked(|state| state.as_ref().map(|state| state.spec.clone())).unwrap_or(Spec {
        id: family.id,
        title: family.label,
        tabs: Vec::new(),
        accept: "OK",
    });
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
    let body = super::canvas::body(session, host, family, folded, waiting.into_any(), message.into_any());
    view! {
        <dialog class="dna-workbook-dialog dna-dialog dna-dialog-drawn" class:dna-dialog-docked=!family.modal node_ref=host.element
            class:dna-dialog-picks=picks class:dna-dialog-folded=move || folded.get()
            data-dnacalc="dialog" data-dialog=family.id
            data-dna-action-field aria-labelledby="dna-dialog-title"
            data-dialog-ready=move || if ready() { "true" } else { "false" }
            aria-busy=move || host.applying(session).to_string()
            on:cancel=move |event: leptos::ev::Event| { event.prevent_default(); cancel(session); }
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                event.stop_propagation();
                if opening_takes(session, &crate::session::key_input(&event)) {
                    event.prevent_default();
                }
            }
            on:keyup=move |event: leptos::ev::KeyboardEvent| event.stop_propagation()>
            {super::heading("dna-dialog-title", host.element, move || spec.title.to_owned())}
            {body}
        </dialog>
    }.into_any()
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

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::CalcGeneration;

    /// A program changes the workbook just before or while a dialog opens.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_dialog_opens_on_an_answer_later_than_its_command() {
        let at = Key(0, 1, 3, 3);
        let target = Target { workbook: WorkbookId(1), revision: Revision(4), sheet: Sheet(0, 1), areas: vec![Area(at, at)], active: at };
        let stamp = |workbook, model| Stamp { workbook: WorkbookId(workbook), model: Revision(model), view: Revision(0), calc: CalcGeneration(0) };
        assert!(target.opens_on(stamp(1, 4)) && target.opens_on(stamp(1, 5)));
        assert!(!target.opens_on(stamp(1, 3)) && !target.opens_on(stamp(2, 4)));
        assert!(target.changed_by(stamp(1, 5)) && target.changed_by(stamp(2, 4)));
        assert!(!target.changed_by(stamp(1, 4)) && !target.changed_by(stamp(1, 3)));
    }
}
