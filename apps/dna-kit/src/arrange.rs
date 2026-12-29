//! The arrangement a window follows: read before anything is drawn, and asked wherever a view or a tool opens.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use calc_skin::{Arrangement, ViewId, ViewManifest, WorkbookId};
use dna_skin_runtime::definition::Definition;
use dna_skin_runtime::suggestion::Suggestion;
use dna_skin_runtime::workspace::{self, Condition, Deployment, Registered, Settings, SettingsStore, WindowArrangement};
use leptos::prelude::*;

use crate::{Registry, Session};

pub mod editor;
pub mod grid;
pub mod mini_app;
pub mod qat;
pub mod ribbon;
pub mod suggest;

const NO_ARRANGEMENT: &str = "This window has no arrangement";

/// What the program that starts a window gives it. Nothing here comes from a workbook.
pub struct Startup {
    /// The installation's own statement, or why it could not be read.
    pub deployment: Result<Option<Deployment>, String>,
    /// Where the person's settings are kept.
    pub settings: Option<Box<dyn SettingsStore>>,
    /// Closes the window, where the program can.
    pub close: Option<Rc<dyn Fn()>>,
}

impl Default for Startup {
    fn default() -> Self {
        Self { deployment: Ok(None), settings: None, close: None }
    }
}

struct Held {
    deployment: Result<Option<Deployment>, String>,
    settings: Settings,
    /// Followed instead of the person's settings until they keep or discard it.
    trial: Option<Suggestion>,
    /// The open workbook's App alone, while the window shows nothing else of it.
    app: Option<Suggestion>,
    stages: Vec<ViewId>,
    tools: Vec<String>,
    /// The commands that open a view or a tool, by the view or the tool's own command.
    commands: Vec<(Owner, String)>,
    close: Option<Rc<dyn Fn()>>,
}

enum Owner {
    View(ViewId),
    Tool(String),
    /// The panel of a view that is a panel only: offered as a tool, and also wherever the view is offered.
    Panel(ViewId, String),
}

#[derive(Clone, Copy)]
struct Arranging {
    held: StoredValue<Option<Held>, LocalStorage>,
    /// Moves with every change to the settings, saved or not.
    settings: RwSignal<u64>,
}

impl Default for Arranging {
    fn default() -> Self {
        Self { held: StoredValue::new_local(None), settings: RwSignal::new(0) }
    }
}

impl Held {
    fn new(registry: &Registry, startup: Startup) -> Self {
        let views = registry.views();
        let mut commands = Vec::new();
        let mut panels = Vec::new();
        for spec in &views {
            commands.push((Owner::View(spec.id.clone()), format!("view.{}", spec.id.0)));
            // A panel that belongs to a view goes with it. The panel of a view that is a panel only is a tool
            // of the window, offered beside any view.
            if let Some(dock) = registry.find(&spec.id).and_then(|view| view.dock()) {
                let owner = || match Arrangement::PANEL_ONLY.contains(&spec.id.0.as_str()) {
                    true => Owner::Panel(spec.id.clone(), dock.command.clone()),
                    false => Owner::View(spec.id.clone()),
                };
                commands.extend(dock.panel.as_ref().map(|panel| (owner(), panel.visibility_command.to_owned())));
                commands.push((owner(), dock.command.clone()));
                if Arrangement::PANEL_ONLY.contains(&spec.id.0.as_str()) {
                    panels.push(dock.command);
                }
            }
        }
        let mut tools: Vec<String> = registry.tool_docks().map(|dock| dock.command.clone()).collect();
        commands.extend(tools.iter().map(|tool| (Owner::Tool(tool.clone()), tool.clone())));
        tools.extend(panels);
        // The views that are nothing but blocks, each as the document a person's version starts from.
        let built_in: Vec<ViewManifest> = registry.compositions.iter().filter_map(|own| own.document()).collect();
        Self {
            // An installation that states its own views and arrangement is taken as it is.
            deployment: startup.deployment.map(|given| {
                let mut given = given.unwrap_or_else(workspace::product);
                given.built_in = built_in;
                Some(given)
            }),
            settings: Settings::open(startup.settings),
            trial: None,
            app: None,
            stages: views.into_iter().map(|spec| spec.id).collect(),
            tools,
            commands,
            close: startup.close,
        }
    }

    /// `opens` receives every view document this window can open.
    fn with_registered<T>(&self, session: Session, opens: &RefCell<Vec<Rc<Definition>>>, run: impl FnOnce(&Registered<'_>) -> T) -> T {
        let tools: Vec<&str> = self.tools.iter().map(String::as_str).collect();
        let custom = |view: &ViewManifest| {
            opens.borrow_mut().push(session.define_view(view)?);
            Ok(())
        };
        run(&Registered { stages: &self.stages, tools: &tools, custom: &custom })
    }

    fn resolve(&self, session: Session) -> (WindowArrangement, Vec<Rc<Definition>>) {
        self.resolve_as(session, self.trial.as_ref().or(self.app.as_ref()))
    }

    fn given(&self) -> Option<&Deployment> {
        self.deployment.as_ref().ok().and_then(Option::as_ref)
    }

    /// What the window offers with the person's settings, or with a suggestion in their place.
    fn resolve_as(&self, session: Session, suggestion: Option<&Suggestion>) -> (WindowArrangement, Vec<Rc<Definition>>) {
        self.resolve_with(session, suggestion.map(|suggestion| self.over(suggestion)))
    }

    /// The same with these settings in the place of the person's.
    fn resolve_with(&self, session: Session, tried: Option<workspace::Workspace>) -> (WindowArrangement, Vec<Rc<Definition>>) {
        let opens = RefCell::default();
        let arrangement = match &self.deployment {
            Err(reason) => workspace::refused(reason.clone()),
            Ok(deployment) => self.with_registered(session, &opens, |registered| {
                workspace::resolve(deployment.as_ref(), tried.as_ref().or(self.settings.current()), registered)
            }),
        };
        (arrangement, opens.into_inner())
    }

    fn withheld(&self, arrangement: &WindowArrangement) -> BTreeMap<String, String> {
        self.commands
            .iter()
            .filter(|(owner, _)| match owner {
                Owner::View(view) => !arrangement.offers(view),
                Owner::Tool(tool) => !arrangement.resolved.tools.contains(tool),
                Owner::Panel(view, tool) => !arrangement.offers(view) && !arrangement.resolved.tools.contains(tool),
            })
            .map(|(_, command)| (command.clone(), "This window does not offer it.".to_owned()))
            .collect()
    }
}

/// Decides what the window offers. Called once, after every view and tool has registered its commands and
/// before anything is mounted.
pub(crate) fn install(registry: &Registry, session: Session, startup: Startup) {
    let state = session.local::<Arranging>();
    state.held.set_value(Some(Held::new(registry, startup)));
    settle(session);
}

/// Resolves again and moves the stage if its view is no longer offered.
fn settle(session: Session) {
    let state = session.local::<Arranging>();
    let resolved = state.held.with_value(|held| {
        held.as_ref().map(|held| {
            let (arrangement, documents) = held.resolve(session);
            let withheld = held.withheld(&arrangement);
            (arrangement, withheld, documents)
        })
    });
    if let Some((arrangement, withheld, documents)) = resolved {
        session.install_documents(documents);
        session.follow_arrangement(arrangement, withheld);
    }
    state.settings.update(|count| *count += 1);
}

/// How the person's saved settings stand, and whether this window holds a change that is not saved.
pub fn condition(session: Session) -> (Condition, bool) {
    let state = session.local::<Arranging>();
    state.settings.track();
    state.held.with_value(|held| {
        held.as_ref().map_or((Condition::Saved, false), |held| (held.settings.condition().clone(), held.settings.unsaved()))
    })
}

fn settings<T>(session: Session, act: impl FnOnce(&mut Settings) -> T) -> Result<T, String> {
    let done = session
        .local::<Arranging>()
        .held
        .try_update_value(|held| held.as_mut().map(|held| act(&mut held.settings)))
        .flatten()
        .ok_or(NO_ARRANGEMENT)?;
    settle(session);
    Ok(done)
}

/// Follows an arrangement the person chose, or the one that would apply without their choice, and saves that.
/// It is refused where the installation holds its arrangement, and when it names something that is not there.
pub fn choose(session: Session, arrangement: Option<Arrangement>) -> Result<(), String> {
    amend_ready(session)?;
    let state = session.local::<Arranging>();
    let revision = state.held.with_value(|held| {
        let held = held.as_ref().ok_or(NO_ARRANGEMENT)?;
        let deployment = held.deployment.as_ref().map_err(Clone::clone)?.as_ref();
        let draft = workspace::Workspace { arrangement: arrangement.clone(), ..held.settings.current().cloned().unwrap_or_default() };
        held.with_registered(session, &RefCell::default(), |registered| workspace::check(&draft, deployment, registered))?;
        Ok::<_, String>(held.amended())
    })?;
    settings(session, |settings| {
        settings.change(|workspace| {
            workspace.deployment = arrangement.as_ref().and(revision);
            workspace.arrangement = arrangement;
        });
    })
}

/// Adds a view of the person's own, or puts this document in the place of the one with its ID, and saves that.
/// A document that cannot open is refused, and what was there stays as it was.
pub fn install_view(session: Session, view: ViewManifest) -> Result<(), String> {
    amend_ready(session)?;
    // Under the bare ID of a view of DNA Calc's own, a document is the person's version of that view, and only
    // a view that has a document to go back to can have one.
    if !view.id.0.starts_with("custom.") && !came_with(session, &view.id) {
        return Err(format!("{} cannot be changed yet. Make a new view that starts as it.", session.view_name(&view.id)));
    }
    session.define_view(&view)?;
    let deployment = session.local::<Arranging>().held.with_value(|held| held.as_ref().and_then(|held| held.given().cloned()));
    settings(session, |settings| settings.change(|workspace| workspace::keep_view(workspace, view, deployment.as_ref())))
}

/// This ID, or one like it that no view of the window has.
pub fn free_view_id(session: Session, wanted: &str) -> Result<ViewId, String> {
    amendable(session)?;
    session.local::<Arranging>().held.with_value(|held| {
        let held = held.as_ref().ok_or(NO_ARRANGEMENT)?;
        let taken = |id: &ViewId| held.known().iter().any(|view| view.id == *id);
        let numbered = (2..).map(|number| ViewId(format!("{wanted}-{number}")));
        Ok(std::iter::once(ViewId(wanted.into())).chain(numbered).find(|id| !taken(id)).expect("numbers do not end"))
    })
}

/// Takes one of the person's own views away, also from the arrangement they chose. The others stay.
pub fn remove_view(session: Session, view: &ViewId) -> Result<(), String> {
    amend_ready(session)?;
    settings(session, |settings| {
        if !settings.current().is_some_and(|own| own.views.iter().any(|held| held.id == *view)) {
            return Err(format!("You have no view {}", view.0));
        }
        settings.change(|workspace| {
            workspace.views.retain(|held| held.id != *view);
            if let Some(arrangement) = &mut workspace.arrangement {
                arrangement.views.retain(|held| held != view);
                match arrangement.views.first().cloned() {
                    Some(next) if arrangement.first == *view => arrangement.first = next,
                    Some(_) => {}
                    None => workspace.arrangement = None,
                }
            }
        });
        Ok(())
    })?
}

/// Whether the person has changed this view that came with DNA Calc or the installation.
pub fn is_customized(session: Session, view: &ViewId) -> bool {
    session.local::<Arranging>().settings.track();
    session.local::<Arranging>().held.with_value(|held| {
        held.as_ref().and_then(|held| held.settings.current()).is_some_and(|own| own.changed.iter().any(|changed| changed.view.id == *view))
    })
}

/// Undo customization: the view is as it came again, and that is saved.
pub fn undo_customization(session: Session, view: &ViewId) -> Result<(), String> {
    amend_ready(session)?;
    if !is_customized(session, view) {
        return Err(format!("{} is as it came", session.view_name(view)));
    }
    settings(session, |settings| settings.change(|workspace| workspace.changed.retain(|changed| changed.view.id != *view)))
}

/// The document of a view as it came with DNA Calc or the installation, whatever the person made of it.
pub fn as_it_came(session: Session, view: &ViewId) -> Option<ViewManifest> {
    session.local::<Arranging>().held.with_value(|held| {
        let deployment = held.as_ref().and_then(|held| held.deployment.as_ref().ok()?.as_ref())?;
        deployment.came().find(|own| own.id == *view).cloned()
    })
}

/// Whether the view came with DNA Calc or the installation.
pub fn came_with(session: Session, view: &ViewId) -> bool {
    not_the_installations(session, view).is_err()
}

fn not_the_installations(session: Session, view: &ViewId) -> Result<(), String> {
    let taken = session.local::<Arranging>().held.with_value(|held| {
        let deployment = held.as_ref().and_then(|held| held.deployment.as_ref().ok()?.as_ref());
        deployment.is_some_and(|given| given.came().any(|own| own.id == *view))
    });
    if taken { Err(format!("The installation has a view with the ID {}", view.0)) } else { Ok(()) }
}

/// The person may change their settings, and the window follows them.
fn amend_ready(session: Session) -> Result<(), String> {
    if untrack(|| suggest::trial(session)).is_some() {
        return Err("Keep or discard the views you are trying on first.".into());
    }
    amendable(session)
}

fn amendable(session: Session) -> Result<(), String> {
    if session.arrangement().is_none_or(|now| now.can_amend()) {
        return Ok(());
    }
    Err("This installation holds its arrangement".into())
}

/// Saves again a change that did not reach the store; `over` replaces what another window saved.
pub fn save(session: Session, over: bool) -> Result<(), String> {
    settings(session, |settings| settings.save(over))
}

/// Takes what is saved now, and drops a change of this window that is not.
pub fn reload(session: Session) -> Result<(), String> {
    settings(session, Settings::reload)
}

/// Keeps what can be read of settings that cannot be used. The answer names what was lost.
pub fn repair(session: Session) -> Result<Vec<String>, String> {
    settings(session, Settings::repair)?
}

pub fn reset(session: Session) -> Result<(), String> {
    settings(session, Settings::reset)?
}

/// The program saw another window save the settings.
pub fn changed_elsewhere(session: Session) {
    let _ = settings(session, Settings::changed_elsewhere);
}

/// The tools this window has installed, by the command that opens each: what an arrangement may list.
pub fn tools(session: Session) -> Vec<String> {
    session.local::<Arranging>().held.with_value(|held| held.as_ref().map(|held| held.tools.clone()).unwrap_or_default())
}

/// Closes the window, where the program that started it can.
pub fn closer(session: Session) -> Option<Rc<dyn Fn()>> {
    session.local::<Arranging>().held.with_value(|held| held.as_ref().and_then(|held| held.close.clone()))
}
