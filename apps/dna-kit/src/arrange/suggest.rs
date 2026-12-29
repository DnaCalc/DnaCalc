//! What the open workbook suggests of this window, tried on before it is kept.
//!
//! A suggestion waits as an offer and moves nothing. While it is tried, the window follows it instead of the
//! person's settings, and what was there before is put back when the person discards it, or opens another
//! workbook. Only the person's word saves it, for themselves or in the file.

use calc_skin::query::ViewPartFacts;
use calc_skin::{Batch, Change, Coverage, PresentationChange, Stamp};
use dna_skin_runtime::Live;
use dna_skin_runtime::suggestion::{self, Suggestion};

use super::*;
use crate::session::Places;
use crate::dock;

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub suggestion: Suggestion,
    /// The workbook's views whose ID the window has already, each with an ID that is free.
    pub clashes: Vec<(ViewId, ViewId)>,
    /// What the suggestion needs and this window or this workbook does not have.
    pub missing: Vec<String>,
    /// How many keys the workbook's views set for themselves.
    pub keys: usize,
    pub can_try: bool,
}

/// A suggestion the window follows for now.
#[derive(Clone, Debug, PartialEq)]
pub struct Trial {
    pub suggestion: Suggestion,
    /// The workbook states exactly this.
    pub in_file: bool,
    origin: Origin,
}

#[derive(Clone, Debug, PartialEq)]
enum Origin {
    /// What the workbook stated when the person tried it, before an ID was changed for this window.
    Workbook(Suggestion),
    /// The person's own draft of a view. The arrangement has to change only where it would not offer the view.
    Draft(Option<Arrangement>),
}

type Stated = Result<Suggestion, String>;

#[derive(Clone, Copy)]
struct Suggesting {
    trial: RwSignal<Option<Trial>>,
    /// The person said no to this statement of this workbook.
    dismissed: RwSignal<Option<(WorkbookId, Stated)>>,
    /// IDs the person gave to views of this workbook.
    renamed: RwSignal<Option<(WorkbookId, Vec<(ViewId, ViewId)>)>>,
    before: StoredValue<Option<Before>, LocalStorage>,
}

struct Before {
    places: Places,
    panels: dock::Panels,
}

impl Default for Suggesting {
    fn default() -> Self {
        Self {
            trial: RwSignal::new(None),
            dismissed: RwSignal::new(None),
            renamed: RwSignal::new(None),
            before: StoredValue::new_local(None),
        }
    }
}

impl Held {
    pub(super) fn known(&self) -> Vec<&ViewManifest> {
        // DNA Calc's own views are not among them: a workbook brings and takes views of the installation and
        // of the person only.
        let bundled = self.deployment.as_ref().ok().and_then(Option::as_ref).map_or(&[][..], |given| &given.bundled_views);
        let own = self.settings.current().map_or(&[][..], |own| &own.views);
        bundled.iter().chain(own).collect()
    }

    /// The person's settings as they would be with a suggestion in them.
    pub(super) fn over(&self, suggestion: &Suggestion) -> workspace::Workspace {
        let mut settings = self.settings.current().cloned().unwrap_or_default();
        adopt(&mut settings, &suggestion.views, self.deployment.as_ref().ok().and_then(Option::as_ref));
        settings.arrangement = Some(suggestion.arrangement.clone());
        settings.deployment = self.amended();
        settings
    }

    /// The revision of the installation's arrangement that the person's takes the place of.
    pub(super) fn amended(&self) -> Option<String> {
        self.deployment.as_ref().ok()?.as_ref().filter(|given| given.arrangement.is_some()).map(|given| given.revision.clone())
    }
}

/// Adds views to the settings, each in the place of the one with its ID.
fn adopt(settings: &mut workspace::Workspace, views: &[ViewManifest], deployment: Option<&Deployment>) {
    for view in views {
        workspace::keep_view(settings, view.clone(), deployment);
    }
}

fn with_held<T>(session: Session, read: impl FnOnce(&Held) -> T) -> Result<T, String> {
    session.local::<Arranging>().held.with_value(|held| held.as_ref().map(read)).ok_or_else(|| NO_ARRANGEMENT.into())
}

/// The workbook's presentation, once all of it is here for the state the window shows.
pub(super) fn part(session: Session) -> Option<(Stamp, ViewPartFacts)> {
    let stamp = session.stamp()?;
    match session.view_part() {
        Live::Ready(answer)
            if answer.stamp.workbook == stamp.workbook && answer.stamp.view == stamp.view && answer.coverage == Coverage::Complete =>
        {
            Some((stamp, answer.body))
        }
        _ => None,
    }
}

fn stated(session: Session, part: &ViewPartFacts) -> Option<Stated> {
    suggestion::read(part, &present(session.arrangement()?)).transpose()
}

/// The window's arrangement without the views and tools that this program does not have.
fn present(now: WindowArrangement) -> Arrangement {
    let mut arrangement = now.arrangement;
    arrangement.views.retain(|id| now.resolved.entries.iter().any(|entry| entry.id == *id));
    arrangement.tools.retain(|tool| now.resolved.tools.contains(tool));
    arrangement
}

/// What the open workbook suggests, or why it cannot be followed. Nothing while a suggestion is tried on,
/// where the window follows it already, after the person said no, and where the installation decides.
pub fn offer(session: Session) -> Option<Result<Offer, String>> {
    let state = session.local::<Suggesting>();
    let arranging = session.local::<Arranging>();
    arranging.settings.track();
    let now = session.arrangement().filter(WindowArrangement::can_amend)?;
    if state.trial.with(Option::is_some) {
        return None;
    }
    let (stamp, part) = part(session)?;
    // A mini-App opens by itself, and its two commands go to and fro.
    if mini_app::stated(&part) && session.find_view(&ViewId(Arrangement::APP.into())).is_some_and(|app| app.missing(&part).is_none()) {
        return None;
    }
    let stated = stated(session, &part)?;
    if state.dismissed.with(|said| said.as_ref().is_some_and(|(workbook, what)| *workbook == stamp.workbook && *what == stated)) {
        return None;
    }
    let mut suggestion = match stated {
        Ok(suggestion) => suggestion,
        Err(reason) => return Some(Err(reason)),
    };
    with_held(session, |held| {
        let known = held.known();
        state.renamed.with(|renamed| {
            for (from, to) in renamed.iter().filter(|(workbook, _)| *workbook == stamp.workbook).flat_map(|(_, names)| names) {
                let _ = suggestion.rename(from, to, &known);
            }
        });
        if suggestion.followed(&present(now.clone()), &known) {
            return None;
        }
        let clashes: Vec<_> = suggestion.clashes(&known).into_iter().map(|id| {
            let free = suggestion.free_id(&id, &known);
            (id, free)
        }).collect();
        let mut missing = suggestion.missing.clone();
        let (as_tried, _) = untrack(|| held.resolve_as(session, Some(&suggestion)));
        missing.extend(as_tried.notes.into_iter().filter(|note| !now.notes.contains(note)));
        let need = |id: &ViewId| session.find_view(id).and_then(|view| view.missing(&part));
        missing.extend(as_tried.resolved.stages().filter_map(|id| Some(format!("{} · {}", session.view_name(id), need(id)?))));
        let can_try = clashes.is_empty() && as_tried.resolved.first.as_ref().is_some_and(|first| need(first).is_none());
        let keys = suggestion.views.iter().filter_map(|view| view.keymap.as_ref()).map(|keys| keys.bindings.len()).sum();
        Some(Ok(Offer { suggestion, clashes, missing, keys, can_try }))
    })
    .ok()
    .flatten()
}

pub fn trial(session: Session) -> Option<Trial> {
    session.local::<Suggesting>().trial.get()
}

/// Gives a view of the workbook an ID that is free here. The workbook is not changed.
pub fn rename(session: Session, from: &ViewId, to: &ViewId) -> Result<(), String> {
    let workbook = session.stamp().ok_or(NO_WORKBOOK)?.workbook;
    let mut offer = untrack(|| offer(session)).ok_or(NO_OFFER)??;
    with_held(session, |held| offer.suggestion.rename(from, to, &held.known()))??;
    session.local::<Suggesting>().renamed.update(|renamed| {
        let mut names = renamed.take().filter(|(of, _)| *of == workbook).map(|(_, names)| names).unwrap_or_default();
        names.push((from.clone(), to.clone()));
        *renamed = Some((workbook, names));
    });
    Ok(())
}

/// Opens the window as the workbook suggests, for now.
pub fn try_offer(session: Session) -> Result<(), String> {
    let offer = untrack(|| offer(session)).ok_or(NO_OFFER)??;
    if let Some((id, _)) = offer.clashes.first() {
        return Err(format!("You have another view with the ID {}. Give the workbook's view a new ID first.", id.0));
    }
    if !offer.can_try {
        return Err(offer.missing.join("\n"));
    }
    let (_, part) = untrack(|| part(session)).ok_or(READING)?;
    let stated = untrack(|| stated(session, &part)).ok_or(NO_OFFER)??;
    begin(session, Trial { suggestion: offer.suggestion, in_file: false, origin: Origin::Workbook(stated) })
}

/// Shows a view the person is writing as the window would show it. It may be a new state of one they have.
pub fn try_view(session: Session, view: ViewManifest, missing: Vec<String>) -> Result<(), String> {
    amendable(session)?;
    session.define_view(&view)?;
    let now = with_held(session, |held| held.resolve_as(session, None).0)?.arrangement;
    let id = view.id.clone();
    let mut wider = now.clone();
    if !wider.views.contains(&id) {
        wider.views.push(id.clone());
    }
    let kept = (!now.include_installed && wider != now).then(|| wider.clone());
    let arrangement = Arrangement { first: id, switch: true, ..wider };
    begin(session, Trial {
        suggestion: Suggestion { arrangement, views: vec![view], missing },
        in_file: false,
        origin: Origin::Draft(kept),
    })
}

fn begin(session: Session, trial: Trial) -> Result<(), String> {
    if session.mode().editing() || !matches!(session.seam(), crate::Seam::Idle) {
        return Err("Finish the entry first.".into());
    }
    if untrack(|| editor::is_open(session)) {
        return Err("Apply or cancel the views you are arranging first.".into());
    }
    let state = session.local::<Suggesting>();
    if state.trial.with_untracked(Option::is_none) {
        state.before.set_value(Some(Before { places: session.places(), panels: dock::panels(session) }));
    }
    follow(session, Some(trial));
    session.show_alone();
    Ok(())
}

fn follow(session: Session, trial: Option<Trial>) {
    let suggestion = trial.as_ref().map(|trial| trial.suggestion.clone());
    session.local::<Arranging>().held.update_value(|held| {
        if let Some(held) = held {
            held.trial = suggestion;
        }
    });
    session.local::<Suggesting>().trial.set(trial);
    settle(session);
}

/// Puts back what was there before the trial.
fn end(session: Session) {
    follow(session, None);
    if let Some(before) = session.local::<Suggesting>().before.try_update_value(Option::take).flatten() {
        session.put_back(before.places);
        dock::put_back(session, before.panels);
    }
}

/// Says no: to what is tried on, or to the offer. The workbook keeps its suggestion.
pub fn discard(session: Session) {
    let state = session.local::<Suggesting>();
    if state.trial.with_untracked(Option::is_some) {
        end(session);
    }
    let said = untrack(|| part(session).and_then(|(stamp, part)| Some((stamp.workbook, stated(session, &part)?))));
    if said.is_some() {
        state.dismissed.set(said);
    }
}

/// Offers again what the person said no to.
pub fn offer_again(session: Session) -> Result<(), String> {
    session.local::<Suggesting>().dismissed.set(None);
    untrack(|| offer(session)).map(|_| ()).ok_or_else(|| NO_OFFER.into())
}

/// The window shows another workbook, so what the last one suggested is no longer tried.
pub(crate) fn leave_workbook(session: Session) {
    if session.local::<Suggesting>().trial.with_untracked(Option::is_some) {
        end(session);
    }
}

/// The trial, if the workbook still states what the person saw.
fn current(session: Session) -> Result<Trial, String> {
    let trial = untrack(|| trial(session)).ok_or("Try the views on first.")?;
    if let Origin::Workbook(seen) = &trial.origin {
        let (_, part) = untrack(|| part(session)).ok_or(READING)?;
        // The reading may lean on the arrangement the window has now, which is the one tried on.
        let now = present(with_held(session, |held| held.resolve_as(session, None).0)?);
        if suggestion::read(&part, &now)?.as_ref() != Some(seen) {
            return Err("The workbook's suggestion changed. Discard this one and look again.".into());
        }
    }
    Ok(trial)
}

/// Saves what is tried on in the person's own settings.
pub fn keep_for_me(session: Session) -> Result<(), String> {
    amendable(session)?;
    let trial = current(session)?;
    let (amended, deployment) = with_held(session, |held| (held.amended(), held.deployment.clone().ok().flatten()))?;
    let arrangement = match trial.origin {
        Origin::Workbook(_) => Some(trial.suggestion.arrangement),
        Origin::Draft(kept) => kept,
    };
    let state = session.local::<Suggesting>();
    state.before.set_value(None);
    state.trial.set(None);
    session.local::<Arranging>().held.update_value(|held| {
        if let Some(held) = held {
            held.trial = None;
        }
    });
    settings(session, |settings| {
        settings.change(|workspace| {
            adopt(workspace, &trial.suggestion.views, deployment.as_ref());
            if let Some(arrangement) = arrangement {
                workspace.arrangement = Some(arrangement);
                workspace.deployment = amended;
            }
        });
    })
}

/// Makes the workbook suggest what is tried on. Whoever opens it still decides.
pub fn keep_for_file(session: Session) -> Result<(), String> {
    let trial = current(session)?;
    let suggestion = with_views(session, Suggestion { missing: Vec::new(), ..trial.suggestion.clone() })?;
    write(session, suggestion.clone(), "Suggested views with the workbook", move || {
        let state = session.local::<Suggesting>();
        if state.trial.with_untracked(|now| now.as_ref() == Some(&trial)) {
            state.trial.set(Some(Trial { in_file: true, origin: match trial.origin {
                Origin::Workbook(_) => Origin::Workbook(suggestion),
                draft => draft,
            }, ..trial }));
        }
    })
}

/// Makes the workbook suggest the arrangement this window has.
pub fn suggest(session: Session) -> Result<(), String> {
    amend_ready(session)?;
    let now = untrack(|| session.arrangement()).ok_or(NO_ARRANGEMENT)?;
    let arrangement = Arrangement { configure: true, ..now.arrangement };
    let suggestion = with_views(session, Suggestion { arrangement, views: Vec::new(), missing: Vec::new() })?;
    write(session, suggestion, "Suggested views with the workbook", || {})
}

/// Takes the workbook's suggestion out of it.
pub fn withdraw(session: Session) -> Result<(), String> {
    let (stamp, part) = untrack(|| part(session)).ok_or(READING)?;
    submit(session, stamp, "Removed the suggested views", suggestion::withdrawn(&part, stamp.view)?, || {})
}

/// The suggestion with every view document it names.
fn with_views(session: Session, mut suggestion: Suggestion) -> Result<Suggestion, String> {
    with_held(session, |held| {
        for id in &suggestion.arrangement.views {
            if !suggestion.views.iter().any(|view| view.id == *id)
                && let Some(view) = held.known().into_iter().find(|view| view.id == *id)
            {
                suggestion.views.push(view.clone());
            }
        }
        suggestion.views.sort_by_key(|view| suggestion.arrangement.views.iter().position(|id| *id == view.id));
        suggestion
    })
}

pub(super) fn write(session: Session, suggestion: Suggestion, label: &str, after: impl FnOnce() + 'static) -> Result<(), String> {
    let (stamp, part) = untrack(|| part(session)).ok_or(READING)?;
    submit(session, stamp, "Removed the suggested views", suggestion.changes(&part, stamp.view)?, after)
}

fn submit(
    session: Session, stamp: Stamp, label: &str, changes: Vec<PresentationChange>, after: impl FnOnce() + 'static,
) -> Result<(), String> {
    if !matches!(session.seam(), crate::Seam::Idle) {
        return Err("Finish the current change first.".into());
    }
    if changes.is_empty() {
        after();
        return Ok(());
    }
    session.submit_then(
        Batch {
            id: String::new(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: Some(label.into()),
            changes: changes.into_iter().map(Change::Presentation).collect(),
        },
        after,
    );
    Ok(())
}

const NO_WORKBOOK: &str = "Open a workbook first.";
const NO_OFFER: &str = "This workbook suggests no other views.";
const READING: &str = "The workbook's views are still being read.";
