//! Which workbook sources a Notebook starts from, and the order to read them in. The draft of
//! a whole workbook and the link of selected cells share these rules: each chosen source comes
//! with the inputs it reads directly, inputs come before their readers, and what is missing
//! from the result is said.

use super::*;
use calc_skin::{
    Dependencies, DependencyDirection, DependencyGrouping, DependencyKind, DependencyTarget, Evidence, NameScope,
    Structure,
};
use std::collections::{BTreeSet, HashMap};

/// The most sources one draft or one link brings in.
pub(super) const MOST: usize = 100;

/// A source someone chose, or that the workbook's structure names.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Seed {
    pub kind: Kind,
    pub source: SourceRef,
    pub area: Area,
    /// How many of the workbook's formulas it shows.
    pub formulas: u64,
}

/// One item of a draft, in reading order.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub kind: Kind,
    pub source: SourceRef,
    pub area: Area,
    /// Read by a chosen source, and not itself chosen.
    pub input: bool,
    /// It reads a source that reads it, so no order puts all inputs first.
    pub circular: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Draft {
    pub rows: Vec<Row>,
    /// What the rows leave out, one sentence each.
    pub notes: Vec<String>,
}

/// What the workbook answered about the formulas of the seeds.
#[derive(Default)]
pub(super) struct Reads {
    pub graphs: Vec<Dependencies>,
    /// Long ranges were followed from their first cell only.
    pub first_cells_only: bool,
    /// Some inputs could not be read at all.
    pub refused: bool,
}

pub(super) fn cells(area: Area) -> SourceRef {
    source_area(area)
}

fn single(area: Area) -> bool {
    area.0 == area.1
}

fn same_sheet(a: Area, b: Area) -> bool {
    (a.0.0, a.0.1) == (b.0.0, b.0.1)
}

pub(super) fn contains(outer: Area, inner: Area) -> bool {
    same_sheet(outer, inner)
        && outer.0.2 <= inner.0.2
        && outer.0.3 <= inner.0.3
        && outer.1.2 >= inner.1.2
        && outer.1.3 >= inner.1.3
}

fn meets(a: Area, b: Area) -> bool {
    same_sheet(a, b) && a.0.2 <= b.1.2 && b.0.2 <= a.1.2 && a.0.3 <= b.1.3 && b.0.3 <= a.1.3
}

fn count(area: Area) -> u64 {
    u64::from(area.1.2 - area.0.2 + 1) * u64::from(area.1.3 - area.0.3 + 1)
}

fn kind_of(area: Area) -> Kind {
    if single(area) { Kind::Formula } else { Kind::Table { name: None } }
}

/// The tables and formulas of a workbook. A formula inside a table belongs to the table.
pub(super) fn seeds(structure: &Structure) -> Vec<Seed> {
    let mut seeds: Vec<_> = structure
        .tables
        .iter()
        .map(|table| Seed {
            kind: Kind::Table { name: Some(table.name.clone()) },
            source: cells(table.area),
            area: table.area,
            formulas: 0,
        })
        .collect();
    let formulas = structure
        .runs
        .iter()
        .flat_map(|run| run.members.iter().copied())
        .chain(structure.standalone.iter().map(|at| Area(*at, *at)));
    let mut seen = BTreeSet::new();
    for area in formulas {
        if !seen.insert((area.0, area.1)) {
            continue;
        }
        if let Some(table) =
            seeds[..structure.tables.len()].iter_mut().find(|table| contains(table.area, area))
        {
            table.formulas += count(area);
        } else {
            seeds.push(Seed { kind: kind_of(area), source: cells(area), area, formulas: count(area) });
        }
    }
    seeds.sort_by_key(|seed| seed.area.0);
    seeds
}

/// The selected cells: each area is one source, and a spill is its formula.
pub(super) fn chosen(target: &SourceRef) -> Result<Vec<Seed>, String> {
    let seeds: Vec<_> = match target {
        SourceRef::Cells { areas, .. } => areas
            .iter()
            .map(|area| Seed { kind: kind_of(*area), source: cells(*area), area: *area, formulas: 0 })
            .collect(),
        SourceRef::Spill { anchor } => vec![Seed {
            kind: Kind::Formula,
            source: target.clone(),
            area: Area(*anchor, *anchor),
            formulas: 0,
        }],
        _ => Vec::new(),
    };
    if seeds.is_empty() {
        return Err("Select a cell, a spill, or a range.".into());
    }
    if seeds.len() > MOST {
        return Err(format!("Select at most {MOST} separate cells or ranges."));
    }
    Ok(seeds)
}

/// The direct reads to ask about, one question for each worksheet.
pub(super) fn questions(seeds: &[Seed], first_cells_only: bool) -> Vec<query::Deps> {
    let mut sheets: BTreeMap<Sheet, Vec<Area>> = BTreeMap::new();
    for seed in seeds.iter().take(MOST) {
        let area = if first_cells_only { Area(seed.area.0, seed.area.0) } else { seed.area };
        sheets.entry(Sheet(area.0.0, area.0.1)).or_default().push(area);
    }
    sheets
        .into_iter()
        .map(|(sheet, areas)| query::Deps {
            of: SourceRef::Cells { sheet, areas },
            dir: DependencyDirection::Precedents,
            depth: 1,
            group: DependencyGrouping::Reference,
        })
        .collect()
}

/// Joins areas that touch, so the inputs of a filled column read as one range.
fn joined(mut areas: Vec<Area>) -> Vec<Area> {
    fn pass(areas: Vec<Area>, joins: impl Fn(&mut Area, Area) -> bool) -> Vec<Area> {
        let mut out: Vec<Area> = Vec::new();
        for area in areas {
            if !out.last_mut().is_some_and(|last| joins(last, area)) {
                out.push(area);
            }
        }
        out
    }
    areas.sort_by_key(|a| (a.0.0, a.0.1, a.0.3, a.1.3, a.0.2));
    let mut areas = pass(areas, |last, next| {
        let joins = same_sheet(*last, next)
            && (last.0.3, last.1.3) == (next.0.3, next.1.3)
            && next.0.2 <= last.1.2.saturating_add(1);
        if joins {
            last.1.2 = last.1.2.max(next.1.2);
        }
        joins
    });
    areas.sort_by_key(|a| (a.0.0, a.0.1, a.0.2, a.1.2, a.0.3));
    pass(areas, |last, next| {
        let joins = same_sheet(*last, next)
            && (last.0.2, last.1.2) == (next.0.2, next.1.2)
            && next.0.3 <= last.1.3.saturating_add(1);
        if joins {
            last.1.3 = last.1.3.max(next.1.3);
        }
        joins
    })
}

struct Item {
    seed: Seed,
    input: bool,
}

/// Puts the seeds and what they read directly into one bounded chain, inputs first.
/// `whole_book` says that the seeds stand for all of the workbook's formulas.
pub(super) fn draft(seeds: &[Seed], structure: Option<&Structure>, reads: &Reads, whole_book: bool) -> Draft {
    let mut notes = Vec::new();
    let mut unnamed = false;
    let mut spans = false;

    // A spill is one source however much of it a formula reads.
    let mut spills = HashMap::new();
    for reference in reads.graphs.iter().flat_map(|graph| &graph.references) {
        if let SourceRef::Spill { anchor } = reference.source {
            spills.insert(anchor, reference.published_extent.unwrap_or(Area(anchor, anchor)));
        }
    }

    let known = &seeds[..seeds.len().min(MOST)];
    let mut found: Vec<Vec<Area>> = vec![Vec::new(); known.len()];
    for graph in &reads.graphs {
        for edge in &graph.edges {
            if edge.kind == DependencyKind::Member {
                continue;
            }
            let Some(DependencyTarget::Source(SourceRef::Cells { areas, .. })) = graph.nodes.get(edge.from) else {
                continue;
            };
            let Some(&reader) = areas.first() else { continue };
            let read: Vec<Area> = match graph.nodes.get(edge.to) {
                Some(DependencyTarget::Source(SourceRef::Cells { areas, .. })) => areas.clone(),
                Some(DependencyTarget::Source(SourceRef::Name { scope, name })) => {
                    let area = structure.and_then(|structure| named(structure, scope, name));
                    unnamed |= area.is_none()
                        && structure.is_none_or(|structure| structure.port_count > structure.ports.len() as u64);
                    area.into_iter().collect()
                }
                Some(DependencyTarget::SheetSpan { .. }) => {
                    spans = true;
                    continue;
                }
                _ => continue,
            };
            for (at, seed) in known.iter().enumerate() {
                if contains(seed.area, reader) {
                    found[at].extend(read.iter().map(|area| {
                        spills
                            .iter()
                            .find(|(_, extent)| contains(**extent, *area))
                            .map_or(*area, |(anchor, _)| Area(*anchor, *anchor))
                    }));
                }
            }
        }
    }
    let found: Vec<Vec<Area>> = found
        .into_iter()
        .zip(known)
        .map(|(mut areas, seed)| {
            if single(seed.area) {
                areas.sort_by_key(|area| (area.0, area.1));
                areas.dedup();
                areas
            } else {
                joined(areas)
            }
        })
        .collect();

    let mut items: Vec<Item> = Vec::new();
    let mut omitted = false;
    for (seed, areas) in known.iter().zip(&found) {
        let mut wider: Vec<_> = areas.iter().flat_map(|area| uncovered(*area, known, !single(seed.area))).collect();
        wider.sort_by_key(|area| std::cmp::Reverse(count(*area)));
        let mut inputs: Vec<Seed> = Vec::new();
        for area in wider {
            let input = input_of(area, structure, &spills);
            let held = known
                .iter()
                .chain(items.iter().map(|item| &item.seed))
                .chain(&inputs)
                .any(|held| contains(held.area, input.area));
            if !held {
                inputs.push(input);
            }
        }
        // Every source someone chose keeps its place, and the inputs share what is left.
        let waiting = if whole_book { 1 } else { known.len() - items.iter().filter(|item| !item.input).count() };
        if items.len() + waiting + inputs.len() > MOST {
            omitted = true;
            if whole_book {
                break;
            }
            inputs.truncate(MOST - items.len() - waiting);
        }
        items.extend(inputs.into_iter().map(|seed| Item { seed, input: true }));
        items.push(Item { seed: seed.clone(), input: false });
    }
    // Inputs join as they are found, so a later one can hold an earlier one.
    let areas: Vec<_> = items.iter().map(|item| item.seed.area).collect();
    let mut at = 0;
    items.retain(|item| {
        let here = at;
        at += 1;
        !(item.input
            && areas.iter().enumerate().any(|(other, area)| {
                other != here && contains(*area, areas[here]) && (*area != areas[here] || other < here)
            }))
    });
    items.sort_by_key(|item| (item.seed.area.0, item.input));

    // What each item reads among the others. An input range is read after the formulas in it.
    let reads_of: Vec<BTreeSet<usize>> = items
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let own;
            let areas = match known.iter().position(|seed| !item.input && seed.area == item.seed.area) {
                Some(seed) => &found[seed],
                None => {
                    own = vec![item.seed.area];
                    &own
                }
            };
            (0..items.len())
                .filter(|other| {
                    let itself = *other == at;
                    let directly = !item.input && single(item.seed.area);
                    (!itself || directly)
                        && (!item.input || !items[*other].input)
                        && areas.iter().any(|area| meets(*area, items[*other].seed.area))
                })
                .collect()
        })
        .collect();
    let order = reading_order(&reads_of);
    let circular: Vec<bool> = (0..items.len()).map(|at| reaches(&reads_of, at)).collect();

    let shown: u64 = items.iter().map(|item| item.seed.formulas).sum();
    if whole_book && let Some(structure) = structure && shown < structure.formulas {
        notes.push(format!("This draft shows {shown} of the workbook's {} formulas.", structure.formulas));
    }
    if omitted && !whole_book {
        notes.push(format!("Only {MOST} cells and ranges fit, so some inputs are left out."));
    }
    if reads.refused {
        notes.push("Some inputs could not be read, so they may be missing or out of order.".into());
    } else if reads.first_cells_only && known.iter().any(|seed| !single(seed.area)) {
        notes.push("The inputs of each range are those of its first cell only.".into());
    }
    if reads.graphs.iter().any(|graph| !graph.unbound.is_empty()) {
        notes.push("Some formulas have not been calculated yet, so their inputs are not known.".into());
    }
    if spans {
        notes.push("References across several worksheets are not followed.".into());
    }
    if unnamed {
        notes.push("Some defined names are not followed.".into());
    }
    if circular.contains(&true) {
        notes.push("Some of these read each other, so they cannot all come after their inputs.".into());
    }
    Draft {
        rows: order
            .into_iter()
            .map(|at| Row {
                kind: items[at].seed.kind.clone(),
                source: items[at].seed.source.clone(),
                area: items[at].seed.area,
                input: items[at].input,
                circular: circular[at],
            })
            .collect(),
        notes,
    }
}

/// What is left of a read when the formulas that already have a place are taken out. With `split`, whole rows of
/// formulas are cut from it: the reads of a filled row are joined, and take in the lines above and beside it.
fn uncovered(area: Area, known: &[Seed], split: bool) -> Vec<Area> {
    let shared: Vec<Area> = known.iter().filter(|seed| seed.formulas > 0).filter_map(|seed| {
        meets(area, seed.area).then(|| Area(
            Key(area.0.0, area.0.1, area.0.2.max(seed.area.0.2), area.0.3.max(seed.area.0.3)),
            Key(area.0.0, area.0.1, area.1.2.min(seed.area.1.2), area.1.3.min(seed.area.1.3)),
        ))
    }).collect();
    if shared.iter().map(|area| count(*area)).sum::<u64>() >= count(area) && !shared.contains(&area) {
        return Vec::new();
    }
    let mut left = vec![area];
    for cut in shared.iter().filter(|cut| split && **cut != area && (cut.0.3, cut.1.3) == (area.0.3, area.1.3)) {
        left = left.into_iter().flat_map(|part| {
            if cut.1.2 < part.0.2 || cut.0.2 > part.1.2 {
                return vec![part];
            }
            let above = (cut.0.2 > part.0.2).then(|| Area(part.0, Key(part.1.0, part.1.1, cut.0.2 - 1, part.1.3)));
            let below = (cut.1.2 < part.1.2).then(|| Area(Key(part.0.0, part.0.1, cut.1.2 + 1, part.0.3), part.1));
            above.into_iter().chain(below).collect()
        }).collect();
    }
    left
}

fn named(structure: &Structure, scope: &NameScope, name: &str) -> Option<Area> {
    structure
        .ports
        .iter()
        .find(|port| port.scope == *scope && calc_skin::names::defined_names_equal(&port.name, name))
        .map(|port| port.area)
}

/// The item for a read: a spill by its formula, a table by its name, or the cells themselves.
fn input_of(area: Area, structure: Option<&Structure>, spills: &HashMap<Key, Area>) -> Seed {
    if single(area) && spills.contains_key(&area.0) {
        return Seed { kind: Kind::Formula, source: SourceRef::Spill { anchor: area.0 }, area, formulas: 0 };
    }
    let table = structure
        .filter(|_| !single(area))
        .and_then(|structure| structure.tables.iter().find(|table| contains(table.area, area)));
    match table {
        Some(table) => Seed {
            kind: Kind::Table { name: Some(table.name.clone()) },
            source: cells(table.area),
            area: table.area,
            formulas: 0,
        },
        None => Seed { kind: kind_of(area), source: cells(area), area, formulas: 0 },
    }
}

/// Each item after what it reads, and otherwise in the order given.
fn reading_order(reads: &[BTreeSet<usize>]) -> Vec<usize> {
    fn visit(at: usize, reads: &[BTreeSet<usize>], seen: &mut [bool], order: &mut Vec<usize>) {
        if std::mem::replace(&mut seen[at], true) {
            return;
        }
        for &read in &reads[at] {
            visit(read, reads, seen, order);
        }
        order.push(at);
    }
    let mut seen = vec![false; reads.len()];
    let mut order = Vec::with_capacity(reads.len());
    for at in 0..reads.len() {
        visit(at, reads, &mut seen, &mut order);
    }
    order
}

fn reaches(reads: &[BTreeSet<usize>], from: usize) -> bool {
    let mut seen = BTreeSet::new();
    let mut next: Vec<usize> = reads[from].iter().copied().collect();
    while let Some(at) = next.pop() {
        if at == from {
            return true;
        }
        if seen.insert(at) {
            next.extend(&reads[at]);
        }
    }
    false
}

pub(super) fn body<T>(evidence: Evidence<T>) -> Option<T> {
    match evidence {
        Evidence::Derived { body, .. } | Evidence::Observed { body, .. } => Some(body),
        Evidence::Unavailable { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::{DependencyEdge, FormulaRun, NamedPort, TableInfo};

    fn at(row: u32, column: u32) -> Key {
        Key(1, 0, row, column)
    }

    fn area(first: (u32, u32), last: (u32, u32)) -> Area {
        Area(at(first.0, first.1), at(last.0, last.1))
    }

    fn cell(row: u32, column: u32) -> Area {
        area((row, column), (row, column))
    }

    fn graph(reads: &[(Area, Area)]) -> Reads {
        let mut graph = Dependencies::default();
        for (reader, read) in reads {
            let from = graph.nodes.len();
            graph.nodes.push(DependencyTarget::Source(cells(*reader)));
            graph.nodes.push(DependencyTarget::Source(cells(*read)));
            graph.edges.push(DependencyEdge { from, to: from + 1, kind: DependencyKind::Placed });
        }
        Reads { graphs: vec![graph], ..Reads::default() }
    }

    fn structure(standalone: &[Area]) -> Structure {
        Structure {
            tables: vec![],
            runs: vec![],
            formulas: standalone.len() as u64,
            standalone: standalone.iter().map(|area| area.0).collect(),
            ports: vec![],
            port_count: 0,
            values: Vec::new(),
            value_count: 0,
        }
    }

    fn areas(draft: &Draft) -> Vec<Area> {
        draft.rows.iter().map(|row| row.area).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5u9c__a_lone_formula_comes_after_its_inputs_on_both_ways_in() {
        let book = structure(&[cell(3, 1)]);
        let reads = graph(&[(cell(3, 1), cell(1, 1)), (cell(3, 1), cell(2, 1))]);
        let all = draft(&seeds(&book), Some(&book), &reads, true);
        assert_eq!(areas(&all), [cell(1, 1), cell(2, 1), cell(3, 1)]);
        assert_eq!(all.rows.iter().map(|row| row.input).collect::<Vec<_>>(), [true, true, false]);
        assert!(all.notes.is_empty());
        let linked = draft(&chosen(&cells(cell(3, 1))).unwrap(), None, &reads, false);
        assert_eq!(linked.rows, all.rows);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5u9c__inputs_come_first_even_when_they_stand_below() {
        let book = structure(&[cell(1, 1), cell(5, 1), cell(9, 1)]);
        let reads = graph(&[(cell(1, 1), cell(5, 1)), (cell(5, 1), cell(9, 1)), (cell(9, 1), cell(20, 1))]);
        let all = draft(&seeds(&book), Some(&book), &reads, true);
        assert_eq!(areas(&all), [cell(20, 1), cell(9, 1), cell(5, 1), cell(1, 1)]);
        assert!(all.rows.iter().all(|row| !row.circular));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5u9c__formulas_that_read_each_other_are_marked_and_their_reader_is_not() {
        let book = structure(&[cell(1, 1), cell(1, 2), cell(1, 3), cell(4, 4)]);
        let reads = graph(&[
            (cell(1, 1), cell(1, 2)),
            (cell(1, 2), cell(1, 1)),
            (cell(1, 3), cell(1, 1)),
            (cell(4, 4), cell(4, 4)),
        ]);
        let all = draft(&seeds(&book), Some(&book), &reads, true);
        let circular: BTreeMap<_, _> = all.rows.iter().map(|row| (row.area.0, row.circular)).collect();
        assert_eq!(
            circular,
            BTreeMap::from([(at(1, 1), true), (at(1, 2), true), (at(1, 3), false), (at(4, 4), true)])
        );
        assert_eq!(all.notes.len(), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5u9c__runs_exceptions_tables_and_names_appear_once() {
        // B1:B5 fills =A1*2 with an exception in B3, D1:E4 is a table with a calculated column.
        let mut book = structure(&[cell(3, 2)]);
        let run = |extent, members, exceptions| FormulaRun { extent, r1c1: String::new(), members, exceptions };
        book.runs = vec![
            run(area((1, 2), (5, 2)), vec![area((1, 2), (2, 2)), area((4, 2), (5, 2))], vec![at(3, 2)]),
            run(area((2, 5), (4, 5)), vec![area((2, 5), (4, 5))], vec![]),
        ];
        book.tables = vec![TableInfo {
            name: "Orders".into(),
            area: area((1, 4), (4, 5)),
            headers: 1,
            totals: 0,
            columns: vec!["Qty".into(), "Cost".into()],
            id: 0, column_ids: Vec::new(), calculated: Vec::new(), empty: false,
        }];
        book.formulas = 8;
        book.ports = vec![NamedPort { name: "Rate".into(), scope: NameScope::Workbook, area: cell(9, 9), spill: false }];
        book.port_count = 1;
        let mut reads = graph(&[
            (cell(1, 2), cell(1, 1)),
            (cell(2, 2), cell(2, 1)),
            (cell(4, 2), cell(4, 1)),
            (cell(5, 2), cell(5, 1)),
            (cell(3, 2), area((2, 5), (4, 5))),
            (cell(2, 5), cell(2, 4)),
        ]);
        let from = reads.graphs[0].nodes.len();
        reads.graphs[0].nodes.push(DependencyTarget::Source(cells(cell(3, 2))));
        reads.graphs[0]
            .nodes
            .push(DependencyTarget::Source(SourceRef::Name { scope: NameScope::Workbook, name: "RATE".into() }));
        reads.graphs[0].edges.push(DependencyEdge { from, to: from + 1, kind: DependencyKind::Name });
        let all = draft(&seeds(&book), Some(&book), &reads, true);
        assert_eq!(
            areas(&all),
            [
                area((1, 1), (2, 1)),
                area((1, 2), (2, 2)),
                area((1, 4), (4, 5)),
                cell(9, 9),
                cell(3, 2),
                area((4, 1), (5, 1)),
                area((4, 2), (5, 2)),
            ]
        );
        assert!(all.notes.is_empty(), "{:?}", all.notes);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5u9c__a_long_workbook_is_cut_and_says_so() {
        let formulas: Vec<_> = (1..=150).map(|row| cell(row * 2, 2)).collect();
        let book = structure(&formulas);
        let reads: Vec<_> = formulas.iter().map(|at| (*at, cell(at.0.2, 1))).collect();
        let all = draft(&seeds(&book), Some(&book), &graph(&reads), true);
        assert_eq!(all.rows.len(), MOST);
        assert_eq!(all.notes, ["This draft shows 50 of the workbook's 150 formulas."]);

        let wide: Vec<_> = (1..=150).map(|row| (cell(1, 9), cell(row * 2, 2))).collect();
        let linked = draft(&chosen(&cells(cell(1, 9))).unwrap(), None, &graph(&wide), false);
        assert_eq!(linked.rows.len(), MOST);
        assert_eq!(linked.rows.last().unwrap().area, cell(1, 9));
        assert_eq!(linked.notes.len(), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_n5u9c__an_empty_workbook_drafts_nothing() {
        let book = structure(&[]);
        assert_eq!(draft(&seeds(&book), Some(&book), &Reads::default(), true), Draft::default());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn filled_rows_are_cut_from_what_a_row_reads() {
        let area = |top, left, bottom, right| Area(Key(0, 0, top, left), Key(0, 0, bottom, right));
        let known: Vec<_> = [8, 9, 11].into_iter()
            .map(|row| area(row, 2, row, 13))
            .map(|area| Seed { kind: kind_of(area), source: cells(area), area, formulas: 12 })
            .collect();
        assert_eq!(uncovered(area(8, 2, 9, 13), &known, true), []);
        assert_eq!(uncovered(area(7, 2, 11, 13), &known, true), [area(7, 2, 7, 13), area(10, 2, 10, 13)]);
        assert_eq!(uncovered(area(7, 2, 11, 13), &known, false), [area(7, 2, 11, 13)]);
        assert_eq!(uncovered(area(1, 2, 3, 13), &known, true), [area(1, 2, 3, 13)]);
    }
}
