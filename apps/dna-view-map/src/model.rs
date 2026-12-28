//! A small workbook as one picture: every input, formula, table and named cell, and what reads
//! what. The rules here are pure; `board` draws the result.

use super::*;
use calc_skin::{Dependencies, DependencyKind, DependencyTarget, Structure, TableInfo};
use std::collections::{BTreeMap, BTreeSet};

/// The most formulas a workbook has for its first picture to show each of them. One block that remembers has four.
pub(super) const SMALL_FORMULAS: u64 = 150;
/// The most items that picture has.
pub(super) const SMALL_ITEMS: usize = 150;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    Input,
    Formula,
    Run,
    Table,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Item {
    pub area: Area,
    /// Its table name, or the defined name of just these cells.
    pub name: Option<String>,
    pub role: Role,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Link {
    pub source: usize,
    pub reader: usize,
    pub dynamic: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Model {
    /// In reading order: each row of the picture after the rows it reads.
    pub items: Vec<Item>,
    pub links: Vec<Link>,
    /// The row of the picture for each item.
    pub rows: Vec<usize>,
    /// What the picture leaves out, one sentence each.
    pub notes: Vec<String>,
}

fn holds(outer: Area, inner: Area) -> bool {
    contains(outer, inner.0) && contains(outer, inner.1)
}

/// The whole workbook, or `None` when it has too many items to read at once.
pub(super) fn model(structure: &Structure, graph: &Dependencies) -> Option<Model> {
    let table = |area: Area| -> Option<&TableInfo> {
        structure.tables.iter().find(|table| holds(table.area, area))
    };
    let mut items: Vec<Item> = structure
        .tables
        .iter()
        .map(|table| Item { area: table.area, name: Some(table.name.clone()), role: Role::Table })
        .collect();
    items.extend(
        structure
            .runs
            .iter()
            .filter(|run| table(run.extent).is_none())
            .map(|run| Item { area: run.extent, name: None, role: Role::Run }),
    );
    // A lone formula, or an exception inside a run, which is drawn on its own.
    items.extend(
        structure
            .standalone
            .iter()
            .map(|at| Area(*at, *at))
            .filter(|area| table(*area).is_none())
            .map(|area| Item { area, name: None, role: Role::Formula }),
    );
    for port in &structure.ports {
        if let Some(item) = items.iter_mut().find(|item| item.area == port.area) {
            item.name.get_or_insert_with(|| port.name.clone());
        } else if !items.iter().any(|item| holds(item.area, port.area)) {
            items.push(Item { area: port.area, name: Some(port.name.clone()), role: Role::Input });
        }
    }

    let spills: Vec<(Key, Area)> = graph
        .references
        .iter()
        .filter_map(|reference| match reference.source {
            SourceRef::Spill { anchor } => {
                Some((anchor, reference.published_extent.unwrap_or(Area(anchor, anchor))))
            }
            _ => None,
        })
        .collect();
    let formulas = items.len();
    let mut links = BTreeMap::<(usize, usize), bool>::new();
    let mut unnamed = BTreeSet::new();
    let mut spans = false;
    for edge in &graph.edges {
        if edge.kind == DependencyKind::Member {
            continue;
        }
        let Some(DependencyTarget::Source(SourceRef::Cells { areas, .. })) = graph.nodes.get(edge.from) else {
            continue;
        };
        let Some(&reader) = areas.first() else { continue };
        let Some(reader_at) = narrowest(&items[..formulas], reader) else { continue };
        let read = match graph.nodes.get(edge.to) {
            Some(DependencyTarget::Source(SourceRef::Cells { areas, .. })) => areas.first().copied(),
            Some(DependencyTarget::Source(SourceRef::Name { scope, name })) => {
                let area = structure
                    .ports
                    .iter()
                    .find(|port| port.scope == *scope && port.name.eq_ignore_ascii_case(name))
                    .map(|port| port.area);
                if area.is_none() {
                    unnamed.insert(name.clone());
                }
                area
            }
            Some(DependencyTarget::SheetSpan { .. }) => {
                spans = true;
                None
            }
            _ => None,
        };
        let Some(mut read) = read else { continue };
        if let Some((anchor, _)) = spills.iter().find(|(_, extent)| holds(*extent, read)) {
            read = Area(*anchor, *anchor);
        }
        let source = narrowest(&items, read).unwrap_or_else(|| {
            items.push(Item { area: read, name: None, role: Role::Input });
            items.len() - 1
        });
        // A run or a table that reads its own cells shows no loop; one cell that reads itself does.
        if source == reader_at && read != reader {
            continue;
        }
        let dynamic = edge.kind == DependencyKind::Dynamic;
        links.entry((source, reader_at)).and_modify(|held| *held &= dynamic).or_insert(dynamic);
    }
    // A range that is read whole takes in the formulas and named cells that stand in it.
    for range in 0..items.len() {
        if items[range].role != Role::Input || items[range].area.0 == items[range].area.1 {
            continue;
        }
        for part in 0..items.len() {
            if part != range && holds(items[range].area, items[part].area) {
                links.entry((part, range)).or_insert(false);
            }
        }
    }
    if items.len() > SMALL_ITEMS {
        return None;
    }

    let ranks = ranks(items.len(), &links.keys().copied().collect::<Vec<_>>());
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&at| (ranks[at], items[at].area.0, at));
    let mut places = vec![0; items.len()];
    for (place, &at) in order.iter().enumerate() {
        places[at] = place;
    }
    let mut links: Vec<_> = links
        .into_iter()
        .map(|((source, reader), dynamic)| Link { source: places[source], reader: places[reader], dynamic })
        .collect();
    links.sort_unstable();

    let mut notes = Vec::new();
    if structure.port_count > structure.ports.len() as u64 {
        notes.push(format!("{} of {} defined names are read.", structure.ports.len(), structure.port_count));
    }
    if !unnamed.is_empty() {
        let names = unnamed.into_iter().collect::<Vec<_>>().join(", ");
        notes.push(format!("Read by formulas, and not drawn because they are not cells: {names}."));
    }
    if spans {
        notes.push("References across several worksheets are not drawn.".into());
    }
    if !graph.unbound.is_empty() {
        notes.push(format!("{} formulas await calculation, so their connections are not known.", graph.unbound.len()));
    }
    Some(Model {
        rows: order.iter().map(|&at| ranks[at]).collect(),
        items: order.iter().map(|&at| items[at].clone()).collect(),
        links,
        notes,
    })
}

/// The words of a formula that can only be names: not text, functions, sheets, columns of a table or cells.
pub(super) fn names_read(formula: &str) -> Vec<String> {
    let chars: Vec<char> = formula.chars().collect();
    let mut names = Vec::<String>::new();
    let (mut at, mut depth) = (0, 0);
    while let Some(&c) = chars.get(at) {
        let start = at;
        at += 1;
        match c {
            '"' | '\'' => at += chars[at..].iter().position(|&next| next == c).map_or(chars.len() - at, |end| end + 1),
            '[' => depth += 1,
            ']' => depth -= 1,
            _ if c.is_alphanumeric() || matches!(c, '_' | '\\' | '$' | '#') => {
                while chars.get(at).is_some_and(|&next| next.is_alphanumeric() || matches!(next, '_' | '.' | '\\' | '?' | '$')) {
                    at += 1;
                }
                let word: String = chars[start..at].iter().collect();
                let after = chars[at..].iter().find(|next| !next.is_whitespace());
                let other = matches!(after, Some('(' | '!' | '[' | ':'))
                    || start > 0 && matches!(chars[start - 1], '!' | ':')
                    || c.is_ascii_digit() || matches!(c, '$' | '#') || word.contains('$')
                    || word.eq_ignore_ascii_case("true") || word.eq_ignore_ascii_case("false")
                    || is_cell(&word);
                if depth == 0 && !other && !names.iter().any(|held| held.eq_ignore_ascii_case(&word)) {
                    names.push(word);
                }
            }
            _ => {}
        }
    }
    names
}

fn is_cell(word: &str) -> bool {
    let letters = word.chars().take_while(char::is_ascii_alphabetic).count();
    (1..=3).contains(&letters) && word.len() > letters && word[letters..].chars().all(|c| c.is_ascii_digit())
}

/// The smallest item that holds the cells.
fn narrowest(items: &[Item], area: Area) -> Option<usize> {
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| holds(item.area, area))
        .min_by_key(|(_, Item { area, .. })| {
            u64::from(area.1.2 - area.0.2 + 1) * u64::from(area.1.3 - area.0.3 + 1)
        })
        .map(|(at, _)| at)
}

/// Each item one row below the lowest item it reads. Items that read each other share a row.
fn ranks(count: usize, links: &[(usize, usize)]) -> Vec<usize> {
    let mut reaches = vec![vec![false; count]; count];
    for &(source, reader) in links {
        reaches[source][reader] = true;
    }
    for by in 0..count {
        let onward = reaches[by].clone();
        for row in &mut reaches {
            if row[by] {
                for (to, reached) in row.iter_mut().enumerate() {
                    *reached |= onward[to];
                }
            }
        }
    }
    let mut ranks = vec![0; count];
    // A path is never longer than the items it passes, so this settles.
    for _ in 0..count {
        let mut settled = true;
        for &(source, reader) in links {
            let together = reaches[reader][source];
            let least = ranks[source] + usize::from(!together);
            if ranks[reader] < least {
                ranks[reader] = least;
                settled = false;
            }
        }
        if settled {
            break;
        }
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::{DependencyEdge, FormulaRun, NameScope, NamedPort};

    fn area(first: (u32, u32), last: (u32, u32)) -> Area {
        Area(Key(0, 0, first.0, first.1), Key(0, 0, last.0, last.1))
    }

    fn cell(row: u32, column: u32) -> Area {
        area((row, column), (row, column))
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

    fn port(name: &str, area: Area) -> NamedPort {
        NamedPort { name: name.into(), scope: NameScope::Workbook, area, spill: false }
    }

    fn graph(reads: &[(Area, Area)]) -> Dependencies {
        let mut graph = Dependencies::default();
        for (reader, read) in reads {
            let from = graph.nodes.len();
            graph.nodes.push(DependencyTarget::Source(area_source(*reader)));
            graph.nodes.push(DependencyTarget::Source(area_source(*read)));
            graph.edges.push(DependencyEdge { from, to: from + 1, kind: DependencyKind::Placed });
        }
        graph
    }

    fn arrows(model: &Model) -> Vec<(Area, Area)> {
        model.links.iter().map(|link| (model.items[link.source].area, model.items[link.reader].area)).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_v2ef8__inputs_stand_above_their_readers_and_arrows_point_to_the_reader() {
        let mut book = structure(&[cell(3, 1), cell(4, 1)]);
        book.ports = vec![port("Start", cell(1, 1)), port("Total", cell(4, 1))];
        book.port_count = 2;
        let reads = [(cell(3, 1), cell(1, 1)), (cell(3, 1), cell(2, 1)), (cell(4, 1), cell(3, 1))];
        let model = model(&book, &graph(&reads)).unwrap();
        let shown: Vec<_> = model.items.iter().map(|item| (item.area, item.name.as_deref(), item.role)).collect();
        assert_eq!(
            shown,
            [
                (cell(1, 1), Some("Start"), Role::Input),
                (cell(2, 1), None, Role::Input),
                (cell(3, 1), None, Role::Formula),
                (cell(4, 1), Some("Total"), Role::Formula),
            ]
        );
        assert_eq!(model.rows, [0, 0, 1, 2]);
        assert_eq!(
            arrows(&model),
            [(cell(1, 1), cell(3, 1)), (cell(2, 1), cell(3, 1)), (cell(3, 1), cell(4, 1))]
        );
        assert!(model.notes.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_v2ef8__a_circle_shares_a_row_and_its_reader_stands_below() {
        let book = structure(&[cell(1, 1), cell(1, 2), cell(1, 3), cell(5, 5)]);
        let reads = [
            (cell(1, 1), cell(1, 2)),
            (cell(1, 2), cell(1, 1)),
            (cell(1, 3), cell(1, 2)),
            (cell(5, 5), cell(5, 5)),
        ];
        let model = model(&book, &graph(&reads)).unwrap();
        assert_eq!(model.rows, [0, 0, 0, 1]);
        assert_eq!(model.items[3].area, cell(1, 3));
        assert!(arrows(&model).contains(&(cell(5, 5), cell(5, 5))), "a cell that reads itself shows it");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_v2ef8__runs_exceptions_and_ranges_are_one_item_each() {
        // B1:B5 is filled with an exception in B3; C1 sums B1:B5, and C2 sums A1:C1.
        let mut book = structure(&[cell(3, 2), cell(1, 3), cell(2, 3)]);
        book.runs = vec![FormulaRun {
            extent: area((1, 2), (5, 2)),
            r1c1: "=RC[-1]*2".into(),
            members: vec![area((1, 2), (2, 2)), area((4, 2), (5, 2))],
            exceptions: vec![Key(0, 0, 3, 2)],
        }];
        let reads = [
            (cell(2, 2), cell(1, 2)),
            (cell(3, 2), cell(9, 9)),
            (cell(1, 3), area((1, 2), (5, 2))),
            (cell(2, 3), area((1, 1), (1, 3))),
        ];
        let model = model(&book, &graph(&reads)).unwrap();
        let row = area((1, 1), (1, 3));
        let mut seen = arrows(&model);
        seen.sort_by_key(|(source, reader)| (source.0, reader.0));
        assert_eq!(
            seen,
            [
                (row, cell(2, 3)),
                (area((1, 2), (5, 2)), cell(1, 3)),
                (cell(1, 3), row),
                (cell(9, 9), cell(3, 2)),
            ]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_v2ef8__a_picture_too_large_to_read_is_not_drawn() {
        let reads: Vec<_> = (1..=SMALL_ITEMS as u32).map(|row| (cell(1, 9), cell(row * 2, 1))).collect();
        assert_eq!(model(&structure(&[cell(1, 9)]), &graph(&reads)), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_names_of_a_formula_leave_out_what_is_not_a_name() {
        for (formula, names) in [
            ("=Revenue - Costs", &["Revenue", "Costs"][..]),
            ("=SUM(A1:B2, Extra) * TRUE + $C$3", &["Extra"]),
            ("=Rate*rate+1E5", &["Rate"]),
            ("=\"No Name\"&'My Sheet'!A1&Data!B2", &[]),
            ("=SUM(Sales[Amount])+Store.Initial", &["Store.Initial"]),
            ("=#NAME?+Größe", &["Größe"]),
        ] {
            assert_eq!(names_read(formula), names, "{formula}");
        }
    }
}
