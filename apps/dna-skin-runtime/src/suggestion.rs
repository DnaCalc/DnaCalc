//! What a workbook suggests of the window it is opened in. A suggestion changes nothing by itself: a person
//! tries it on, and keeps it or not. The workbook cannot take the way back to the settings away.
//!
//! A workbook states it in one view document with the tag [`Arrangement::DOCUMENT`], and carries each view of
//! its own that the arrangement names in a document tagged with the view's ID. An older workbook names one
//! view that it prefers.

use std::collections::BTreeSet;

use calc_skin::query::{ViewDocumentFacts, ViewPartFacts};
use calc_skin::{Arrangement, DocId, PresentationChange, Revision, ViewId, ViewManifest};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::skin::{arrangement_faults, is_slug};
use crate::strict;

/// The schema number of the view documents that hold an arrangement or a view.
const SCHEMA: u32 = 1;
const CUSTOM: &str = "custom.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub arrangement: Arrangement,
    /// The views the workbook brings for it.
    pub views: Vec<ViewManifest>,
    /// What the workbook names and does not have, each with its place.
    pub missing: Vec<String>,
}

/// Reads what a workbook suggests to a window that offers `now`. `Ok(None)` when it says nothing, or when all
/// of its presentation was written by a later version. The refusal says why a statement cannot be followed.
pub fn read(part: &ViewPartFacts, now: &Arrangement) -> Result<Option<Suggestion>, String> {
    if part.opaque {
        return Ok(None);
    }
    let Some(document) = only(part, Arrangement::DOCUMENT)? else {
        return Ok(part.preferred.as_ref().map(|view| preferring(view, now)));
    };
    let mut arrangement: Arrangement = body(document)?;
    let faults = arrangement_faults(&arrangement);
    if !faults.is_empty() {
        return Err(faults.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"));
    }
    arrangement.configure = true;
    let (mut views, mut missing) = (Vec::new(), Vec::new());
    for id in arrangement.views.iter().filter(|id| id.0.starts_with(CUSTOM)) {
        match only(part, &id.0)? {
            None => missing.push(format!("{} · The workbook names this view and does not have it", id.0)),
            Some(document) => {
                let view: ViewManifest = body(document)?;
                if view.id != *id {
                    return Err(format!("{} · The document holds the view {}", id.0, view.id.0));
                }
                views.push(view);
            }
        }
    }
    // A name the workbook does not back must not fall on a view of the person's own.
    arrangement.views.retain(|id| !id.0.starts_with(CUSTOM) || views.iter().any(|view| view.id == *id));
    if !arrangement.views.contains(&arrangement.first) {
        match arrangement.views.first() {
            Some(next) => arrangement.first = next.clone(),
            None => return Err(missing.join("\n")),
        }
    }
    Ok(Some(Suggestion { arrangement, views, missing }))
}

/// The arrangement a window has, opening on this view.
fn preferring(view: &ViewId, now: &Arrangement) -> Suggestion {
    let mut arrangement = Arrangement {
        id: "chosen".into(), name: "Chosen".into(), first: view.clone(), switch: true, configure: true, ..now.clone()
    };
    if !arrangement.views.contains(view) {
        arrangement.views.push(view.clone());
    }
    Suggestion { arrangement, views: Vec::new(), missing: Vec::new() }
}

fn only<'a>(part: &'a ViewPartFacts, tag: &str) -> Result<Option<&'a ViewDocumentFacts>, String> {
    let mut tagged = part.documents.iter().filter(|document| document.view.0 == tag);
    let document = tagged.next();
    if tagged.next().is_some() {
        return Err(format!("{tag} · The workbook has more than one of these documents"));
    }
    Ok(document)
}

fn body<T: Serialize + DeserializeOwned>(document: &ViewDocumentFacts) -> Result<T, String> {
    let tag = &document.view.0;
    if document.schema != SCHEMA {
        return Err(format!("{tag} · It was saved by a later version of DNA Calc"));
    }
    strict::typed(&document.body).map_err(|fault| format!("{tag} · {fault}"))
}

impl Suggestion {
    /// Whether a window with this arrangement and these views follows the suggestion already.
    pub fn followed(&self, now: &Arrangement, known: &[&ViewManifest]) -> bool {
        let same = Arrangement { schema: now.schema, id: now.id.clone(), name: now.name.clone(), configure: now.configure, ..self.arrangement.clone() };
        same == *now && self.views.iter().all(|view| known.contains(&view))
    }

    /// The workbook's views whose ID belongs to another view of the window. Each needs a new ID first.
    pub fn clashes(&self, known: &[&ViewManifest]) -> Vec<ViewId> {
        self.views.iter().filter(|view| known.iter().any(|held| held.id == view.id && *held != *view)).map(|view| view.id.clone()).collect()
    }

    /// An ID near this one that nothing has.
    pub fn free_id(&self, near: &ViewId, known: &[&ViewManifest]) -> ViewId {
        (2..).map(|number| ViewId(format!("{}-{number}", near.0))).find(|id| !self.taken(id, known)).expect("numbers do not end")
    }

    fn taken(&self, id: &ViewId, known: &[&ViewManifest]) -> bool {
        self.arrangement.views.contains(id) || known.iter().any(|held| held.id == *id)
    }

    /// Gives a view of the workbook another ID, wherever the suggestion names it. The workbook stays as it is.
    pub fn rename(&mut self, from: &ViewId, to: &ViewId, known: &[&ViewManifest]) -> Result<(), String> {
        if !to.0.strip_prefix(CUSTOM).is_some_and(is_slug) {
            return Err(format!("{} is not an ID. Write {CUSTOM} and lowercase letters, digits and hyphens.", to.0));
        }
        if self.taken(to, known) {
            return Err(format!("There is a view with the ID {} already.", to.0));
        }
        if !self.views.iter().any(|view| view.id == *from) {
            return Err(format!("The workbook brings no view {}.", from.0));
        }
        for view in &mut self.views {
            let mut value = plain(&*view);
            replace(&mut value, &from.0, &to.0);
            *view = serde_json::from_value(value).expect("an ID stands in for an ID");
        }
        for id in self.arrangement.views.iter_mut().chain([&mut self.arrangement.first]) {
            if id == from {
                *id = to.clone();
            }
        }
        Ok(())
    }

    /// The changes that make a workbook suggest this, in place of what it suggests now.
    pub fn changes(&self, part: &ViewPartFacts, view: Revision) -> Result<Vec<PresentationChange>, String> {
        if part.opaque {
            return Err("A later version of DNA Calc wrote this workbook's presentation, so it cannot be changed here.".into());
        }
        let mut taken: BTreeSet<DocId> = part.documents.iter().map(|document| document.id).collect();
        let mut changes = Vec::new();
        let mut write = |tag: &str, body: Value| -> Result<(), String> {
            match only(part, tag)? {
                Some(held) if held.schema != SCHEMA => {
                    return Err(format!("{tag} · It was saved by a later version of DNA Calc"));
                }
                Some(held) if held.body == body => {}
                Some(held) => changes.push(PresentationChange::PatchDoc { doc: held.id, expect_view_rev: view, body }),
                None => {
                    let doc = free_doc(&taken);
                    taken.insert(doc);
                    changes.push(PresentationChange::CreateDoc {
                        doc, expect_view_rev: Some(view), view: ViewId(tag.into()), sheet: None, schema: SCHEMA, body,
                    });
                }
            }
            Ok(())
        };
        write(Arrangement::DOCUMENT, plain(&self.arrangement))?;
        for held in &self.views {
            write(&held.id.0, plain(held))?;
        }
        changes.extend(self.left_over(part).map(|doc| PresentationChange::RemoveDoc { doc }));
        if part.preferred.is_some() {
            changes.push(PresentationChange::PreferView { view: None, expect_view_rev: view });
        }
        Ok(changes)
    }

    /// The views of the workbook's present statement that this one does not name.
    fn left_over<'a>(&'a self, part: &'a ViewPartFacts) -> impl Iterator<Item = DocId> + 'a {
        part.documents.iter()
            .filter(|document| document.view.0.starts_with(CUSTOM) && !self.arrangement.views.contains(&document.view))
            .map(|document| document.id)
    }
}

/// The changes after which a workbook suggests nothing.
pub fn withdrawn(part: &ViewPartFacts, view: Revision) -> Result<Vec<PresentationChange>, String> {
    if part.opaque {
        return Err("A later version of DNA Calc wrote this workbook's presentation, so it cannot be changed here.".into());
    }
    let mut changes: Vec<_> = part.documents.iter()
        .filter(|document| document.view.0 == Arrangement::DOCUMENT || document.view.0.starts_with(CUSTOM))
        .map(|document| PresentationChange::RemoveDoc { doc: document.id })
        .collect();
    if part.preferred.is_some() || !changes.is_empty() {
        // It carries the revision the others are held to.
        changes.push(PresentationChange::PreferView { view: None, expect_view_rev: view });
    }
    Ok(changes)
}

fn plain(document: &impl Serialize) -> Value {
    serde_json::to_value(document).expect("a declaration is plain data")
}

fn free_doc(taken: &BTreeSet<DocId>) -> DocId {
    // "VIEW" and a number. The App page has an ID of the same kind.
    (0x5649_4557_0001_u128..)
        .map(|number| DocId(number.try_into().expect("it starts above zero")))
        .find(|doc| !taken.contains(doc))
        .expect("numbers do not end")
}

fn replace(value: &mut Value, from: &str, to: &str) {
    match value {
        Value::String(text) if text == from => *text = to.into(),
        Value::Array(items) => items.iter_mut().for_each(|item| replace(item, from, to)),
        Value::Object(members) => members.values_mut().for_each(|item| replace(item, from, to)),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
