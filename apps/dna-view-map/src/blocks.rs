//! The model as blocks and wires: what the items of a picture are once the cells of a clock and of each memory
//! are one block each. The rules here are pure; `canvas` draws the result.

use super::*;
use crate::model::{Level, Model, Role, Step, names_read};
use calc_skin::Response;
use crate::time::{self, Clock, Memory, Words};
use std::collections::{BTreeMap, BTreeSet};

/// The most loops that are listed.
const MAX_LOOPS: usize = 12;
/// The most steps to look for them.
const LOOP_STEPS: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    /// A cell with a value and no formula.
    Value,
    Formula,
    /// A memory that adds to what it holds.
    Stock,
    /// A memory that shows the value of the tick before.
    Memory,
    Clock,
    Range,
    Run,
    Table,
    /// A closed worksheet.
    Sheet,
    /// A closed part of a worksheet.
    Region,
    /// A name that formulas read and the workbook doesn't have.
    Missing,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Value => "value",
            Self::Formula => "formula",
            Self::Stock => "stock",
            Self::Memory => "memory",
            Self::Clock => "clock",
            Self::Range => "range",
            Self::Run => "run",
            Self::Table => "table",
            Self::Sheet => "sheet",
            Self::Region => "region",
            Self::Missing => "missing",
        }
    }

    pub fn remembers(self) -> bool {
        matches!(self, Self::Stock | Self::Memory)
    }

    /// It has more in it, on a picture of its own.
    pub fn opens(self) -> bool {
        matches!(self, Self::Sheet | Self::Region | Self::Table)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Block {
    pub kind: Kind,
    /// The cells it stands for. For a clock or a memory, the cell that shows its value.
    pub area: Area,
    pub name: Option<String>,
    /// What its cell holds as entered: the first cell of a filled formula. For a memory, what it becomes with each tick.
    pub entry: String,
    pub memory: Option<Memory>,
    /// What a closed block holds, in words.
    pub note: Option<String>,
    pub fails: bool,
    /// Each cell of a filled formula reads the one before or after it.
    pub step: Option<Step>,
}

impl Block {
    pub fn new(kind: Kind, area: Area) -> Self {
        Self { kind, area, name: None, entry: String::new(), memory: None, note: None, fails: false, step: None }
    }

    pub fn at(&self) -> Key {
        self.area.0
    }

    pub fn single(&self) -> bool {
        self.area.0 == self.area.1
    }
}

/// What a wire brings its value to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Into {
    Formula,
    /// What a memory becomes with the next tick: the value waits there until then.
    Next,
    Start,
    /// The clock's condition to stop.
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Wire {
    pub from: usize,
    pub to: usize,
    pub into: Into,
    pub dynamic: bool,
    pub step: Option<Step>,
}

/// What one round of a loop takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Round {
    /// Nothing: the circle is within one calculation.
    Calculation,
    /// The loop runs along filled formulas, from one row or column to the next. It is no circle of cells.
    Row,
    /// It passes a memory.
    Tick,
}

/// Blocks that feed each other in a circle, in the direction of the wires.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Loop {
    pub blocks: Vec<usize>,
    pub round: Round,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Picture {
    pub level: Level,
    pub blocks: Vec<Block>,
    pub wires: Vec<Wire>,
    pub loops: Vec<Loop>,
    pub clock: Option<Clock>,
    /// Every named cell of the model, the hidden parts of blocks as well.
    pub names: Vec<(String, Key)>,
    pub notes: Vec<String>,
}

impl Picture {
    pub fn block_at(&self, at: Key) -> Option<usize> {
        let part = |block: &Block| block.memory.is_some_and(|held| [Some(held.next), held.start, Some(held.odd), Some(held.even)].contains(&Some(at)));
        // The smallest of the blocks with this cell, and of two alike the formula: a range can take in formulas that
        // stand in it.
        let size = |Area(first, last): Area| u64::from(last.2 - first.2 + 1) * u64::from(last.3 - first.3 + 1);
        (0..self.blocks.len()).filter(|&index| contains(self.blocks[index].area, at) || part(&self.blocks[index])).min_by_key(|&index| (size(self.blocks[index].area), self.blocks[index].kind == Kind::Range))
            .or_else(|| self.clock.filter(|clock| clock.cells().any(|cell| cell == at)).and_then(|_| self.blocks.iter().position(|block| block.kind == Kind::Clock)))
    }

    pub fn name_of(&self, at: Key) -> Option<&str> {
        self.names.iter().find(|(_, held)| *held == at).map(|(name, _)| name.as_str())
    }

    pub fn cell_of(&self, name: &str) -> Option<Key> {
        self.names.iter().find(|(held, _)| held.eq_ignore_ascii_case(name)).map(|(_, at)| *at)
    }

    /// The formulas of this loop, each with the cell it takes the change from. `None` where the loop runs along filled
    /// formulas: there each round is about other cells.
    pub fn steps_of(&self, circle: &Loop) -> Option<Vec<(Key, Key)>> {
        // A range hands on what stands in it.
        let blocks: Vec<_> = circle.blocks.iter().map(|&at| &self.blocks[at]).filter(|block| block.kind != Kind::Range).collect();
        if blocks.is_empty() || blocks.iter().any(|block| !block.single() || block.kind == Kind::Clock) {
            return None;
        }
        Some((0..blocks.len()).map(|index| {
            let to = blocks[(index + 1) % blocks.len()];
            (to.memory.map_or(to.at(), |memory| memory.next), blocks[index].at())
        }).collect())
    }

    /// The cells whose values the picture shows or records.
    pub fn cells(&self) -> Vec<Key> {
        let mut cells: BTreeSet<_> = self.blocks.iter().filter(|block| block.single() && block.kind != Kind::Missing).map(Block::at).collect();
        cells.extend(self.blocks.iter().filter_map(|block| block.memory).flat_map(|memory| [Some(memory.next), memory.start]).flatten());
        cells.extend(self.clock.iter().flat_map(Clock::cells));
        cells.into_iter().collect()
    }
}

/// Whether a change that goes round these formulas comes back in its own direction (`true`) or the other way.
pub(super) fn feeds_itself(answers: &[Response]) -> Option<bool> {
    answers.iter().try_fold(true, |up, answer| match answer {
        Response::Rises => Some(up),
        Response::Falls => Some(!up),
        Response::Stays | Response::Unknown => None,
    })
}

/// The blocks of a picture. `entries` holds what each single cell of the model holds, and `missing` the
/// names that formulas read and the workbook doesn't have, with the items that read them.
pub(super) fn picture(model: &Model, entries: &BTreeMap<Key, String>, missing: &[(String, Vec<usize>)], sheet: &dyn Fn(&str) -> Option<Sheet>) -> Picture {
    let single = |index: usize| {
        let area = model.items[index].area;
        (area.0 == area.1).then_some(area.0)
    };
    let names = |name: &str| (0..model.items.len()).find(|&index| {
        model.items[index].name.as_ref().is_some_and(|held| held.eq_ignore_ascii_case(name))
    }).and_then(single);
    let words = Words { names: &names, sheet };
    let formulas = || (0..model.items.len()).filter(|&index| model.items[index].role == Role::Formula)
        .filter_map(|index| Some((single(index)?, entries.get(&single(index)?)?.as_str())));

    let mut clock = formulas().find_map(|(at, formula)| time::clock(at, formula, &words));
    if let Some(clock) = &mut clock
        && let Some((at, step)) = formulas().find_map(|(at, formula)| Some((at, time::clock_time(at, formula, clock, &words)?)))
    {
        (clock.time, clock.step) = (Some(at), Some(step));
    }
    let mut memories = BTreeMap::new();
    if let Some(clock) = &clock {
        for (at, formula) in formulas() {
            if let Some(memory) = time::memory(at, formula, clock.tick, &words, &|at| entries.get(&at).cloned()) {
                memories.insert(at, memory);
            }
        }
    }

    // Which part of which block each item is.
    #[derive(Clone, Copy, PartialEq)]
    enum Part { Own, Next, Start, Register, Stop, Tick }
    let mut blocks = Vec::<Block>::new();
    let mut places: Vec<Option<(usize, Part)>> = vec![None; model.items.len()];
    let find = |at: Key| (0..model.items.len()).find(|&index| single(index) == Some(at));
    if let Some(clock) = &clock {
        let shown = clock.time.unwrap_or(clock.tick);
        for at in clock.cells() {
            let part = if Some(at) == clock.stop { Part::Stop } else if Some(at) == clock.time { Part::Own } else { Part::Tick };
            if let Some(index) = find(at) {
                places[index] = Some((0, part));
            }
        }
        let name = find(shown).and_then(|index| model.items[index].name.clone());
        blocks.push(Block { name, entry: entries.get(&clock.tick).cloned().unwrap_or_default(), ..Block::new(Kind::Clock, Area(shown, shown)) });
    }
    for (at, memory) in &memories {
        let place = blocks.len();
        let name = find(*at).and_then(|index| model.items[index].name.clone());
        for (at, part) in [(Some(*at), Part::Own), (Some(memory.next), Part::Next), (memory.start, Part::Start), (Some(memory.odd), Part::Register), (Some(memory.even), Part::Register)] {
            if let Some(index) = at.and_then(find) {
                places[index] = Some((place, part));
            }
        }
        let next = entries.get(&memory.next).cloned().unwrap_or_default();
        let kind = if name.as_ref().is_some_and(|name| added(&next, name).is_some()) { Kind::Stock } else { Kind::Memory };
        blocks.push(Block { name, entry: next, memory: Some(*memory), ..Block::new(kind, Area(*at, *at)) });
    }
    for (index, item) in model.items.iter().enumerate() {
        if places[index].is_some() {
            continue;
        }
        places[index] = Some((blocks.len(), Part::Own));
        let kind = match item.role {
            Role::Input if single(index).is_some() => Kind::Value,
            Role::Input => Kind::Range,
            Role::Formula => Kind::Formula,
            Role::Run => Kind::Run,
            Role::Table => Kind::Table,
            Role::Sheet => Kind::Sheet,
            Role::Region => Kind::Region,
        };
        let shows = single(index).or((kind == Kind::Run).then_some(item.area.0));
        blocks.push(Block {
            name: item.name.clone(),
            entry: shows.and_then(|at| entries.get(&at)).cloned().unwrap_or_default(),
            note: item.note.clone(),
            fails: item.fails,
            step: item.step,
            ..Block::new(kind, item.area)
        });
    }

    let mut wires = BTreeMap::<(usize, usize, Into), (bool, Option<Step>)>::new();
    for link in &model.links {
        let (Some((from, source)), Some((to, reader))) = (places[link.source], places[link.reader]) else { continue };
        let into = match reader {
            Part::Own => Into::Formula,
            Part::Next => Into::Next,
            Part::Start => Into::Start,
            Part::Stop => Into::Stop,
            Part::Register | Part::Tick => continue,
        };
        // A memory always follows the clock, and its own parts read each other: its shape says so.
        let own = blocks[to].memory.is_some() && (from == to || into == Into::Formula || source == Part::Tick);
        let within_clock = blocks[to].kind == Kind::Clock && from == to;
        if own || within_clock {
            continue;
        }
        wires.entry((from, to, into)).and_modify(|(held, _)| *held &= link.dynamic).or_insert((link.dynamic, link.step));
    }
    for (name, readers) in missing {
        let from = blocks.len();
        let nowhere = Key(u32::MAX, from as u32, 1, 1);
        blocks.push(Block { name: Some(name.clone()), ..Block::new(Kind::Missing, Area(nowhere, nowhere)) });
        for &reader in readers {
            if let Some((to, part)) = places[reader] {
                wires.insert((from, to, if part == Part::Next { Into::Next } else { Into::Formula }), (true, None));
            }
        }
    }
    let wires: Vec<_> = wires.into_iter().map(|((from, to, into), (dynamic, step))| Wire { from, to, into, dynamic, step }).collect();
    let loops = loops(&blocks, &wires);
    let names = (0..model.items.len()).filter_map(|index| Some((model.items[index].name.clone()?, single(index)?))).collect();
    Picture { level: model.level, blocks, wires, loops, clock, names, notes: model.notes.clone() }
}

/// What a memory adds to itself with each tick, when its formula is its own name and then a sum: `=Level+In-Out`.
pub(super) fn added(formula: &str, name: &str) -> Option<String> {
    let text = formula.trim().strip_prefix('=')?.trim_start();
    let head = text.get(..name.len())?;
    let rest = text[name.len()..].trim_start();
    if !head.eq_ignore_ascii_case(name) || !rest.starts_with(['+', '-']) {
        return None;
    }
    // `=Level+In>5` compares, and adds nothing.
    let mut depth = 0;
    for c in rest.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            '<' | '>' | '=' | '&' if depth == 0 => return None,
            _ => {}
        }
    }
    Some(rest.to_owned())
}

/// The circles of the wires, each once: those within one calculation first, and then the shortest.
fn loops(blocks: &[Block], wires: &[Wire]) -> Vec<Loop> {
    // A worksheet, a part of one or a table that reads another and is read by it says nothing of its cells.
    let closed = |at: usize| blocks[at].kind.opens();
    let mut readers = vec![Vec::new(); blocks.len()];
    for wire in wires.iter().filter(|wire| !closed(wire.from) && !closed(wire.to)) {
        readers[wire.from].push(wire);
    }
    let round = |path: &[(usize, Option<&Wire>, usize)], last: &Wire| {
        let passed: Vec<&Wire> = path.iter().filter_map(|(_, wire, _)| *wire).chain([last]).collect();
        let steps: BTreeSet<Step> = passed.iter().filter_map(|wire| wire.step).collect();
        if passed.iter().any(|wire| wire.into == Into::Next) {
            Round::Tick
        } else if steps.len() == 1 && path.iter().all(|&(at, ..)| blocks[at].kind == Kind::Run) {
            Round::Row
        } else {
            Round::Calculation
        }
    };
    let mut found = Vec::<Loop>::new();
    let mut steps = 0;
    // Each circle is found from the first of its blocks, passing only later ones.
    for first in 0..blocks.len() {
        let mut path: Vec<(usize, Option<&Wire>, usize)> = vec![(first, None, 0)];
        while let Some((at, _, next)) = path.last_mut() {
            steps += 1;
            if steps > LOOP_STEPS {
                break;
            }
            let Some(&wire) = readers[*at].get(*next) else {
                path.pop();
                continue;
            };
            *next += 1;
            if wire.to == first {
                let round = round(&path, wire);
                let blocks: Vec<_> = path.iter().map(|(at, ..)| *at).collect();
                match found.iter_mut().find(|held| held.blocks == blocks) {
                    // The same blocks can be joined twice; the circle within one calculation is the one to name.
                    Some(held) => held.round = held.round.min(round),
                    None => found.push(Loop { blocks, round }),
                }
            } else if wire.to > first && !path.iter().any(|(at, ..)| *at == wire.to) {
                path.push((wire.to, Some(wire), 0));
            }
        }
    }
    found.sort_by_key(|held| (held.round, held.blocks.len(), held.blocks.clone()));
    found.truncate(MAX_LOOPS);
    found
}

/// Names a formula reads that the model has no cell for, when the cell shows that it misses one.
pub(super) fn missing(model: &Model, entries: &BTreeMap<Key, String>, fails: &dyn Fn(Key) -> bool, hidden: &dyn Fn(&str) -> bool) -> Vec<(String, Vec<usize>)> {
    let mut missing = Vec::<(String, Vec<usize>)>::new();
    for (reader, item) in model.items.iter().enumerate() {
        let Some(entry) = entries.get(&item.area.0).filter(|_| item.role == Role::Formula && fails(item.area.0)) else { continue };
        for name in names_read(entry) {
            if hidden(&name) || model.items.iter().any(|item| item.name.as_ref().is_some_and(|held| held.eq_ignore_ascii_case(&name))) {
                continue;
            }
            match missing.iter_mut().find(|(held, _)| held.eq_ignore_ascii_case(&name)) {
                Some((_, readers)) => readers.push(reader),
                None => missing.push((name, vec![reader])),
            }
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Item, Link};

    fn at(row: u32) -> Key {
        Key(0, 0, row, 2)
    }

    /// Named cells in rows, and which rows read which.
    fn small(cells: &[(&str, &str)], reads: &[(&str, &str)]) -> Picture {
        let items: Vec<_> = (1..).zip(cells).map(|(row, (name, entry))| {
            Item::new(Area(at(row), at(row)), if entry.starts_with('=') { Role::Formula } else { Role::Input }).named(*name)
        }).collect();
        let place = |name: &str| cells.iter().position(|(held, _)| *held == name).unwrap();
        let mut links: Vec<_> = reads.iter().map(|(reader, source)| Link { source: place(source), reader: place(reader), dynamic: false, step: None }).collect();
        links.sort_unstable();
        let entries = (1..).zip(cells).map(|(row, (_, entry))| (at(row), (*entry).to_owned())).collect();
        let model = Model { rows: vec![0; items.len()], items, links, ..Model::default() };
        picture(&model, &entries, &[], &|_| None)
    }

    fn tank(next: &str) -> Picture {
        small(
            &[
                ("T.Tick", "=RTD(\"DnaCalc.Clock\",,\"m\",\"tick\",T.Rate,AND(T.Running,NOT(T.Stop)))"),
                ("T.Rate", "1"), ("T.Running", "FALSE"), ("T.Stop", "=Level>9"), ("Time", "=T.Tick*T.Step"), ("T.Step", "1"),
                ("Level", "=IF(T.Tick=0,Level.Start,IF(ISODD(T.Tick),Level.Even,Level.Odd))"), ("Level.Start", "5"), ("Level.Next", next),
                ("Level.Odd", "=IF(ISODD(T.Tick),Level.Next,Level.Odd)"), ("Level.Even", "=IF(ISODD(T.Tick),Level.Even,Level.Next)"),
                ("Drain", "=Level/10"),
            ],
            &[
                ("T.Tick", "T.Rate"), ("T.Tick", "T.Running"), ("T.Tick", "T.Stop"), ("T.Stop", "Level"), ("Time", "T.Tick"), ("Time", "T.Step"),
                ("Level", "T.Tick"), ("Level", "Level.Start"), ("Level", "Level.Odd"), ("Level", "Level.Even"),
                ("Level.Odd", "T.Tick"), ("Level.Odd", "Level.Next"), ("Level.Odd", "Level.Odd"),
                ("Level.Even", "T.Tick"), ("Level.Even", "Level.Next"), ("Level.Even", "Level.Even"),
                ("Level.Next", "Level"), ("Level.Next", "Drain"), ("Level.Next", "T.Step"), ("Drain", "Level"),
            ],
        )
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_clock_and_a_memory_are_one_block_each_and_their_loop_passes_time() {
        let picture = tank("=Level-T.Step*Drain");
        let shown: Vec<_> = picture.blocks.iter().map(|block| (block.kind, block.name.as_deref().unwrap())).collect();
        assert_eq!(shown, [(Kind::Clock, "Time"), (Kind::Stock, "Level"), (Kind::Formula, "Drain")]);
        let wires: Vec<_> = picture.wires.iter().map(|wire| (wire.from, wire.to, wire.into)).collect();
        assert_eq!(wires, [(1, 0, Into::Stop), (1, 2, Into::Formula), (2, 1, Into::Next)]);
        assert_eq!(picture.loops, [Loop { blocks: vec![1, 2], round: Round::Tick }]);
        assert_eq!(picture.block_at(at(9)), Some(1), "a part of the memory leads to its block");
        assert_eq!(picture.steps_of(&picture.loops[0]), Some(vec![(at(12), at(7)), (at(9), at(12))]), "the drain reads the level, and the next level the drain");
        assert_eq!(feeds_itself(&[Response::Rises, Response::Falls]), Some(false), "what drains works against the level");
        assert_eq!(feeds_itself(&[Response::Falls, Response::Falls]), Some(true));
        assert_eq!(feeds_itself(&[Response::Rises, Response::Unknown]), None);
        assert_eq!(tank("=Drain").blocks[1].kind, Kind::Memory);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_circle_without_a_memory_is_within_one_calculation() {
        let picture = small(
            &[("Interest", "=Average*5%"), ("Average", "=(Open+Close)/2"), ("Close", "=Open+Interest"), ("Open", "100"), ("Self", "=Self+1")],
            &[("Interest", "Average"), ("Average", "Open"), ("Average", "Close"), ("Close", "Open"), ("Close", "Interest"), ("Self", "Self")],
        );
        assert_eq!(picture.loops, [
            Loop { blocks: vec![4], round: Round::Calculation },
            Loop { blocks: vec![0, 2, 1], round: Round::Calculation },
        ]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn filled_formulas_that_wait_for_the_row_before_are_no_circle() {
        let run = |column: u32| Item::new(Area(Key(0, 0, 3, column), Key(0, 0, 20, column)), Role::Run);
        let link = |source: usize, reader: usize, step: Option<Step>| Link { source, reader, dynamic: false, step };
        let drawn = |links: Vec<Link>, last: Item| {
            let model = Model { items: vec![run(2), last], links, ..Model::default() };
            picture(&model, &BTreeMap::new(), &[], &|_| None).loops
        };
        // Interest reads the balance of the row before, and the balance the interest of its own row.
        let rows = vec![link(0, 1, None), link(1, 0, Some(Step::Before))];
        assert_eq!(drawn(rows.clone(), run(3)), [Loop { blocks: vec![0, 1], round: Round::Row }]);
        assert_eq!(drawn(vec![link(0, 1, None), link(1, 0, None)], run(3)), [Loop { blocks: vec![0, 1], round: Round::Calculation }]);
        // Two worksheets or tables that read each other say nothing of their cells.
        assert_eq!(drawn(rows, Item::new(Area(at(3), at(9)), Role::Table)), []);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_stock_adds_to_its_own_name() {
        assert_eq!(added("=Level + In - Out", "level").as_deref(), Some("+ In - Out"));
        assert_eq!(added("=Level*2", "Level"), None);
        assert_eq!(added("=Levels+1", "Level"), None);
        assert_eq!(added("=Level+In>5", "Level"), None);
        assert_eq!(added("=Level", "Level"), None);
    }
}
