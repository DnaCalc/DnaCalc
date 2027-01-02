//! A workbook, a worksheet or a part of one as one picture: every input, formula, table and named cell, and what
//! reads what. The rules here are pure; `levels` asks for what they need and `canvas` draws the result.

use super::*;
use calc_skin::{Dependencies, DependencyKind, DependencyTarget, NameScope, Structure, TableInfo};
use std::collections::{BTreeMap, BTreeSet};

/// The most formulas a workbook has for its first picture to show each of them. One block that remembers has four.
pub(super) const SMALL_FORMULAS: u64 = 150;
/// The most items that one picture has.
pub(super) const SMALL_ITEMS: usize = 150;
/// The most filled formulas of a worksheet whose reads are followed.
const MOST_RUNS: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    Input,
    Formula,
    Run,
    Table,
    /// A whole worksheet, closed.
    Sheet,
    /// Items that stand together on a worksheet, closed.
    Region,
}

/// Whether formulas that are filled over cells read earlier or later cells of what they read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Step {
    Before,
    After,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Item {
    pub area: Area,
    /// Its table name, or the defined name of just these cells.
    pub name: Option<String>,
    pub role: Role,
    /// What a closed item holds, in words.
    pub note: Option<String>,
    /// A closed item holds errors.
    pub fails: bool,
    /// Each cell of a filled formula reads the one before or after it.
    pub step: Option<Step>,
}

impl Item {
    pub fn new(area: Area, role: Role) -> Self {
        Self { area, name: None, role, note: None, fails: false, step: None }
    }

    pub fn named(self, name: impl Into<String>) -> Self {
        Self { name: Some(name.into()), ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Link {
    pub source: usize,
    pub reader: usize,
    pub dynamic: bool,
    /// Between two filled formulas: each cell reads an earlier or a later one.
    pub step: Option<Step>,
}

/// How much of the workbook a picture shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Level {
    /// All of a small workbook. Only here can time and memories be added.
    #[default]
    Whole,
    /// The worksheets of a large workbook.
    Sheets,
    /// One worksheet, or a part of it.
    Part(Area),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Model {
    pub level: Level,
    /// In reading order: each row of the picture after the rows it reads.
    pub items: Vec<Item>,
    pub links: Vec<Link>,
    /// The row of the picture for each item.
    pub rows: Vec<usize>,
    /// What the picture leaves out, one sentence each.
    pub notes: Vec<String>,
}

pub(super) fn holds(outer: Area, inner: Area) -> bool {
    contains(outer, inner.0) && contains(outer, inner.1)
}

pub(super) fn whole_sheet(Sheet(slot, generation): Sheet) -> Area {
    Area(Key(slot, generation, 1, 1), Key(slot, generation, 1_048_576, 16_384))
}

/// The smallest area with both in it.
pub(super) fn around(a: Area, b: Area) -> Area {
    Area(
        Key(a.0.0, a.0.1, a.0.2.min(b.0.2), a.0.3.min(b.0.3)),
        Key(a.0.0, a.0.1, a.1.2.max(b.1.2), a.1.3.max(b.1.3)),
    )
}

/// Where the names of the workbook are, and the names of its worksheets.
pub(super) struct Places<'a> {
    pub names: &'a [(NameScope, String, Area)],
    pub sheet: &'a dyn Fn(Sheet) -> String,
}

/// The items while they are gathered: `links` by place in `items`.
struct Gathered {
    items: Vec<Item>,
    links: BTreeMap<(usize, usize), (bool, Option<Step>)>,
}

/// The whole workbook, or `None` when it has too many items to read at once.
pub(super) fn model(structure: &Structure, graph: &Dependencies) -> Option<Model> {
    let names: Vec<_> = structure.ports.iter().map(|port| (port.scope.clone(), port.name.clone(), port.area)).collect();
    let mut notes = Vec::new();
    let gathered = gather(structure, graph, None, &Places { names: &names, sheet: &|_| String::new() }, &mut notes);
    (gathered.items.len() <= SMALL_ITEMS).then(|| arrange(gathered, Level::Whole, notes))
}

/// One worksheet, or a part of it. What stands on other worksheets is one closed item for each of them, and when
/// there is still too much to read, what stands together is one closed item too.
pub(super) fn part(structure: &Structure, graph: &Dependencies, area: Area, places: &Places<'_>) -> Model {
    let mut notes = Vec::new();
    let mut gathered = gather(structure, graph, Some(area), places, &mut notes);
    let loose = structure.runs.iter().flat_map(|run| &run.members).filter_map(|part| part.area()).map(|part| part.cell_count()).sum::<u64>();
    let unlisted = structure.formulas.saturating_sub(loose).saturating_sub(structure.standalone.len() as u64);
    if unlisted > 0 {
        notes.push(format!("{unlisted} more single formulas are not drawn. Select a part of the worksheet and open it to see those in it."));
    }
    if structure.runs.len() > MOST_RUNS {
        notes.push(format!("What the first {MOST_RUNS} filled formulas read is drawn, of {}.", structure.runs.len()));
    }
    if gathered.items.len() > SMALL_ITEMS {
        gathered = fold(gathered, &mut notes);
    }
    arrange(gathered, Level::Part(area), notes)
}

/// The formula cells whose reads say what this part of a worksheet reads: the first and the last of each filled
/// formula, and every formula that stands alone.
pub(super) fn readers(structure: &Structure) -> Vec<Area> {
    let ends = structure.runs.iter().take(MOST_RUNS).filter_map(|run| Some([run.members.first()?.0, run.members.last()?.1])).flatten();
    let cells: BTreeSet<Key> = ends.chain(structure.standalone.iter().copied()).collect();
    cells.into_iter().map(|at| Area(at, at)).collect()
}

/// Reads of the cells of one filled formula that belong together: the same cells, or as far away from each.
fn together(reads: &[(Key, Vec<(Area, bool)>)]) -> Vec<Vec<(Key, Area, bool)>> {
    let Some(((first, own), rest)) = reads.split_first() else { return Vec::new() };
    let mut left: Vec<(Key, Vec<(Area, bool)>)> = rest.to_vec();
    let mut found: Vec<Vec<(Key, Area, bool)>> = own.iter().map(|&(area, dynamic)| {
        let mut group = vec![(*first, area, dynamic)];
        let far = |from: Key, to: Key| (i64::from(to.2) - i64::from(from.2), i64::from(to.3) - i64::from(from.3));
        for (at, reads) in &mut left {
            let alike = |read: &Area| {
                let corner = |held: Key, now: Key| held == now || far(*first, held) == far(*at, now);
                (held_sheet(*read) == held_sheet(area)) && corner(area.0, read.0) && corner(area.1, read.1)
            };
            // The same cells before the ones that are only as far away.
            if let Some(index) = reads.iter().position(|(read, _)| *read == area).or_else(|| reads.iter().position(|(read, _)| alike(read))) {
                let (read, dynamic) = reads.remove(index);
                group.push((*at, read, dynamic));
            }
        }
        group
    }).collect();
    found.extend(left.into_iter().flat_map(|(at, reads)| reads.into_iter().map(move |(area, dynamic)| vec![(at, area, dynamic)])));
    found
}

fn held_sheet(area: Area) -> Sheet {
    Sheet(area.0.0, area.0.1)
}

/// How the cells of a filled formula stand to what each of them reads of another one or of itself.
fn step(reads: &[(Key, Area, bool)]) -> Option<Step> {
    let before = |(at, area, _): &(Key, Area, bool)| held_sheet(*area) == Sheet(at.0, at.1) && (area.1.2 < at.2 || area.1.2 == at.2 && area.0.2 == at.2 && area.1.3 < at.3);
    let after = |(at, area, _): &(Key, Area, bool)| held_sheet(*area) == Sheet(at.0, at.1) && (area.0.2 > at.2 || area.1.2 == at.2 && area.0.2 == at.2 && area.0.3 > at.3);
    if reads.iter().all(before) { Some(Step::Before) } else if reads.iter().all(after) { Some(Step::After) } else { None }
}

fn gather(structure: &Structure, graph: &Dependencies, within: Option<Area>, places: &Places<'_>, notes: &mut Vec<String>) -> Gathered {
    // A table that is opened shows what is in it.
    let tables: Vec<&TableInfo> = structure.tables.iter().filter(|table| within.is_none_or(|within| !holds(table.area, within))).collect();
    let in_table = |area: Area| tables.iter().any(|table| holds(table.area, area));
    let mut items: Vec<Item> = tables.iter().map(|table| {
        Item { note: Some(format!("{} rows", table.area.1.2 - table.area.0.2 + 1 - table.headers.min(table.area.1.2 - table.area.0.2 + 1))), ..Item::new(table.area, Role::Table).named(&table.name) }
    }).collect();
    items.extend(structure.runs.iter().filter(|run| !in_table(run.extent)).map(|run| Item::new(run.extent, Role::Run)));
    // A lone formula, or an exception inside a run, which is drawn on its own.
    items.extend(structure.standalone.iter().map(|at| Area(*at, *at)).filter(|area| !in_table(*area)).map(|area| Item::new(area, Role::Formula)));
    for port in &structure.ports {
        if let Some(item) = items.iter_mut().find(|item| item.area == port.area) {
            item.name.get_or_insert_with(|| port.name.clone());
        } else if !items.iter().any(|item| holds(item.area, port.area)) {
            items.push(Item::new(port.area, Role::Input).named(&port.name));
        }
    }

    let spills: Vec<(Key, Area)> = graph.references.iter().filter_map(|reference| match reference.source {
        SourceRef::Spill { anchor } => Some((anchor, reference.published_extent.unwrap_or(Area(anchor, anchor)))),
        _ => None,
    }).collect();
    let formulas = items.len();
    let mut unnamed = BTreeSet::new();
    let mut spans = false;
    // What each formula cell reads.
    let mut reads = BTreeMap::<Key, Vec<(Area, bool)>>::new();
    for edge in graph.edges.iter().filter(|edge| edge.kind != DependencyKind::Member) {
        let Some(DependencyTarget::Source(SourceRef::Cells { areas, .. })) = graph.nodes.get(edge.from) else { continue };
        let Some(&Area(reader, _)) = areas.first() else { continue };
        let read = match graph.nodes.get(edge.to) {
            Some(DependencyTarget::Source(SourceRef::Cells { areas, .. })) => areas.first().copied(),
            Some(DependencyTarget::Source(SourceRef::Name { scope, name })) => {
                let area = places.names.iter().find(|(held, own, _)| held == scope && calc_skin::names::defined_names_equal(own, name)).map(|(.., area)| *area);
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
        let dynamic = edge.kind == DependencyKind::Dynamic;
        let held = reads.entry(reader).or_default();
        match held.iter_mut().find(|(area, _)| *area == read) {
            Some((_, held)) => *held &= dynamic,
            None => held.push((read, dynamic)),
        }
    }
    // The cells of one filled formula are read together, and everything else cell by cell.
    let mut groups = Vec::<Vec<(Key, Vec<(Area, bool)>)>>::new();
    for run in &structure.runs {
        let own: Vec<Key> = reads.keys().copied().filter(|at| run.members.iter().any(|part| contains(*part, *at))).collect();
        groups.push(own.into_iter().filter_map(|at| Some((at, reads.remove(&at)?))).collect());
    }
    groups.extend(reads.into_iter().map(|(at, reads)| vec![(at, reads)]));

    let mut links = BTreeMap::<(usize, usize), (bool, Option<Step>)>::new();
    let mut sheets = BTreeMap::<Sheet, usize>::new();
    for group in groups {
        let Some(&(reader, _)) = group.first() else { continue };
        let Some(reader_at) = narrowest(&items[..formulas], Area(reader, reader)) else { continue };
        for alike in together(&group) {
            let dynamic = alike.iter().all(|(.., dynamic)| *dynamic);
            let mut link = |source: usize, step: Option<Step>| {
                links.entry((source, reader_at)).and_modify(|(held, own)| {
                    *held &= dynamic;
                    if *own != step { *own = None; }
                }).or_insert((dynamic, step));
            };
            let area = alike.iter().map(|(_, area, _)| *area).reduce(|a, b| if held_sheet(a) == held_sheet(b) { around(a, b) } else { a }).expect("a read");
            if let Some(within) = within && held_sheet(area) != held_sheet(within) {
                let sheet = held_sheet(area);
                let source = *sheets.entry(sheet).or_insert_with(|| {
                    items.push(Item::new(whole_sheet(sheet), Role::Sheet).named((places.sheet)(sheet)));
                    items.len() - 1
                });
                link(source, None);
                continue;
            }
            let mut by_item = BTreeMap::<Option<usize>, Vec<(Key, Area, bool)>>::new();
            for &read in &alike {
                by_item.entry(narrowest(&items, read.1)).or_default().push(read);
            }
            // Cells that no item holds become one input: together with those that one does, where a filled formula
            // reads along them.
            let loose = by_item.remove(&None).map(|reads| reads.iter().map(|(_, area, _)| *area).reduce(around).expect("a read"));
            if let Some(loose) = loose {
                let source = items.iter().position(|item| item.area == loose).unwrap_or_else(|| {
                    items.push(Item::new(loose, Role::Input));
                    items.len() - 1
                });
                link(source, None);
            }
            for (source, reads) in by_item.into_iter().filter_map(|(source, reads)| Some((source?, reads))) {
                if loose.is_some_and(|loose| loose != items[source].area && holds(loose, items[source].area)) {
                    continue;
                }
                let filled = |at: usize| items[at].role == Role::Run;
                let step = if filled(source) && filled(reader_at) { step(&reads) } else { None };
                if source != reader_at {
                    link(source, step);
                } else if step.is_some() {
                    items[source].step = step;
                } else if items[source].role != Role::Table && reads.iter().any(|(at, area, _)| contains(*area, *at)) {
                    // One cell that reads itself is a circle. A table or a filled formula that reads its own cells is none.
                    link(source, None);
                }
            }
        }
    }
    // A range that is read whole takes in the formulas and named cells that stand in it.
    for range in 0..items.len() {
        if items[range].role != Role::Input || items[range].area.0 == items[range].area.1 {
            continue;
        }
        for part in 0..items.len() {
            if part != range && holds(items[range].area, items[part].area) {
                links.entry((part, range)).or_insert((false, None));
            }
        }
    }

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
    Gathered { items, links }
}

/// Puts the items in reading order.
fn arrange(Gathered { items, links }: Gathered, level: Level, notes: Vec<String>) -> Model {
    let ranks = ranks(items.len(), &links.keys().copied().collect::<Vec<_>>());
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&at| (ranks[at], items[at].area.0, at));
    let mut places = vec![0; items.len()];
    for (place, &at) in order.iter().enumerate() {
        places[at] = place;
    }
    let mut links: Vec<_> = links.into_iter()
        .map(|((source, reader), (dynamic, step))| Link { source: places[source], reader: places[reader], dynamic, step })
        .collect();
    links.sort_unstable();
    Model {
        level,
        rows: order.iter().map(|&at| ranks[at]).collect(),
        items: order.iter().map(|&at| items[at].clone()).collect(),
        links,
        notes,
    }
}

/// Makes one closed item of what stands together, so that about this many are left to read.
const FOLDED: usize = 60;

/// Joins items that stand close to each other on the worksheet: first those that touch, then, as long as there are
/// too many, those with a few empty rows or columns between them.
fn fold(gathered: Gathered, notes: &mut Vec<String>) -> Gathered {
    let Gathered { items, links } = gathered;
    let own: Vec<usize> = (0..items.len()).filter(|&at| items[at].role != Role::Sheet).collect();
    let clusters = |gap: u32| {
        // From the top down; each item joins every cluster that it stands close to.
        let mut order = own.clone();
        order.sort_by_key(|&at| items[at].area.0);
        let mut found = Vec::<(Area, Vec<usize>)>::new();
        for at in order {
            let mut area = items[at].area;
            let mut held = vec![at];
            loop {
                let near = |other: &(Area, Vec<usize>)| {
                    other.0.0.2 <= area.1.2 + gap && area.0.2 <= other.0.1.2 + gap && other.0.0.3 <= area.1.3 + gap && area.0.3 <= other.0.1.3 + gap
                };
                let Some(index) = found.iter().position(near) else { break };
                let (other, parts) = found.swap_remove(index);
                area = around(area, other);
                held.extend(parts);
            }
            found.push((area, held));
        }
        found
    };
    let mut found = clusters(1);
    for gap in [2, 3, 5, 8, 13, 21, 34] {
        if found.len() <= FOLDED {
            break;
        }
        let wider = clusters(gap);
        if wider.len() < 4 {
            break;
        }
        found = wider;
    }
    if found.len() < 2 || found.len() > SMALL_ITEMS {
        // Nothing divides it: the first of them, and what is left out in words.
        let kept: Vec<usize> = own.iter().copied().take(SMALL_ITEMS - 30).chain((0..items.len()).filter(|&at| items[at].role == Role::Sheet).take(30)).collect();
        notes.push(format!("{} of {} items are drawn. Select a part of the worksheet and open it to see the rest.", kept.len(), items.len()));
        let place = |at: usize| kept.iter().position(|&held| held == at);
        return Gathered {
            links: links.into_iter().filter_map(|((from, to), link)| Some(((place(from)?, place(to)?), link))).collect(),
            items: kept.iter().map(|&at| items[at].clone()).collect(),
        };
    }
    let mut places = vec![0; items.len()];
    let mut folded = Vec::new();
    for (area, parts) in found {
        for &at in &parts {
            places[at] = folded.len();
        }
        folded.push(if let [only] = parts.as_slice() { items[*only].clone() } else {
            let count = |role: Role| parts.iter().filter(|&&at| items[at].role == role).count();
            let said = [(Role::Run, "filled formula"), (Role::Formula, "formula"), (Role::Table, "table"), (Role::Input, "input")].into_iter()
                .filter_map(|(role, word)| match count(role) { 0 => None, 1 => Some(format!("1 {word}")), many => Some(format!("{many} {word}s")) });
            Item { note: Some(said.collect::<Vec<_>>().join(", ")), ..Item::new(area, Role::Region) }
        });
    }
    for (at, item) in items.iter().enumerate().filter(|(_, item)| item.role == Role::Sheet) {
        places[at] = folded.len();
        folded.push(item.clone());
    }
    let mut joined = BTreeMap::new();
    for ((from, to), (dynamic, step)) in links {
        let ends = (places[from], places[to]);
        if ends.0 != ends.1 || from == to && folded[ends.0].role != Role::Region {
            let closed = [ends.0, ends.1].iter().any(|&at| folded[at].role == Role::Region);
            joined.entry(ends).and_modify(|(held, _): &mut (bool, Option<Step>)| *held &= dynamic).or_insert((dynamic, step.filter(|_| !closed)));
        }
    }
    Gathered { items: folded, links: joined }
}

/// One worksheet of a large workbook.
pub(super) struct Page {
    pub sheet: Sheet,
    pub name: String,
    pub hidden: bool,
    pub formulas: u64,
    /// The error values its cells show, by how often.
    pub errors: Vec<(String, u64)>,
}

/// The worksheets of a workbook, and which reads which.
pub(super) fn sheets(pages: &[Page], links: &[(Sheet, Sheet, bool)]) -> Model {
    let mut notes = Vec::new();
    if pages.len() > SMALL_ITEMS {
        notes.push(format!("{SMALL_ITEMS} of {} worksheets are drawn. The list beside the map has them all.", pages.len()));
    }
    let shown = &pages[..pages.len().min(SMALL_ITEMS)];
    let items = shown.iter().map(|page| {
        let formulas = match page.formulas { 0 => "No formulas".into(), 1 => "1 formula".into(), many => format!("{} formulas", grouped(many)) };
        let hidden = page.hidden.then(|| "hidden".to_owned());
        let errors = page.errors.iter().map(|(name, count)| format!("{count} × {name}"));
        Item {
            note: Some([formulas].into_iter().chain(hidden).chain(errors).collect::<Vec<_>>().join(" · ")),
            fails: !page.errors.is_empty(),
            ..Item::new(whole_sheet(page.sheet), Role::Sheet).named(&page.name)
        }
    }).collect();
    let place = |sheet: Sheet| shown.iter().position(|page| page.sheet == sheet);
    let links = links.iter().filter(|(source, reader, _)| source != reader)
        .filter_map(|&(source, reader, dynamic)| Some(((place(source)?, place(reader)?), (dynamic, None)))).collect();
    arrange(Gathered { items, links }, Level::Sheets, notes)
}

/// A count with a space between thousands.
pub(super) fn grouped(count: u64) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            text.push('\u{202f}');
        }
        text.push(digit);
    }
    text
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

    fn places<'a>() -> Places<'a> {
        Places { names: &[], sheet: &|_| "Rates".into() }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_filled_formula_reads_ranges_and_its_own_cell_before_is_no_circle() {
        // Row 3 is =C2*Rates!B1, and row 4 is =B4+C3: each month adds to the one before.
        let run = |row: u32| FormulaRun { extent: area((row, 3), (row, 14)), r1c1: String::new(), members: vec![area((row, 3), (row, 14))], exceptions: vec![] };
        let book = Structure { runs: vec![run(3), run(4)], formulas: 24, ..structure(&[]) };
        let sheet = whole_sheet(Sheet(0, 0));
        assert_eq!(readers(&book), [cell(3, 3), cell(3, 14), cell(4, 3), cell(4, 14)]);
        let rate = Area(Key(1, 0, 1, 2), Key(1, 0, 1, 2));
        let reads = [
            (cell(3, 3), cell(2, 3)), (cell(3, 3), rate), (cell(3, 14), cell(2, 14)), (cell(3, 14), rate),
            (cell(4, 3), cell(4, 2)), (cell(4, 3), cell(3, 3)), (cell(4, 14), cell(4, 13)), (cell(4, 14), cell(3, 14)),
        ];
        let model = part(&book, &graph(&reads), sheet, &places());
        let mut seen = arrows(&model);
        seen.sort_by_key(|(source, reader)| (reader.0, source.0));
        let (third, fourth) = (area((3, 3), (3, 14)), area((4, 3), (4, 14)));
        assert_eq!(seen, [(area((2, 3), (2, 14)), third), (whole_sheet(Sheet(1, 0)), third), (third, fourth), (cell(4, 2), fourth)]);
        let steps: Vec<_> = model.items.iter().filter(|item| item.role == Role::Run).map(|item| item.step).collect();
        assert_eq!(steps, [None, Some(Step::Before)]);
        assert!(model.items.iter().any(|item| item.role == Role::Sheet && item.name.as_deref() == Some("Rates")));
        assert!(model.notes.is_empty(), "{:?}", model.notes);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_crowded_worksheet_is_drawn_by_what_stands_together() {
        // Eight blocks of 40 formulas, with rows between them. Each block's first formula reads the block before it.
        let at = |block: u32, index: u32| cell(block * 14 + index / 4 + 1, index % 4 + 2);
        let cells: Vec<_> = (0..8).flat_map(|block| (0..40).map(move |index| at(block, index))).collect();
        let reads: Vec<_> = (1..8).map(|block| (at(block, 0), at(block - 1, 5))).chain([(at(2, 3), at(2, 9))]).collect();
        let model = part(&structure(&cells), &graph(&reads), whole_sheet(Sheet(0, 0)), &places());
        assert_eq!(model.items.len(), 8);
        assert!(model.items.iter().all(|item| item.role == Role::Region && item.note.as_deref() == Some("40 formulas")), "{:?}", model.items);
        assert_eq!(model.links.len(), 7);
        // One that nothing divides shows its first formulas and says so.
        let dense: Vec<_> = (0..300).map(|index| cell(index / 10 + 1, index % 10 + 1)).collect();
        let model = part(&structure(&dense), &graph(&[]), whole_sheet(Sheet(0, 0)), &places());
        assert_eq!((model.items.len(), model.notes.len()), (120, 1));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_worksheets_of_a_large_workbook_are_one_picture() {
        let page = |slot: u32, name: &str, formulas: u64| Page { sheet: Sheet(slot, 0), name: name.into(), hidden: slot == 2, formulas, errors: vec![] };
        let pages = [page(0, "Input", 0), page(1, "Model", 12_400), page(2, "Old", 1)];
        let model = sheets(&pages, &[(Sheet(0, 0), Sheet(1, 0), false), (Sheet(1, 0), Sheet(1, 0), false)]);
        let notes: Vec<_> = model.items.iter().map(|item| item.note.as_deref().unwrap()).collect();
        assert_eq!(notes, ["No formulas", "1 formula · hidden", "12\u{202f}400 formulas"]);
        assert_eq!(model.links.len(), 1);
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
