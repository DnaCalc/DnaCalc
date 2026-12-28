//! Which Notebook cells read which: the workbook knows it, so the Notebook can show it and needs no order of its own.

use super::{BLOCK, Key, Kind, Live, Session, SourceRef, Watch, draft, first_cell, query, snapshot};
use calc_skin::grid::{Area, Sheet};
use calc_skin::{AnchorId, DependencyDirection, DependencyGrouping, DependencyKind, DependencyTarget};
use leptos::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

/// More worksheets than this, or more cells, and the marks are left out: they are a help, not worth a wait.
const SHEETS: usize = 4;
const CELLS: usize = 400;

/// For each Notebook cell, what its formula reads directly.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Links {
    /// The Notebook cells it reads.
    reads: BTreeMap<AnchorId, BTreeSet<AnchorId>>,
    /// The worksheet cells it reads that are not in the Notebook.
    outside: BTreeMap<AnchorId, Vec<Area>>,
}

impl Links {
    pub(super) fn reads(&self, id: AnchorId) -> Vec<AnchorId> {
        self.reads.get(&id).into_iter().flatten().copied().collect()
    }

    pub(super) fn readers(&self, id: AnchorId) -> Vec<AnchorId> {
        self.reads.iter().filter(|(_, read)| read.contains(&id)).map(|(reader, _)| *reader).collect()
    }

    pub(super) fn outside(&self, id: AnchorId) -> &[Area] {
        self.outside.get(&id).map_or(&[], Vec::as_slice)
    }
}

/// A Notebook cell and the worksheet cells of its result.
type Place = (AnchorId, Key, Area);

pub(super) fn follow(session: Session, part: Watch<query::ViewPartOf>) -> Memo<Links> {
    let places = Memo::new(move |_| {
        if !session.layout().places(BLOCK) {
            return Vec::new();
        }
        let Ok(snapshot) = snapshot(session, part) else { return Vec::new() };
        let places: Vec<Place> = snapshot.chain.cells.iter()
            .filter(|item| matches!(item.kind, Kind::Formula | Kind::Table { .. } | Kind::Control { .. }))
            .filter_map(|item| {
                let at = snapshot.source(item.id).and_then(first_cell)?;
                Some((item.id, at, snapshot.anchor(item.id)?.area.unwrap_or(Area(at, at))))
            }).collect();
        if places.len() > CELLS { Vec::new() } else { places }
    });
    let watches: Vec<_> = (0..SHEETS).map(|_| session.following::<query::Deps>()).collect();
    Memo::new(move |_| {
        let places = places.get();
        let sheets: BTreeSet<Sheet> = places.iter().map(|(_, at, _)| Sheet(at.0, at.1)).collect();
        let mut sheets = sheets.into_iter().fuse();
        let mut links = Links::default();
        for watch in &watches {
            let question = sheets.next().map(|sheet| query::Deps {
                of: SourceRef::Cells {
                    sheet,
                    areas: places.iter().filter(|(_, at, _)| Sheet(at.0, at.1) == sheet).map(|(_, at, _)| Area(*at, *at)).collect(),
                },
                dir: DependencyDirection::Precedents,
                depth: 1,
                group: DependencyGrouping::Reference,
            });
            if let Live::Ready(answer) = watch.at(question)
                && let Some(graph) = draft::body(answer.body)
            {
                add(&mut links, &places, &graph);
            }
        }
        links
    })
}

fn add(links: &mut Links, places: &[Place], graph: &calc_skin::Dependencies) {
    let area = |node: usize| match graph.nodes.get(node) {
        Some(DependencyTarget::Source(SourceRef::Cells { areas, .. })) => areas.first().copied(),
        Some(DependencyTarget::Source(SourceRef::Spill { anchor })) => Some(Area(*anchor, *anchor)),
        Some(DependencyTarget::SheetSpan { area, .. }) => Some(*area),
        _ => None,
    };
    for (id, at, _) in places {
        let direct = graph.edges.iter().filter(|edge| {
            edge.kind != DependencyKind::Member && area(edge.from).is_some_and(|from| draft::contains(from, Area(*at, *at)))
        });
        for edge in direct {
            // A name stands between the formula and the cells it names.
            let read: Vec<Area> = match area(edge.to) {
                Some(read) => vec![read],
                None => graph.edges.iter().filter(|next| next.from == edge.to).filter_map(|next| area(next.to)).collect(),
            };
            for read in read {
                let mut inside = false;
                for (other, _, area) in places.iter().filter(|(other, ..)| other != id) {
                    if touches(read, *area) {
                        links.reads.entry(*id).or_default().insert(*other);
                        inside = true;
                    }
                }
                let outside = links.outside.entry(*id).or_default();
                if !inside && !outside.contains(&read) {
                    outside.push(read);
                }
            }
        }
    }
}

fn touches(one: Area, other: Area) -> bool {
    (one.0.0, one.0.1) == (other.0.0, other.0.1)
        && one.0.2 <= other.1.2 && other.0.2 <= one.1.2
        && one.0.3 <= other.1.3 && other.0.3 <= one.1.3
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::{Dependencies, DependencyEdge};
    use std::num::NonZeroU128;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_name_between_two_cells_links_them_and_other_cells_are_told_apart() {
        let id = |number| AnchorId(NonZeroU128::new(number).unwrap());
        let cell = |sheet, row| Area(Key(sheet, 0, row, 2), Key(sheet, 0, row, 2));
        let source = |area: Area| DependencyTarget::Source(SourceRef::Cells { sheet: Sheet(area.0.0, 0), areas: vec![area] });
        let places = [(id(1), Key(2, 0, 2, 2), cell(2, 2)), (id(2), Key(2, 0, 3, 2), cell(2, 3))];
        let name = SourceRef::Name { scope: calc_skin::NameScope::Workbook, name: "Flights".into() };
        let graph = Dependencies {
            nodes: vec![source(cell(2, 3)), DependencyTarget::Source(name), source(cell(2, 2)), source(cell(1, 7))],
            edges: vec![
                DependencyEdge { from: 0, to: 1, kind: DependencyKind::Name },
                DependencyEdge { from: 1, to: 2, kind: DependencyKind::Name },
                DependencyEdge { from: 0, to: 3, kind: DependencyKind::Placed },
            ],
            ..Dependencies::default()
        };
        let mut links = Links::default();
        add(&mut links, &places, &graph);
        assert_eq!(links.reads(id(2)), [id(1)]);
        assert_eq!(links.readers(id(1)), [id(2)]);
        assert_eq!(links.outside(id(2)), [cell(1, 7)]);
        assert!(links.reads(id(1)).is_empty() && links.outside(id(1)).is_empty());
    }
}
