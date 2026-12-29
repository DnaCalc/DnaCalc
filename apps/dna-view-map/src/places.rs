//! The maps of a workbook. Each is a document of this view with the places a person gave its blocks, the part of the
//! workbook at which it opens, and what stands on its scope. They are how the model is drawn, never what it calculates;
//! Excel keeps the documents and doesn't show them.

use super::*;
use calc_skin::query::ViewPartFacts;
use calc_skin::{AnchorId, Change, DocId};
use dna_kit::kept::{Free, Kept};
use std::collections::BTreeMap;

/// The maps of a workbook.
pub(super) const MAPS: Kept = Kept { view: ID, schema: 1, noun: "Model map", copies: true };

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Map {
    #[serde(default)]
    places: BTreeMap<String, (f64, f64)>,
    /// The cells of the blocks and parts above that are known by where they stand, so that a block keeps its place when
    /// rows are inserted above it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    cells: BTreeMap<String, AnchorId>,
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

/// How cells are written in [`Map::places`].
pub(super) fn spot(area: Area) -> String {
    format!("{}:{}", area.0.0, extent(area))
}

/// The cells that such a text stands for. `None` for a name.
fn cells(text: &str, sheets: &[Sheet]) -> Option<Area> {
    let (sheet, cells) = text.split_once(':')?;
    let sheet = sheets.iter().find(|held| held.0.to_string() == sheet)?;
    let (first, last) = cells.split_once(':').unwrap_or((cells, cells));
    let at = |text: &str| calc_skin::address::parse_address(text).map(|(row, column)| Key(sheet.0, sheet.1, row, column));
    Some(Area(at(first)?, at(last)?))
}

impl Map {
    /// With the places of blocks and parts whose cells have moved under where they stand `now`.
    fn moved(mut self, now: impl Fn(AnchorId) -> Option<Area>) -> Self {
        let spots: BTreeMap<String, String> = self.cells.iter().filter_map(|(old, id)| Some((old.clone(), spot(now(*id)?)))).collect();
        if spots.iter().all(|(old, new)| old == new) {
            return self;
        }
        let new = |old: &str| spots.get(old).cloned().unwrap_or_else(|| old.to_owned());
        self.places = self.places.into_iter()
            .map(|(word, place)| (word.split('/').map(new).collect::<Vec<_>>().join("/"), place))
            .collect();
        self.cells = self.cells.into_iter().map(|(old, id)| (new(&old), id)).collect();
        self
    }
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
    let map = map.moved(area);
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
    let sheets: Vec<_> = session.summary().map(|summary| summary.sheets.iter().map(|sheet| sheet.sheet).collect()).unwrap_or_default();
    write(session, "Move a block", |part, free, map| {
        map.places = studio.moved.get_untracked();
        let mut changes = Vec::new();
        let spots: BTreeMap<_, _> = map.places.keys().flat_map(|word| word.split('/'))
            .filter_map(|text| Some((text.to_owned(), cells(text, &sheets)?)))
            .collect();
        map.cells = spots.into_iter()
            .map(|(text, area)| Ok((text, MAPS.anchor(part, free, area_source(area), &mut changes)?)))
            .collect::<Result<_, String>>()?;
        Ok(changes)
    })
}

/// The map opens from now on as it is shown.
pub(super) fn open_here(session: Session, state: MapState) -> Result<(), String> {
    let opens = untrack(|| state.opens(session));
    write(session, "Open the map here", |part, free, map| {
        let mut changes = Vec::new();
        let mut anchor = |area: Area| MAPS.anchor(part, free, area_source(area), &mut changes);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_without_a_name_keeps_its_place_when_its_cells_move() {
        let area = |first, last| Area(Key(3, 0, first, 2), Key(3, 0, last, 2));
        let id = |number| AnchorId(std::num::NonZeroU128::new(number).unwrap());
        let words = ["3:B2:B5".to_owned(), "3:B9".into(), "Rate".into(), "3:B2:B5/3:B9".into()];
        assert_eq!(words.each_ref().map(|word| cells(word, &[Sheet(3, 0)])), [Some(area(2, 5)), Some(area(9, 9)), None, None]);
        let map = |words: [&str; 4], cells: [&str; 2]| Map {
            places: words.iter().zip(1..).map(|(word, at)| ((*word).to_owned(), (f64::from(at), 4.0))).collect(),
            cells: cells.iter().zip(1..).map(|(cell, at)| ((*cell).to_owned(), id(at))).collect(),
            ..Map::default()
        };
        let before = map(["3:B2:B5", "3:B9", "Rate", "3:B2:B5/3:B9"], ["3:B2:B5", "3:B9"]);
        // A row above B2, and another within the filled range.
        let after = before.clone().moved(|at| Some(if at == id(1) { area(3, 7) } else { area(11, 11) }));
        assert_eq!(after, map(["3:B3:B7", "3:B11", "Rate", "3:B3:B7/3:B11"], ["3:B3:B7", "3:B11"]));
        // A block that takes the cells another one had doesn't take its place.
        let next = map(["3:B2", "3:B3", "Rate", "Other"], ["3:B2", "3:B3"]);
        assert_eq!(next.moved(|at| Some(if at == id(1) { area(3, 3) } else { area(4, 4) })), map(["3:B3", "3:B4", "Rate", "Other"], ["3:B3", "3:B4"]));
        assert_eq!(before.clone().moved(|_| None), before);
    }
}
