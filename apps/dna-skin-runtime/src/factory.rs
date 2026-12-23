//! The views that come with DNA Calc, and what a person made of them.
//!
//! Every view is one `dna.view/1` document. A view that comes with DNA Calc has a factory document; when a
//! person changes it, their document is kept under the same ID beside the revision of the factory document
//! it was made from, and the factory one stays underneath. Reverting drops the person's document. A person's
//! own views are apart from this and are never touched by a revert or a reset.
//!
//! These are the rules only (docs/design/front-end/VIEW_CUSTOMIZATION.md). Nothing here draws, and nothing
//! here knows which views a build ships: the caller gives the factory documents.

use calc_skin::{ViewId, ViewManifest};
use serde::{Deserialize, Serialize};

use crate::workspace::Workspace;

/// A person's version of a view that came with DNA Calc.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changed {
    /// The revision of the factory document this was made from.
    pub based_on: String,
    pub view: ViewManifest,
}

/// The views a build ships, in the order it lists them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Factory {
    views: Vec<(String, ViewManifest)>,
}

/// Where a view stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// It came with DNA Calc and is as it came.
    AsItCame,
    /// The person changed it, from the factory document this build has.
    Changed,
    /// The person changed it, and this build has another factory document than the one they started from.
    ChangedAndNewCame,
    /// The person's own view.
    Own,
    /// Neither: no such view.
    Unknown,
}

/// The document a window runs for a view.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown<'a> {
    pub view: &'a ViewManifest,
    /// It is the person's document, not the factory one.
    pub theirs: bool,
}

/// A name for a document's content: its length and an FNV-1a hash of its text. Two builds with the same
/// factory document give the same name.
pub fn revision(view: &ViewManifest) -> String {
    let text = serde_json::to_string(view).expect("a view document is plain data");
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{:x}-{hash:016x}", text.len())
}

/// What is wrong with the changed views of saved settings, whatever build reads them: one view twice, a
/// changed view under the ID of an own view, or no revision.
pub fn faults(workspace: &Workspace) -> Vec<String> {
    let mut faults = Vec::new();
    for (index, changed) in workspace.changed.iter().enumerate() {
        let id = &changed.view.id;
        if workspace.changed[..index].iter().any(|before| before.view.id == *id) {
            faults.push(format!("changed[{index}].view.id · {} is there already", id.0));
        }
        if workspace.views.iter().any(|own| own.id == *id) {
            faults.push(format!("changed[{index}].view.id · {} is one of your own views", id.0));
        }
        if changed.based_on.is_empty() {
            faults.push(format!("changed[{index}].based_on · It names no factory version"));
        }
    }
    faults
}

impl Factory {
    /// The documents a build ships. One ID twice is refused.
    pub fn new(views: Vec<ViewManifest>) -> Result<Self, String> {
        for (index, view) in views.iter().enumerate() {
            if views[..index].iter().any(|before| before.id == view.id) {
                return Err(format!("{} comes with DNA Calc twice", view.id.0));
            }
        }
        Ok(Self { views: views.into_iter().map(|view| (revision(&view), view)).collect() })
    }

    /// The IDs, in the build's order.
    pub fn ids(&self) -> impl Iterator<Item = &ViewId> {
        self.views.iter().map(|(_, view)| &view.id)
    }

    /// The factory document of a view and its revision.
    pub fn of(&self, id: &ViewId) -> Option<(&str, &ViewManifest)> {
        self.views.iter().find(|(_, view)| view.id == *id).map(|(revision, view)| (revision.as_str(), view))
    }

    pub fn status(&self, workspace: &Workspace, id: &ViewId) -> Status {
        match (self.of(id), workspace.changed.iter().find(|changed| changed.view.id == *id)) {
            (Some((revision, _)), Some(changed)) if changed.based_on == revision => Status::Changed,
            (Some(_), Some(_)) => Status::ChangedAndNewCame,
            (Some(_), None) => Status::AsItCame,
            (None, _) if workspace.views.iter().any(|own| own.id == *id) => Status::Own,
            (None, _) => Status::Unknown,
        }
    }

    /// The document the window runs: the person's version of a view that came with DNA Calc, else the
    /// factory one, else their own view. A changed view whose factory document this build no longer ships
    /// is not shown: it stays stored, and [`Self::orphans`] names it.
    pub fn shown<'a>(&'a self, workspace: &'a Workspace, id: &ViewId) -> Option<Shown<'a>> {
        match self.of(id) {
            Some((_, factory)) => Some(match workspace.changed.iter().find(|changed| changed.view.id == *id) {
                Some(changed) => Shown { view: &changed.view, theirs: true },
                None => Shown { view: factory, theirs: false },
            }),
            None => workspace.views.iter().find(|own| own.id == *id).map(|view| Shown { view, theirs: true }),
        }
    }

    /// The factory document, whatever the person changed: what the window shows for this session when
    /// their version does not pass its check. Nothing stored changes.
    pub fn fall_back(&self, id: &ViewId) -> Option<&ViewManifest> {
        self.of(id).map(|(_, view)| view)
    }

    /// The changed views whose view this build does not ship. They are kept and shown nowhere.
    pub fn orphans<'a>(&self, workspace: &'a Workspace) -> Vec<&'a ViewId> {
        workspace.changed.iter().map(|changed| &changed.view.id).filter(|id| self.of(id).is_none()).collect()
    }

    /// Keeps the person's version of a view that came with DNA Calc. A version equal to the factory
    /// document is a revert. A change to a view that a new factory document came for stays based on the
    /// one the person started from, so the offer of the new one stays.
    pub fn change(&self, workspace: &mut Workspace, view: ViewManifest) -> Result<(), String> {
        let (revision, factory) = self.of(&view.id).ok_or_else(|| format!("{} did not come with DNA Calc. Save it as a view of your own.", view.id.0))?;
        let at = workspace.changed.iter().position(|changed| changed.view.id == view.id);
        match at {
            _ if view == *factory => {
                workspace.changed.retain(|changed| changed.view.id != view.id);
            }
            Some(at) => workspace.changed[at].view = view,
            None => workspace.changed.push(Changed { based_on: revision.to_owned(), view }),
        }
        Ok(())
    }

    /// Revert to factory settings: drops the person's version. `false` when the view was as it came.
    pub fn revert(&self, workspace: &mut Workspace, id: &ViewId) -> Result<bool, String> {
        if self.of(id).is_none() {
            return Err(format!("{} did not come with DNA Calc, so it has no factory settings.", id.0));
        }
        let before = workspace.changed.len();
        workspace.changed.retain(|changed| changed.view.id != *id);
        Ok(workspace.changed.len() != before)
    }

    /// Every view that came with DNA Calc is as it came again. The person's own views, their arrangement
    /// and their toolbar stay. Changed views this build does not ship go too: nothing could show them. The
    /// answer is how many were dropped.
    pub fn reset_all(&self, workspace: &mut Workspace) -> usize {
        std::mem::take(&mut workspace.changed).len()
    }

    /// A view of the person's own from any view, as the window shows it now.
    pub fn duplicate(&self, workspace: &mut Workspace, from: &ViewId, id: ViewId, name: &str) -> Result<(), String> {
        if self.of(&id).is_some() || workspace.views.iter().any(|own| own.id == id) {
            return Err(format!("There is a view {} already.", id.0));
        }
        let shown = self.shown(workspace, from).ok_or_else(|| format!("There is no view {}.", from.0))?;
        let copy = ViewManifest { id, name: name.to_owned(), ..shown.view.clone() };
        workspace.views.push(copy);
        Ok(())
    }

    /// Takes the factory document this build has, for a view the person changed. With `keep_as` their
    /// version becomes a view of their own under that ID and name first; without, it is dropped.
    pub fn take_new(&self, workspace: &mut Workspace, id: &ViewId, keep_as: Option<(ViewId, &str)>) -> Result<(), String> {
        if !matches!(self.status(workspace, id), Status::Changed | Status::ChangedAndNewCame) {
            return Err(format!("{} is as it came.", id.0));
        }
        if let Some((own, name)) = keep_as {
            self.duplicate(workspace, id, own, name)?;
        }
        self.revert(workspace, id).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starters::Starter;

    fn id(name: &str) -> ViewId {
        ViewId(name.into())
    }

    fn shipped() -> Factory {
        Factory::new(vec![Starter::ExcelRibbon.view(id("classic")), Starter::Retro.view(id("retro"))]).unwrap()
    }

    fn renamed(view: &ViewManifest, name: &str) -> ViewManifest {
        ViewManifest { name: name.into(), ..view.clone() }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_changed_view_is_shown_marked_and_reverts_to_the_factory_document() {
        let factory = shipped();
        let mut mine = Workspace::default();
        let classic = factory.of(&id("classic")).unwrap().1.clone();
        assert_eq!(factory.status(&mine, &id("classic")), Status::AsItCame);
        assert_eq!(factory.shown(&mine, &id("classic")), Some(Shown { view: &classic, theirs: false }));

        let changed = renamed(&classic, "My Classic");
        factory.change(&mut mine, changed.clone()).unwrap();
        assert_eq!(factory.status(&mine, &id("classic")), Status::Changed);
        assert_eq!(factory.shown(&mine, &id("classic")), Some(Shown { view: &changed, theirs: true }));
        assert_eq!(factory.status(&mine, &id("retro")), Status::AsItCame);
        // The factory one is underneath for a session whose changed view is broken; nothing stored moves.
        assert_eq!(factory.fall_back(&id("classic")), Some(&classic));
        assert_eq!(mine.changed.len(), 1);
        // A second change replaces the first.
        factory.change(&mut mine, renamed(&classic, "Mine again")).unwrap();
        assert_eq!((mine.changed.len(), mine.changed[0].view.name.as_str()), (1, "Mine again"));
        // It is saved and read with the settings.
        let read = Workspace::parse(&mine.source()).unwrap();
        assert_eq!(read, mine);

        assert_eq!(factory.revert(&mut mine, &id("classic")), Ok(true));
        assert_eq!(factory.revert(&mut mine, &id("classic")), Ok(false));
        assert_eq!((factory.status(&mine, &id("classic")), mine.clone()), (Status::AsItCame, Workspace::default()));
        // Changing a view back to what it was is a revert.
        factory.change(&mut mine, changed).unwrap();
        factory.change(&mut mine, classic).unwrap();
        assert!(mine.changed.is_empty());
        // Settings from before this have no member for it and read as everything as it came.
        assert!(!Workspace::default().source().contains("changed"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn own_views_are_apart_and_reset_all_leaves_them() {
        let factory = shipped();
        let mut mine = Workspace::default();
        let retro = factory.of(&id("retro")).unwrap().1.clone();
        factory.change(&mut mine, renamed(&retro, "Retro, my way")).unwrap();
        // A duplicate is of the view as it is shown now, and is the person's own.
        factory.duplicate(&mut mine, &id("retro"), id("custom.retro-2"), "Retro 2").unwrap();
        assert_eq!(factory.status(&mine, &id("custom.retro-2")), Status::Own);
        let copy = factory.shown(&mine, &id("custom.retro-2")).unwrap().view.clone();
        assert_eq!((copy.name.as_str(), &copy.chrome), ("Retro 2", &retro.chrome));
        assert_eq!(factory.duplicate(&mut mine, &id("retro"), id("classic"), "x").unwrap_err(), "There is a view classic already.");
        assert_eq!(factory.duplicate(&mut mine, &id("retro"), id("custom.retro-2"), "x").unwrap_err(), "There is a view custom.retro-2 already.");
        assert_eq!(factory.duplicate(&mut mine, &id("none"), id("custom.x"), "x").unwrap_err(), "There is no view none.");
        // An own view has no factory settings and cannot be kept as a changed one.
        assert_eq!(factory.revert(&mut mine, &id("custom.retro-2")).unwrap_err(), "custom.retro-2 did not come with DNA Calc, so it has no factory settings.");
        assert!(factory.change(&mut mine, copy.clone()).is_err());
        assert_eq!(factory.status(&mine, &id("none")), Status::Unknown);

        factory.change(&mut mine, renamed(factory.of(&id("classic")).unwrap().1, "C")).unwrap();
        assert_eq!(factory.reset_all(&mut mine), 2);
        assert_eq!((mine.changed.len(), mine.views.len()), (0, 1));
        assert_eq!(factory.status(&mine, &id("retro")), Status::AsItCame);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_new_factory_version_leaves_the_persons_view_and_is_offered() {
        let old = shipped();
        let mut mine = Workspace::default();
        let classic = old.of(&id("classic")).unwrap().1.clone();
        factory_change(&old, &mut mine, renamed(&classic, "My Classic"));

        // The next build ships another Classic.
        let mut next = classic.clone();
        next.chrome.sheet_tabs = !next.chrome.sheet_tabs;
        let new = Factory::new(vec![next.clone(), Starter::Retro.view(id("retro"))]).unwrap();
        assert_ne!(new.of(&id("classic")).unwrap().0, old.of(&id("classic")).unwrap().0);
        assert_eq!(new.status(&mine, &id("classic")), Status::ChangedAndNewCame);
        assert_eq!(new.shown(&mine, &id("classic")).unwrap().view.name, "My Classic");
        // A further change keeps the offer.
        factory_change(&new, &mut mine, renamed(&classic, "Still mine"));
        assert_eq!(new.status(&mine, &id("classic")), Status::ChangedAndNewCame);
        // Retro did not change between the builds.
        assert_eq!(new.status(&mine, &id("retro")), Status::AsItCame);

        // Taking the new one keeps theirs as a view of their own.
        assert_eq!(new.take_new(&mut mine, &id("retro"), None).unwrap_err(), "retro is as it came.");
        new.take_new(&mut mine, &id("classic"), Some((id("custom.classic-mine"), "Classic (mine)"))).unwrap();
        assert_eq!(new.shown(&mine, &id("classic")), Some(Shown { view: &next, theirs: false }));
        let kept = new.shown(&mine, &id("custom.classic-mine")).unwrap().view.clone();
        assert_eq!((kept.name.as_str(), kept.chrome.sheet_tabs), ("Classic (mine)", classic.chrome.sheet_tabs));

        // A build that no longer ships a view shows no changed version of it, keeps it, and names it.
        factory_change(&new, &mut mine, renamed(&next, "Again"));
        let fewer = Factory::new(vec![Starter::Retro.view(id("retro"))]).unwrap();
        assert_eq!((fewer.shown(&mine, &id("classic")), fewer.status(&mine, &id("classic"))), (None, Status::Unknown));
        assert_eq!(fewer.orphans(&mine), [&id("classic")]);
        assert_eq!(mine.changed.len(), 1);
    }

    fn factory_change(factory: &Factory, workspace: &mut Workspace, view: ViewManifest) {
        factory.change(workspace, view).unwrap();
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn settings_with_a_view_changed_twice_or_under_an_own_id_are_refused_and_repaired() {
        let factory = shipped();
        let classic = factory.of(&id("classic")).unwrap().1.clone();
        assert_eq!(Factory::new(vec![classic.clone(), classic.clone()]).unwrap_err(), "classic comes with DNA Calc twice");
        let entry = Changed { based_on: revision(&classic), view: renamed(&classic, "Mine") };
        let twice = Workspace { changed: vec![entry.clone(), entry.clone()], ..Workspace::default() };
        let unread = Workspace::parse(&twice.source()).unwrap_err();
        assert_eq!(unread.reason, "changed[1].view.id · classic is there already");
        let (repaired, lost) = Workspace::repair(&twice.source()).unwrap();
        assert_eq!((repaired.changed.len(), lost.len()), (1, 1));
        let clash = Workspace { views: vec![classic.clone()], changed: vec![entry.clone()], ..Workspace::default() };
        assert_eq!(faults(&clash), ["changed[0].view.id · classic is one of your own views"]);
        let unnamed = Workspace { changed: vec![Changed { based_on: String::new(), ..entry }], ..Workspace::default() };
        assert_eq!(faults(&unnamed), ["changed[0].based_on · It names no factory version"]);
    }
}
