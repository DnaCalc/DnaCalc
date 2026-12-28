//! Arrange views: what the person would like of this window, shown before it is applied. The window and what
//! is saved stay as they are until then, so to cancel is to forget the draft.

use calc_skin::SkinManifest;
use dna_skin_runtime::draft::{Draft, Origin, Row};
use dna_skin_runtime::skin::{self, Document};

use super::*;

const CLOSED: &str = "Open Arrange views first";

/// The screen as it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub draft: Draft,
    /// What the window would offer.
    pub would: WindowArrangement,
    pub rows: Vec<Row>,
    /// Every tool of the program: its command, its name, and whether the window would offer it.
    pub tools: Vec<(String, String, bool)>,
    /// The person may change this. Otherwise the installation holds the arrangement.
    pub open: bool,
    pub changed: bool,
    /// A view that cannot go before another one is chosen to open first.
    pub asks: Option<Asks>,
    /// What an import could not take with it, or why the last step was refused.
    pub said: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asks {
    pub view: ViewId,
    /// What could open first instead, with what the menu has before what it does not.
    pub instead: Vec<Row>,
    /// The view goes away altogether, not only from the menu.
    pub remove: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Editing {
    draft: Option<Draft>,
    asks: Option<Asks>,
    said: Vec<String>,
    /// The draft follows an arrangement taken from a file: at Apply the window opens on its first view.
    from_file: bool,
}

#[derive(Clone, Copy)]
struct Editor(RwSignal<Editing>);

impl Default for Editor {
    fn default() -> Self {
        Self(RwSignal::new(Editing::default()))
    }
}

fn state(session: Session) -> RwSignal<Editing> {
    session.local::<Editor>().0
}

fn held<T>(session: Session, read: impl FnOnce(&Held) -> Result<T, String>) -> Result<T, String> {
    session.local::<Arranging>().held.with_value(|held| read(held.as_ref().ok_or(NO_ARRANGEMENT)?))
}

pub fn is_open(session: Session) -> bool {
    state(session).with(|now| now.draft.is_some())
}

pub fn open(session: Session) -> Result<(), String> {
    if untrack(|| suggest::trial(session)).is_some() {
        return Err("Keep or discard the views you are trying on first.".into());
    }
    let draft = held(session, |held| Ok(Draft::new(held.settings.current().cloned())))?;
    state(session).set(Editing { draft: Some(draft), ..Editing::default() });
    Ok(())
}

/// Forgets the draft. Nothing it changed was in the window or in the settings.
pub fn cancel(session: Session) -> bool {
    let open = state(session).with_untracked(|now| now.draft.is_some());
    if open {
        state(session).set(Editing::default());
    }
    open
}

/// The answer to a question comes before anything else, so Escape takes the question back first.
pub fn escape(session: Session) -> bool {
    if state(session).with_untracked(|now| now.asks.is_some()) {
        state(session).update(|now| now.asks = None);
        return true;
    }
    cancel(session)
}

fn would(session: Session, draft: &Draft) -> Result<WindowArrangement, String> {
    held(session, |held| Ok(held.resolve_with(session, Some(draft.over(held.amended()))).0))
}

pub fn shown(session: Session) -> Option<Shown> {
    session.local::<Arranging>().settings.track();
    let Editing { draft, asks, said, .. } = state(session).get();
    let draft = draft?;
    let would = would(session, &draft).ok()?;
    let (stages, given, tools, changed) = held(session, |held| {
        let given: Vec<ViewManifest> = held.given().into_iter().flat_map(|given| given.came()).cloned().collect();
        Ok((held.stages.clone(), given, held.tools.clone(), draft.changed(held.amended())))
    })
    .ok()?;
    let row = |id: &ViewId| {
        let document = |views: &[ViewManifest]| views.iter().find(|view| view.id == *id).cloned();
        let entry = would.resolved.entries.iter().find(|entry| entry.id == *id);
        let (name, origin, problem) = if stages.contains(id) {
            (session.view_name(id), Some(Origin::BuiltIn), None)
        } else if let Some((view, origin)) = document(&given).map(|view| (view, Origin::Installation))
            .or_else(|| document(&draft.views).map(|view| (view, Origin::Personal)))
        {
            let problem = session.define_view(&view).err();
            (crate::session::shown_name(&id.0, &view.name), Some(origin), problem)
        } else {
            (id.0.clone(), None, Some("This program does not have it".to_owned()))
        };
        Row { id: id.clone(), name, origin, included: entry.is_some(), first: would.resolved.first.as_ref() == Some(id), problem, looks: false }
    };
    let mut rows: Vec<Row> = would.resolved.entries.iter().map(|entry| row(&entry.id)).collect();
    // The rest of what is installed stands below, to be added.
    let known = stages.iter().chain(given.iter().chain(&draft.views).map(|view| &view.id));
    // One of DNA Calc's own views is among the stages and has a document as it came: one row all the same.
    // A view that is a panel only is not offered as a view; it is listed when the arrangement names it.
    for id in known.filter(|id| !calc_skin::Arrangement::PANEL_ONLY.contains(&id.0.as_str())) {
        if !rows.iter().any(|row| row.id == *id) {
            rows.push(row(id));
        }
    }
    one_grid(&mut rows);
    let docks = session.docks();
    let tools = tools.into_iter().map(|command| {
        let label = docks.iter().find(|dock| dock.command == command).map_or_else(|| command.clone(), |dock| dock.label.to_string());
        let on = would.resolved.tools.contains(&command);
        (command, label, on)
    }).collect();
    Some(Shown { open: would.can_amend(), changed, draft, would, rows, tools, asks, said })
}

/// The Grid with the ribbon and the Grid with menus are one line, as they are one entry in the menu. Where an
/// arrangement has only one of them, each keeps its own line.
fn one_grid(rows: &mut Vec<Row>) {
    let at = |menus| rows.iter().position(|row| row.id == workspace::grid_look(menus) && row.problem.is_none());
    let (Some(ribbon), Some(menus)) = (at(false), at(true)) else { return };
    if rows[ribbon].included != rows[menus].included {
        return;
    }
    rows[ribbon].first |= rows[menus].first;
    rows[ribbon].looks = true;
    rows.remove(menus);
}

/// Changes the draft. What it says is shown with it, and a refused step leaves the draft as it was.
fn step(session: Session, change: impl FnOnce(&mut Draft, &WindowArrangement) -> Result<Vec<String>, String>) -> Result<(), String> {
    amendable(session)?;
    let state = state(session);
    let mut draft = state.with_untracked(|now| now.draft.clone()).ok_or(CLOSED)?;
    let now = untrack(|| would(session, &draft))?;
    match change(&mut draft, &now) {
        Ok(said) => {
            let from_file = state.with_untracked(|now| now.from_file);
            state.set(Editing { draft: Some(draft), asks: None, said, from_file });
            Ok(())
        }
        Err(reason) => {
            state.update(|now| now.said = vec![reason.clone()]);
            Err(reason)
        }
    }
}

/// A simple change of the draft.
pub fn edit(session: Session, change: impl FnOnce(&mut Draft, &WindowArrangement)) -> Result<(), String> {
    step(session, |draft, now| {
        change(draft, now);
        Ok(Vec::new())
    })
}

/// Follows one of the published arrangements, or with `None` what applies without a choice.
pub fn follow(session: Session, preset: Option<Arrangement>) -> Result<(), String> {
    step(session, |draft, _| {
        draft.follow(preset);
        Ok(Vec::new())
    })
    .inspect(|()| state(session).update(|now| now.from_file = false))
}

/// Leaves a view out of the window, or removes one of the person's own. Where the window opens on it, the
/// draft waits for the view to open instead.
pub fn drop_view(session: Session, view: &ViewId, remove: bool) -> Result<(), String> {
    let now = untrack(|| shown(session)).ok_or(CLOSED)?;
    if Draft::needs_another(&now.would, view) {
        amendable(session)?;
        let instead: Vec<Row> = now.rows.into_iter().filter(|row| row.id != *view && row.problem.is_none()).collect();
        if instead.is_empty() {
            return Err("There is no other view that can open".into());
        }
        state(session).update(|now| now.asks = Some(Asks { view: view.clone(), instead, remove }));
        return Ok(());
    }
    drop_now(session, view, remove, None)
}

/// The person chose the view to open instead.
pub fn replace_with(session: Session, next: &ViewId) -> Result<(), String> {
    let asks = state(session).with_untracked(|now| now.asks.clone()).ok_or("Nothing waits for another view")?;
    drop_now(session, &asks.view, asks.remove, Some(next))
}

/// The view stays after all.
pub fn keep_view(session: Session) {
    state(session).update(|now| now.asks = None);
}

fn drop_now(session: Session, view: &ViewId, remove: bool, next: Option<&ViewId>) -> Result<(), String> {
    step(session, |draft, now| {
        if remove { draft.remove(now, view, next)? } else { draft.leave_out(now, view, next)? }
        Ok(Vec::new())
    })
}

pub fn rename(session: Session, view: &ViewId, name: &str) -> Result<(), String> {
    step(session, |draft, _| draft.rename(view, name).map(|()| Vec::new()))
}

/// A view document of the draft or of the installation, as a file holds it.
fn document(session: Session, view: &ViewId) -> Result<ViewManifest, String> {
    let own = state(session).with_untracked(|now| now.draft.as_ref()?.views.iter().find(|held| held.id == *view).cloned());
    let given = held(session, |held| Ok(held.given().and_then(|given| given.came().find(|held| held.id == *view).cloned())))?;
    let changed = state(session).with_untracked(|now| Some(now.draft.as_ref()?.changed.iter().find(|held| held.view.id == *view)?.view.clone()));
    own.or(changed).or(given).ok_or_else(|| format!("{} has no document to copy", session.view_name(view)))
}

/// Undo customization, as a step of the draft: the view is as it came once the draft is applied.
pub fn undo_customization(session: Session, view: &ViewId) -> Result<(), String> {
    step(session, |draft, _| match draft.undo_customization(view) {
        true => Ok(Vec::new()),
        false => Err("It is as it came".into()),
    })
}

/// The same for every view that came with the installation.
pub fn undo_all_customization(session: Session) -> Result<(), String> {
    step(session, |draft, _| match draft.undo_all_customization() {
        0 => Err("Every view is as it came".into()),
        _ => Ok(Vec::new()),
    })
}

pub fn duplicate(session: Session, view: &ViewId) -> Result<(), String> {
    let mut copy = document(session, view)?;
    copy.name = format!("{} copy", copy.name);
    // The copy of one of DNA Calc's own views is a view of the person's own, with an ID of that kind.
    if !copy.id.0.starts_with("custom.") {
        copy.id = dna_skin_runtime::starters::wanted_id(&copy.name);
    }
    add(session, copy, Vec::new())
}

fn add(session: Session, view: ViewManifest, mut said: Vec<String>) -> Result<(), String> {
    // A file with the bare ID of one of DNA Calc's own views is somebody's version of that view. It does not
    // come in as a view of the person's own, and this window changes such a view with Customize.
    if !view.id.0.starts_with("custom.") {
        return Err(format!("{} is a version of a view that comes with DNA Calc. Give it an ID that starts with custom. to add it as a view of your own.", view.name));
    }
    let given = held(session, |held| Ok(held.given().cloned()))?;
    step(session, |draft, now| {
        let (wanted, name) = (view.id.clone(), view.name.clone());
        session.define_view(&view)?;
        match draft.add(now, view, given.as_ref()) {
            None => said.push(format!("{name} is there already.")),
            Some(id) if id != wanted => said.push(format!("{name} has the ID {}, because {} is taken.", id.0, wanted.0)),
            Some(_) => {}
        }
        Ok(said)
    })
}

/// Adds the view in a file, the view a skin can become, or the arrangement in a file.
pub fn import(session: Session, source: &str) -> Result<(), String> {
    let read = session.validate_declaration(source).and_then(|read| match read.document {
        Document::View(view) => add(session, *view, Vec::new()),
        Document::Skin(skin) => add_skin(session, &skin),
        Document::Arrangement(arrangement) => step(session, |draft, _| {
            draft.follow(Some(arrangement));
            Ok(Vec::new())
        })
        .inspect(|()| state(session).update(|now| now.from_file = true)),
        Document::Page(_) => Err("A page belongs to a workbook. Try it on in the Studio.".into()),
    });
    read.inspect_err(|reason| state(session).update(|now| now.said = vec![reason.clone()]))
}

/// Adds the view that a skin can become. The skin stays where it is kept.
pub fn add_skin(session: Session, skin: &SkinManifest) -> Result<(), String> {
    let (view, lost) = skin::as_view(skin, ViewId(format!("custom.{}", skin.id)));
    let said = std::iter::once(format!("{} is a skin. It became a view of your own.", skin.name)).chain(lost).collect();
    add(session, view, said)
}

/// A view's document, or with `None` the arrangement of the draft, as the text of a file.
pub fn export(session: Session, view: Option<&ViewId>) -> Result<String, String> {
    let text = match view {
        Some(view) => serde_json::to_string_pretty(&document(session, view)?),
        None => {
            let draft = state(session).with_untracked(|now| now.draft.clone()).ok_or(CLOSED)?;
            serde_json::to_string_pretty(&untrack(|| would(session, &draft))?.arrangement)
        }
    };
    text.map_err(|error| error.to_string())
}

/// Saves the draft in one step, and the window follows it. An arrangement that came from a file says where the
/// window opens, and a person who brings one expects to see it: the window goes to that view at once.
pub fn apply(session: Session) -> Result<(), String> {
    let draft = state(session).with_untracked(|now| now.draft.clone()).ok_or(CLOSED)?;
    let opens = state(session)
        .with_untracked(|now| now.from_file)
        .then(|| untrack(|| would(session, &draft)).ok().and_then(|would| would.resolved.first))
        .flatten();
    let refuse = |reason: String| {
        state(session).update(|now| now.said = reason.lines().map(str::to_owned).collect());
        reason
    };
    if held(session, |held| Ok(draft.changed(held.amended())))? {
        amend_ready(session)?;
        let next = held(session, |held| {
            if held.settings.current() != draft.base.as_ref() {
                return Err("Your saved views changed while this was open. Cancel, and arrange them again.".into());
            }
            let next = draft.over(held.amended());
            held.with_registered(session, &RefCell::default(), |registered| workspace::check(&next, held.given(), registered))?;
            Ok(next)
        })
        .map_err(refuse)?;
        for view in &draft.views {
            session.define_view(view).map_err(|reason| refuse(format!("{} · {reason}", view.name)))?;
        }
        state(session).set(Editing::default());
        settings(session, |settings| settings.change(|workspace| *workspace = next))?;
        if let Some(first) = opens {
            session.show(first);
        }
        return Ok(());
    }
    state(session).set(Editing::default());
    Ok(())
}
