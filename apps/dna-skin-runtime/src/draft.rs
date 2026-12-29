//! The arrangement and the views a person is changing, before they apply it. Nothing here is saved, and the
//! window goes on as it was.

use calc_skin::{Arrangement, ViewId, ViewManifest};

use crate::workspace::{self, Deployment, WindowArrangement, Workspace};

/// What one Apply would save.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    /// The settings it was started from. Another window may have changed them since.
    pub base: Option<Workspace>,
    /// The person's own choice. `None` follows the installation, or Default where it says nothing.
    pub arrangement: Option<Arrangement>,
    /// The person's own views.
    pub views: Vec<ViewManifest>,
    /// The person's versions of views that came with the installation.
    pub changed: Vec<crate::factory::Changed>,
    /// Whether the Grid has menus in place of the ribbon, where the person said so.
    menus: Option<bool>,
    /// The person chose an arrangement here, so it stands for the installation's of today.
    chose: bool,
}

/// Where a view comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    BuiltIn,
    Installation,
    Personal,
}

/// A view the window has, or one that the arrangement names and the window does not have.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: ViewId,
    pub name: String,
    /// `None` for a view that is not there.
    pub origin: Option<Origin>,
    pub included: bool,
    pub first: bool,
    /// Why it cannot open.
    pub problem: Option<String>,
    /// The line of the Grid, for both of its looks.
    pub looks: bool,
}

/// The views that go when this one goes: the two looks of the Grid are one view to the person.
fn together(now: &WindowArrangement, view: &ViewId) -> Vec<ViewId> {
    match workspace::is_grid(view) && now.both_looks() {
        true => vec![workspace::grid_look(false), workspace::grid_look(true)],
        false => vec![view.clone()],
    }
}

impl Draft {
    pub fn new(base: Option<Workspace>) -> Self {
        let own = base.clone().unwrap_or_default();
        Self { base, arrangement: own.arrangement, views: own.views, changed: own.changed, menus: own.menus, chose: false }
    }

    /// Whether to apply it would save anything. `amended` is as for [`Self::over`].
    pub fn changed(&self, amended: Option<String>) -> bool {
        let own = self.base.clone().unwrap_or_default();
        self.over(amended) != own
    }

    /// The settings as they would be saved. `amended` is the installation's revision this takes the place of.
    pub fn over(&self, amended: Option<String>) -> Workspace {
        let own = self.base.clone().unwrap_or_default();
        Workspace {
            arrangement: self.arrangement.clone(),
            deployment: if self.chose { self.arrangement.as_ref().and(amended) } else { own.deployment.clone() },
            views: self.views.clone(),
            changed: self.changed.clone(),
            menus: self.menus,
            ..own
        }
    }

    /// Undo customization: the view is as it came again. `false` when it was.
    pub fn undo_customization(&mut self, view: &ViewId) -> bool {
        let before = self.changed.len();
        self.changed.retain(|changed| changed.view.id != *view);
        self.changed.len() != before
    }

    /// Every view that came with the installation is as it came again. The answer is how many were changed.
    pub fn undo_all_customization(&mut self) -> usize {
        std::mem::take(&mut self.changed).len()
    }

    /// Follows this arrangement, or with `None` what applies without a choice.
    pub fn follow(&mut self, arrangement: Option<Arrangement>) {
        // It also says which look of the Grid the window opens on.
        self.menus = None;
        self.chose = true;
        self.arrangement = arrangement;
    }

    /// The arrangement to change: the one the window would follow, with every view it offers named.
    fn chosen(&mut self, now: &WindowArrangement) -> &mut Arrangement {
        let views = now.resolved.entries.iter().map(|entry| entry.id.clone()).collect();
        let first = now.resolved.first.clone().unwrap_or_else(|| now.arrangement.first.clone());
        self.chose = true;
        self.arrangement.insert(Arrangement {
            views,
            first,
            configure: true,
            ..Arrangement { id: "chosen".into(), name: "Chosen".into(), ..now.arrangement.clone() }
        })
    }

    /// Whether another view has to be chosen to open first before the window can do without this one.
    pub fn needs_another(now: &WindowArrangement, view: &ViewId) -> bool {
        let going = together(now, view);
        let offered = now.resolved.entries.iter().any(|entry| entry.id == *view);
        let others = now.resolved.entries.iter().any(|entry| entry.usable && !going.contains(&entry.id));
        offered && (!others || now.resolved.first.as_ref().is_some_and(|first| going.contains(first)))
    }

    pub fn include(&mut self, now: &WindowArrangement, view: &ViewId) {
        let chosen = self.chosen(now);
        if !chosen.views.contains(view) {
            chosen.views.push(view.clone());
        }
        // A window that opens nothing has no first view to keep.
        if now.resolved.first.is_none() {
            chosen.first = view.clone();
        }
    }

    /// Leaves a view out; `next` opens first where this one did.
    pub fn leave_out(&mut self, now: &WindowArrangement, view: &ViewId, next: Option<&ViewId>) -> Result<(), String> {
        self.unlist(now, view, next)?;
        // A Custom view would come back by itself.
        if !Arrangement::BUILT_IN.contains(&view.0.as_str()) && together(now, view).len() == 1 {
            if let Some(chosen) = &mut self.arrangement {
                chosen.include_installed = false;
            }
        }
        Ok(())
    }

    fn unlist(&mut self, now: &WindowArrangement, view: &ViewId, next: Option<&ViewId>) -> Result<(), String> {
        let going = together(now, view);
        let next = next.filter(|next| !going.contains(next));
        let needs = Self::needs_another(now, view);
        if needs && next.is_none() {
            return Err("Choose the view that opens first instead.".into());
        }
        let chosen = self.chosen(now);
        chosen.views.retain(|held| !going.contains(held));
        if let Some(next) = next.filter(|_| needs) {
            if !chosen.views.contains(next) {
                chosen.views.push(next.clone());
            }
            chosen.first = next.clone();
        }
        Ok(())
    }

    /// Moves a view one place up or down in the menu.
    pub fn shift(&mut self, now: &WindowArrangement, view: &ViewId, up: bool) {
        let menus = workspace::grid_look(true);
        let chosen = self.chosen(now);
        // The two looks of the Grid are one line, so they move together.
        if now.both_looks() {
            chosen.views.retain(|held| *held != menus);
        }
        if let Some(at) = chosen.views.iter().position(|held| held == view) {
            let to = if up { at.checked_sub(1) } else { Some(at + 1).filter(|to| *to < chosen.views.len()) };
            if let Some(to) = to {
                chosen.views.swap(at, to);
            }
        }
        if let Some(grid) = chosen.views.iter().position(|held| *held == workspace::grid_look(false)).filter(|_| now.both_looks()) {
            chosen.views.insert(grid + 1, menus);
        }
    }

    pub fn open_first(&mut self, now: &WindowArrangement, view: &ViewId) {
        let chosen = self.chosen(now);
        if !chosen.views.contains(view) {
            chosen.views.push(view.clone());
        }
        chosen.first = view.clone();
    }

    pub fn let_switch(&mut self, now: &WindowArrangement, on: bool) {
        self.chosen(now).switch = on;
    }

    /// Whether views that are added later are offered by themselves.
    pub fn follow_new(&mut self, now: &WindowArrangement, on: bool) {
        self.chosen(now).include_installed = on;
    }

    pub fn offer_tool(&mut self, now: &WindowArrangement, tool: &str, on: bool) {
        let chosen = self.chosen(now);
        chosen.tools.retain(|held| held != tool);
        if on {
            chosen.tools.push(tool.to_owned());
        }
    }

    fn own(&mut self, view: &ViewId) -> Result<&mut ViewManifest, String> {
        self.views.iter_mut().find(|held| held.id == *view).ok_or_else(|| format!("{} is not a view of your own", view.0))
    }

    /// Changes the name the menu shows. The ID stays, and with it everything that refers to the view.
    pub fn rename(&mut self, view: &ViewId, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A view needs a name".into());
        }
        self.own(view)?.name = name.to_owned();
        Ok(())
    }

    /// Takes one of the person's own views away; `next` opens first where this one did.
    pub fn remove(&mut self, now: &WindowArrangement, view: &ViewId, next: Option<&ViewId>) -> Result<(), String> {
        self.own(view)?;
        // An arrangement that takes in whatever is there does not name the view, and stays as it is.
        if now.arrangement.views.contains(view) || Self::needs_another(now, view) {
            self.unlist(now, view, next)?;
        }
        self.views.retain(|held| held.id != *view);
        Ok(())
    }

    /// Adds a view under a free ID and offers it. The answer is the ID it has now, or `None` for a view that is
    /// there already.
    pub fn add(&mut self, now: &WindowArrangement, mut view: ViewManifest, deployment: Option<&Deployment>) -> Option<ViewId> {
        let given: Vec<&ViewManifest> = deployment.into_iter().flat_map(Deployment::came).collect();
        if given.iter().copied().chain(&self.views).any(|held| *held == view) {
            return None;
        }
        view.id = self.free_id(&view.id, deployment);
        let id = view.id.clone();
        self.views.push(view);
        if !now.arrangement.include_installed {
            self.include(now, &id);
        }
        Some(id)
    }

    /// This ID, or one like it that no view has.
    pub fn free_id(&self, wanted: &ViewId, deployment: Option<&Deployment>) -> ViewId {
        let given: Vec<&ViewManifest> = deployment.into_iter().flat_map(Deployment::came).collect();
        let taken = |id: &ViewId| {
            Arrangement::BUILT_IN.contains(&id.0.as_str()) || given.iter().copied().chain(&self.views).any(|held| held.id == *id)
        };
        let numbered = (2..).map(|number| ViewId(format!("{}-{number}", wanted.0)));
        std::iter::once(wanted.clone()).chain(numbered).find(|id| !taken(id)).expect("numbers do not end")
    }
}
