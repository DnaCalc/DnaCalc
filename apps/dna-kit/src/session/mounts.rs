//! The views a window holds: the ones it was built with, the documents installed while it runs, and where each
//! is mounted.
//!
//! A window shows one view on its stage and at most one beside it. Both work on the one selection, draft and
//! history. One of them has the focus: `Session::view` names it, and with it go the keys, the commands and the
//! chrome. A block that keeps state for its mount asks for it with [`Session::mounted`], so two worksheets side
//! by side scroll apart and each finds its place again after a switch.

use super::*;
use dna_skin_runtime::commands::Args;
use dna_skin_runtime::definition::{Definition, Look};
use dna_skin_runtime::skin::Document;

/// Shows the view whose ID is `id`. The built-in views keep a command of their own as well.
pub const SHOW: &str = "view.show";
/// Opens the view whose ID is `id` beside the one on stage.
pub const OPEN_COMPANION: &str = "view.companion";
pub const CLOSE_COMPANION: &str = "view.close-companion";
pub const OTHER: &str = "view.other";

/// Where a view is mounted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slot {
    #[default]
    Stage,
    Companion,
}

/// Who asks for a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewCause {
    Person,
    /// A macro may ask at any time, so it does not take a dialog away from the person.
    Macro,
}

/// Which views stood where, and which had the input.
pub(crate) struct Places {
    stage: ViewId,
    companion: Option<ViewId>,
    focus: Slot,
}

/// One view in one slot, by its position in the session's list of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct MountId(usize);

/// Makes the view of a document. An application root registers it, so the kit names no view.
pub type CustomView = Rc<dyn Fn(Rc<Definition>) -> Rc<dyn View>>;

pub(super) struct Installed {
    definition: Rc<Definition>,
    view: Rc<dyn View>,
    /// Moves when the view must be drawn again. A new name does not move it.
    revision: u64,
}

/// What the window holds of its views. The signals are on [`Session`].
#[derive(Default)]
pub(super) struct Mounts {
    custom: RefCell<Option<CustomView>>,
    documents: RefCell<BTreeMap<ViewId, Installed>>,
    known: RefCell<Vec<(ViewId, Slot)>>,
    local: RefCell<HashMap<(MountId, TypeId), Box<dyn Any>>>,
    workbook: Cell<Option<WorkbookId>>,
}

#[derive(Clone, Copy)]
pub(super) struct Placed {
    pub(super) stage: RwSignal<ViewId>,
    pub(super) companion: RwSignal<Option<ViewId>>,
    pub(super) focus: RwSignal<Slot>,
    /// The view that had the input before this one.
    came_from: RwSignal<Option<ViewId>>,
    /// Moves with every change to the installed documents.
    documents: RwSignal<u64>,
}

impl Placed {
    pub(super) fn new(stage: ViewId) -> Self {
        Self {
            stage: RwSignal::new(stage),
            companion: RwSignal::new(None),
            focus: RwSignal::new(Slot::Stage),
            came_from: RwSignal::new(None),
            documents: RwSignal::new(0),
        }
    }
}

/// The invocation that shows a view, whether it was built in or installed.
pub fn show_command(session: Session, view: &ViewId) -> Invocation {
    let own = CommandId::from(format!("view.{}", view.0).as_str());
    if session.inner().commands.borrow().spec(&own).is_some() {
        return Invocation::of(own);
    }
    Invocation { command: CommandId::new(SHOW), args: serde_json::json!({ "id": view.0 }) }
}

pub(crate) fn commands(session: Session) -> Vec<ViewCommand> {
    let named = || Args::Schema(serde_json::json!({
        "type": "object", "properties": { "id": { "type": "string" } }, "required": ["id"], "additionalProperties": false,
    }));
    let view = |invocation: &Invocation| {
        let id = invocation.args.get("id").and_then(serde_json::Value::as_str).ok_or("Name a view")?;
        Ok::<_, String>(ViewId(id.to_owned()))
    };
    vec![
        ViewCommand::global(SHOW, "Show a view", &[], move |invocation| {
            session.request_view(view(invocation)?, ViewCause::Person)
        })
        .args(named()),
        ViewCommand::global(OPEN_COMPANION, "Open a view beside this one", &[], move |invocation| {
            session.open_companion(view(invocation)?)
        })
        .args(named()),
        ViewCommand::global(CLOSE_COMPANION, "Close the view beside this one", &[], move |_| {
            session.close_companion();
            Ok(())
        }),
        ViewCommand::global(OTHER, "Go to the other view", &[], move |_| {
            session.focus_slot(match session.focused_slot_now() {
                Slot::Stage => Slot::Companion,
                Slot::Companion => Slot::Stage,
            });
            Ok(())
        }),
    ]
}

impl Session {
    pub(crate) fn install_custom(self, custom: Option<CustomView>) {
        self.inner().mounts.custom.replace(custom);
    }

    /// Checks a view document and makes it ready, unless the window holds it already.
    pub(crate) fn define_view(self, view: &calc_skin::ViewManifest) -> Result<Rc<Definition>, String> {
        let inner = self.inner();
        if inner.mounts.custom.borrow().is_none() {
            return Err("This version cannot open a view document".into());
        }
        if let Some(held) = inner.mounts.documents.borrow().get(&view.id)
            && held.definition.source == *view
        {
            return Ok(held.definition.clone());
        }
        let source = serde_json::to_string(view).map_err(|error| error.to_string())?;
        let validated = self.validate_declaration(&source)?;
        debug_assert!(matches!(validated.document, Document::View(_)));
        Definition::new(validated, &self.blocks()).map(Rc::new).ok_or_else(|| "The document is not a view".into())
    }

    /// Makes the installed documents exactly these. Each view's commands, keys and layout change together, and
    /// a removed view leaves none of them behind.
    pub(crate) fn install_documents(self, wanted: Vec<Rc<Definition>>) {
        let inner = self.inner();
        let Some(custom) = inner.mounts.custom.borrow().clone() else { return };
        let mut moved = false;
        let gone: Vec<ViewId> = inner.mounts.documents.borrow().keys()
            .filter(|id| !wanted.iter().any(|definition| definition.id() == *id))
            .cloned()
            .collect();
        for id in gone {
            moved = true;
            inner.mounts.documents.borrow_mut().remove(&id);
            inner.commands.borrow_mut().set_view_sequences(&id, &[], |_| Ok(()));
            inner.keymap.borrow_mut().set_view(&id, None);
            inner.keymap.borrow_mut().set_key_tips(id.clone(), Default::default());
            inner.mounts.forget(|(view, _)| *view == id);
            crate::page::input::discard_view(self, &id);
        }
        for definition in wanted {
            let id = definition.id().clone();
            let held = inner.mounts.documents.borrow().get(&id).map(|held| (held.definition.clone(), held.revision));
            if held.as_ref().is_some_and(|(held, _)| *held == definition) {
                continue;
            }
            moved = true;
            let revision = match held {
                Some((held, revision)) if held.differs_in_name_only(&definition) => revision,
                Some((_, revision)) => revision + 1,
                None => 0,
            };
            inner.commands.borrow_mut().set_view_sequences(&id, &definition.manifest.commands, move |step| {
                self.run(step).map_err(|_| self.peek(|client| client.notice().to_owned()))
            });
            let keys = definition.manifest.keymap.as_ref().map_or(&[][..], |keys| &keys.bindings);
            inner.keymap.borrow_mut().set_view(&id, Some(keys));
            let tips = definition.manifest.chrome.ribbon.as_ref().map(crate::ribbon::view_key_tips).unwrap_or_default();
            inner.keymap.borrow_mut().set_key_tips(id.clone(), tips);
            let view = custom(definition.clone());
            inner.mounts.documents.borrow_mut().insert(id, Installed { definition, view, revision });
        }
        if moved {
            tick(self.placed.documents);
        }
    }

    /// The document of an installed view. A view the window was built with has none.
    pub fn view_document(self, view: &ViewId) -> Option<Rc<Definition>> {
        self.placed.documents.track();
        self.inner().mounts.documents.borrow().get(view).map(|held| held.definition.clone())
    }

    /// The document of the view that has the focus.
    pub fn document(self) -> Option<Rc<Definition>> {
        self.view_document(&self.view())
    }

    /// Changes when an installed view has to be drawn again.
    pub fn view_revision(self, view: &ViewId) -> Option<u64> {
        self.placed.documents.track();
        self.inner().mounts.documents.borrow().get(view).map(|held| held.revision)
    }

    /// The look a view names for itself.
    pub fn view_look(self, view: &ViewId) -> Option<Look> {
        self.view_document(view)?.look.clone()
    }

    /// The view on the stage in words of this program: a view that somebody made or named is not named.
    pub fn view_in_words(self) -> String {
        let id = self.view.get();
        let inner = self.inner();
        let customized = if inner.mounts.documents.borrow().contains_key(&id) { ", customized" } else { "" };
        let title = inner.opening_views.borrow().as_ref()
            .and_then(|opening| opening.views.iter().find(|known| known.spec().id == id).map(|known| known.spec().title.clone()));
        match title {
            Some(std::borrow::Cow::Borrowed(title)) => format!("{}{customized}", shown_name(&id.0, title)),
            _ if id.0 == "custom.retro" => format!("{}{customized}", shown_name(&id.0, "Retro")),
            _ => "one that somebody made".to_owned(),
        }
    }

    pub fn find_view(self, view: &ViewId) -> Option<Rc<dyn View>> {
        self.placed.documents.track();
        let inner = self.inner();
        // A person's version of one of DNA Calc's own views stands in its place.
        if let Some(held) = inner.mounts.documents.borrow().get(view) {
            return Some(held.view.clone());
        }
        inner.opening_views.borrow().as_ref()
            .and_then(|opening| opening.views.iter().find(|known| known.spec().id == *view).cloned())
    }

    pub fn view_title(self, view: &ViewId) -> String {
        self.find_view(view).map_or_else(|| view.0.clone(), |known| known.spec().title.into_owned())
    }

    /// The name a list of views shows for a view.
    pub fn view_name(self, view: &ViewId) -> String {
        shown_name(&view.0, &self.view_title(view))
    }

    /// The stage blocks an installed view has in the slot it is in. The view beside the stage shows no second
    /// view area of its own.
    pub(super) fn document_layout(self, view: &ViewId) -> Option<crate::view::Layout> {
        let inner = self.inner();
        let documents = inner.mounts.documents.borrow();
        let held = documents.get(view)?;
        let beside = self.placed.companion.with_untracked(|companion| companion.as_ref() == Some(view));
        let stage = if beside { &held.definition.alone } else { &held.definition.stage };
        Some(crate::view::Layout { stage: stage.as_slice().into(), ..Default::default() })
    }

    // Where the views are

    /// The view in a slot.
    pub fn staged(self, slot: Slot) -> Option<ViewId> {
        match slot {
            Slot::Stage => Some(self.placed.stage.get()),
            Slot::Companion => self.placed.companion.get(),
        }
    }

    pub fn focused_slot(self) -> Slot {
        self.placed.focus.get()
    }

    fn focused_slot_now(self) -> Slot {
        self.placed.focus.get_untracked()
    }

    /// The session as the view in a slot is given it. It is the same session; what the view keeps for its
    /// mount is kept for this slot.
    pub fn in_slot(self, slot: Slot) -> Self {
        let view = untrack(|| self.staged(slot)).unwrap_or_else(|| ViewId(String::new()));
        Self { mount: Some(self.inner().mounts.id(view, slot)), ..self }
    }

    /// The slot this handle was given for, or the one that has the focus.
    pub fn slot(self) -> Slot {
        self.mount.map_or_else(|| self.focused_slot_now(), |mount| self.inner().mounts.slot(mount))
    }

    /// Whether input goes to this mount: only then does it draw the cell editor, or a menu or dialog of its own.
    pub fn has_focus(self) -> bool {
        self.mount.is_none_or(|mount| self.inner().mounts.slot(mount) == self.placed.focus.get())
    }

    /// Gives the input to the view in a slot. An open draft goes with it; a Notebook draft is held.
    pub fn focus_slot(self, slot: Slot) {
        let Some(view) = untrack(|| self.staged(slot)) else { return };
        if self.focused_slot_now() == slot {
            return;
        }
        self.leave_view();
        self.remember_sheet();
        self.placed.focus.set(slot);
        self.view.set(view);
        self.leave_hidden_sheet();
    }

    /// The person pressed in the view of a slot. An entry they were typing in the other one goes to the
    /// workbook first, and the press waits its turn behind it.
    pub fn take_focus(self, slot: Slot) {
        if self.focused_slot_now() == slot || untrack(|| self.staged(slot)).is_none() {
            return;
        }
        let entering = self.edit().is_some() && matches!(self.seam(), Seam::Idle);
        if entering && !self.notebook_profile(&self.view.get_untracked()) {
            self.commit_edit();
        }
        self.focus_slot(slot);
    }

    pub(super) fn may_show(self, view: &ViewId) -> Result<(), String> {
        if !untrack(|| self.offers(view)) {
            return Err(format!("This window does not offer the view {}.", view.0));
        }
        Ok(())
    }

    /// Opens a second view beside the one on stage, or puts another in its place. It gets the input.
    pub fn open_companion(self, view: ViewId) -> Result<(), String> {
        self.may_show(&view)?;
        if untrack(|| self.find_view(&view)).is_none() {
            return Err(format!("There is no view {}.", view.0));
        }
        if self.placed.stage.with_untracked(|stage| *stage == view) {
            return Err(format!("{} is on the stage.", untrack(|| self.view_name(&view))));
        }
        self.leave_view();
        self.placed.companion.set(Some(view.clone()));
        self.placed.focus.set(Slot::Companion);
        self.view.set(view);
        crate::dialog::close(self);
        Ok(())
    }

    pub fn close_companion(self) {
        if self.placed.companion.with_untracked(Option::is_none) {
            return;
        }
        self.focus_slot(Slot::Stage);
        self.placed.companion.set(None);
        crate::dialog::close(self);
    }

    /// Where a page sends the person back to: the worksheet where the window offers it, and otherwise the
    /// view they came from, or another one.
    pub fn way_back(self) -> Option<ViewId> {
        let here = self.view();
        let open = |view: &ViewId| *view != here && self.offers(view);
        let classic = ViewId(calc_skin::Arrangement::CLASSIC.into());
        [Some(classic), self.placed.came_from.get()].into_iter().flatten().find(open)
            .or_else(|| self.arrangement()?.resolved.stages().find(|view| open(view)).cloned())
    }

    pub(crate) fn places(self) -> Places {
        Places {
            stage: self.placed.stage.get_untracked(),
            companion: self.placed.companion.get_untracked(),
            focus: self.focused_slot_now(),
        }
    }

    /// Puts the views back where they stood, as far as the window still offers them.
    pub(crate) fn put_back(self, places: Places) {
        self.close_companion();
        if untrack(|| self.offers(&places.stage)) {
            self.show_now(places.stage);
        }
        if let Some(beside) = places.companion
            && self.open_companion(beside).is_ok()
        {
            self.focus_slot(places.focus);
        }
    }

    /// The first view of the arrangement, with nothing beside it.
    pub(crate) fn show_alone(self) {
        self.close_companion();
        self.show_now(self.first_view());
    }

    /// Before the focus goes to another view: what was typed stays. An open draft belongs to the session and
    /// goes along, and the Notebook's is held at its cell.
    pub(super) fn leave_view(self) {
        self.tip_path.set(None);
        let previous = self.view.get_untracked();
        self.placed.came_from.set(Some(previous.clone()));
        if self.notebook_profile(&previous) && self.edit().is_some() && matches!(self.seam(), Seam::Idle) {
            self.cancel();
        }
        if self.peek(|client| client.extending_selection() || client.adding_selection() || client.end_mode()) {
            self.update(Client::reset_navigation_flags);
        }
    }

    /// Presentation state of one mount of a view: of the slot this session was given for, or of the view that
    /// has the focus, which is where a command acts.
    pub fn mounted<T: Copy + Default + 'static>(self) -> T {
        let inner = self.inner();
        let mount = self.mount.unwrap_or_else(|| inner.mounts.id(self.view.get_untracked(), self.focused_slot_now()));
        if let Some(held) = inner.mounts.local.borrow().get(&(mount, TypeId::of::<T>())) {
            return *held.downcast_ref::<T>().expect("presentation state type agrees with its key");
        }
        let value = match &inner.owner {
            Some(owner) => owner.with(T::default),
            None => T::default(),
        };
        inner.mounts.local.borrow_mut().insert((mount, TypeId::of::<T>()), Box::new(value));
        value
    }

    /// Another workbook: what a view that is not shown kept of the last one means nothing in it.
    pub(super) fn follow_book(self, inner: &Inner) {
        let Some(workbook) = self.peek(Client::stamp).map(|stamp| stamp.workbook) else { return };
        if inner.mounts.workbook.replace(Some(workbook)).is_none_or(|held| held == workbook) {
            return;
        }
        crate::arrange::suggest::leave_workbook(self);
        let shown = [
            (self.placed.stage.get_untracked(), Slot::Stage),
            (self.placed.companion.get_untracked().unwrap_or_else(|| ViewId(String::new())), Slot::Companion),
        ];
        inner.mounts.forget(|mount| !shown.contains(mount));
    }
}

impl Mounts {
    fn id(&self, view: ViewId, slot: Slot) -> MountId {
        let mut known = self.known.borrow_mut();
        let at = known.iter().position(|(held, at)| *held == view && *at == slot).unwrap_or_else(|| {
            known.push((view, slot));
            known.len() - 1
        });
        MountId(at)
    }

    fn slot(&self, mount: MountId) -> Slot {
        self.known.borrow()[mount.0].1
    }

    fn forget(&self, of: impl Fn(&(ViewId, Slot)) -> bool) {
        let known = self.known.borrow();
        self.local.borrow_mut().retain(|(mount, _), _| !of(&known[mount.0]));
    }
}

/// The name shown for a view with this ID and title. The two views of the grid have names on trial since
/// 2026-12-24: change them here and nowhere else. A view whose own title has changed keeps that title.
pub fn shown_name(id: &str, title: &str) -> String {
    const TRIAL: [(&str, &str, &str); 2] = [("classic", "Classic", "Grid"), ("custom.retro", "Retro", "Grid with menus")];
    match TRIAL.iter().find(|(known, was, _)| *known == id && *was == title) {
        Some((.., name)) => (*name).to_owned(),
        None => title.to_owned(),
    }
}
