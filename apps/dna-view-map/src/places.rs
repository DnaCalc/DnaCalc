//! The maps of a workbook. Each is a document of this view with the places a person gave its blocks, the part of the
//! workbook at which it opens, and what stands on its scope. They are how the model is drawn, never what it calculates;
//! Excel keeps the documents and doesn't show them.

use super::*;
use calc_skin::query::ViewPartFacts;
use calc_skin::{AnchorId, Change, DocId, PresentationChange};
use dna_kit::kept::{Free, Kept};
use std::collections::BTreeMap;

/// The maps of a workbook.
pub(super) const MAPS: Kept = Kept { view: ID, schema: 1, noun: "Model map", copies: true };

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Map {
    #[serde(default)]
    places: BTreeMap<String, (f64, f64)>,
    /// The cells at which it opens. A worksheet as a whole is known by its first cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<Start>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    probes: Vec<AnchorId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Start {
    Sheet(AnchorId),
    Part(AnchorId),
}

/// Where a map opens, and what is on its scope.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Opens {
    pub scope: Scope,
    pub probes: Vec<Key>,
}

/// The map that is open. `None` when the workbook has none, or only some of a later version.
fn kept(session: Session) -> Option<(DocId, Map, Opens)> {
    let doc = MAPS.open(session)?;
    let map: Map = serde_json::from_value(doc.body).ok()?;
    let Live::Ready(part) = session.view_part() else { return None };
    let area = |id: AnchorId| part.body.anchors.iter().find(|anchor| anchor.id == id)?.area;
    let scope = match map.start {
        Some(Start::Sheet(at)) => area(at).map(|Area(at, _)| Scope::Sheet(Sheet(at.0, at.1))),
        Some(Start::Part(at)) => area(at).map(Scope::Block),
        None => None,
    };
    let probes = map.probes.iter().filter_map(|id| area(*id)).map(|Area(at, _)| at).collect();
    Some((doc.id, map, Opens { scope: scope.unwrap_or_default(), probes }))
}

/// Where the map that is open begins.
pub(super) fn opens(session: Session) -> Opens {
    kept(session).map(|(_, _, opens)| opens).unwrap_or_default()
}

/// Shows the map that is open, also after Undo.
pub(super) fn follow(session: Session, state: MapState) {
    let studio = state.studio;
    let kept = Memo::new(move |_| (session.stamp().map(|stamp| stamp.workbook), kept(session)));
    let read = Memo::new(move |_| matches!(session.view_part(), Live::Ready(_)));
    Effect::new(move |before: Option<Option<(Option<WorkbookId>, Option<DocId>)>>| {
        let before = before.flatten();
        if !read.get() {
            return before;
        }
        let (workbook, kept) = kept.get();
        let doc = kept.as_ref().map(|(doc, ..)| *doc);
        let (map, opens) = kept.map(|(_, map, opens)| (map, opens)).unwrap_or_default();
        // The first block that is moved in a workbook makes the document. That is no other map.
        let other = match before {
            Some((own, open)) => own != workbook || open != doc && (open.is_some() || doc.is_some_and(|doc| MAPS.is_added(session, doc))),
            // The view can come back to a window in which it already showed something.
            None => untrack(|| state.scope.with(|scope| scope.is_none_or(|(own, _)| Some(own) != workbook))),
        };
        if other && workbook.is_some() {
            state.show(workbook, opens);
        }
        if studio.moved.with_untracked(|moved| *moved != map.places) {
            studio.moved.set(map.places);
        }
        Some((workbook, doc))
    });
}

fn write(session: Session, label: &str, change: impl FnOnce(&ViewPartFacts, &mut Free, &mut Map) -> Result<Vec<Change>, String>) -> Result<(), String> {
    if !matches!(session.seam(), dna_kit::Seam::Idle) {
        return Err("Finish the change in progress first.".into());
    }
    let mut map = untrack(|| kept(session)).map(|(_, map, _)| map).unwrap_or_default();
    MAPS.keep(session, label, |part, free| {
        let changes = change(part, free, &mut map)?;
        Ok((changes, serde_json::to_value(map).map_err(|error| error.to_string())?))
    })
}

/// Keeps the places as they are drawn now.
pub(super) fn keep(session: Session, studio: crate::studio::Studio) -> Result<(), String> {
    write(session, "Move a block", |_, _, map| {
        map.places = studio.moved.get_untracked();
        Ok(vec![])
    })
}

/// The map opens from now on as it is shown.
pub(super) fn open_here(session: Session, state: MapState) -> Result<(), String> {
    let opens = untrack(|| state.opens(session));
    write(session, "Open the map here", |part, free, map| {
        let mut changes = Vec::new();
        let mut anchor = |area: Area| -> Result<AnchorId, String> {
            let source = area_source(area);
            if let Some(held) = part.anchors.iter().find(|anchor| anchor.source.as_ref() == Some(&source)) {
                return Ok(held.id);
            }
            let id = AnchorId(free.next()?);
            changes.push(Change::Presentation(PresentationChange::Bind { anchor: id, source }));
            Ok(id)
        };
        map.start = match opens.scope {
            Scope::Book => None,
            Scope::Sheet(sheet) => {
                let at = Key(sheet.0, sheet.1, 1, 1);
                Some(Start::Sheet(anchor(Area(at, at))?))
            }
            Scope::Block(area) => Some(Start::Part(anchor(area)?)),
        };
        map.probes = opens.probes.iter().map(|at| anchor(Area(*at, *at))).collect::<Result<_, _>>()?;
        Ok(changes)
    })
}
