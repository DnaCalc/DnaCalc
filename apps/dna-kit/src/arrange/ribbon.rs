//! What the person changed of the Excel ribbon, kept with their saved views, and the profile that has it.

use dna_skin_runtime::ribbon::RibbonProfile;
use dna_skin_runtime::ribbon::customize::Layer;
use dna_skin_runtime::ribbon::personal::Tree;
use leptos::prelude::*;

use super::{Arranging, settings};
use crate::Session;

/// The person's changes, or nothing while the ribbon is as it came.
pub fn layer(session: Session) -> Option<Layer> {
    let state = session.local::<Arranging>();
    state.settings.track();
    state.held.with_value(|held| held.as_ref().and_then(|held| held.settings.current()?.ribbon.clone()))
}

/// Keeps another set of changes, or none, and saves it with the person's views. Changes that make a ribbon which
/// cannot be drawn are refused.
pub fn change(session: Session, layer: Option<Layer>) -> Result<(), String> {
    if let Some(layer) = &layer {
        let (profile, notes) = Tree::applied(RibbonProfile::excel(), layer);
        if let Some(note) = notes.into_iter().next() {
            return Err(note);
        }
        RibbonProfile::install(profile).map_err(|faults| faults.first().map(ToString::to_string).unwrap_or_default())?;
    }
    settings(session, |settings| settings.change(|workspace| workspace.ribbon = layer))
}

/// The profile to draw in place of `name`: the one with the person's changes where `name` is the Excel ribbon.
pub fn profile(session: Session, name: &str) -> String {
    let base = RibbonProfile::excel();
    if name != base.id {
        return name.to_owned();
    }
    let Some(layer) = layer(session) else { return name.to_owned() };
    let (profile, _) = Tree::applied(base, &layer);
    RibbonProfile::install(profile).map_or_else(|_| name.to_owned(), |profile| profile.id.clone())
}
