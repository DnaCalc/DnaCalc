//! What a page's outputs depend on, back to its inputs (dc-vaqcu): a walk over the dependencies the
//! engine already keeps. Nothing is calculated for it.

use crate::{State, dependencies, invalid, query, query::QueryWork};
use calc_host::portability::{FormulaHostNeed, FormulaReach, formula_reach};
use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{CallableProvider, HostState, Prerequisite};
use calc_skin::grid::Area;
use calc_skin::{
    Bound, CalculationNeed, CalculationNeedKind as Need, CalculationObstacle,
    CalculationObstacleKind as Obstacle, CalculationScope, Refusal, ScopePort, SourceRef,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Node {
    /// A formula, by the cell that holds it.
    Formula(CellKey),
    /// A range something reads.
    Area(GridArea),
    Input(usize),
}

/// One read. `placed` is one the formula's text names; the others were found by calculating.
#[derive(Clone, Copy)]
struct Read {
    to: usize,
    placed: bool,
}

pub(crate) fn scope(
    state: &State,
    inputs: &[Bound],
    outputs: &[Bound],
    meter: &mut QueryWork,
) -> Result<CalculationScope, Refusal> {
    let held = state.session();
    let mut walk = Walk {
        host: held.host(),
        meter,
        inputs: Vec::new(),
        ids: HashMap::new(),
        nodes: Vec::new(),
        reads: Vec::new(),
        fixed: BTreeSet::new(),
        empty: Vec::new(),
        unbound: BTreeSet::new(),
        tables: BTreeSet::new(),
        reaches: BTreeMap::new(),
    };
    let sources = |walk: &mut Walk, bounds: &[Bound]| {
        bounds.iter().map(|bound| {
            walk.meter.work(0, 1, 0)?;
            let source = query::bound_source(state, bound).ok();
            let areas = source.as_ref().and_then(|source| areas(state, source));
            Ok(areas.and_then(|areas| Some((source?, areas))))
        }).collect::<Result<Vec<_>, Refusal>>()
    };
    let inputs = sources(&mut walk, inputs)?;
    walk.inputs = inputs.iter()
        .map(|input| input.as_ref().map_or(Vec::new(), |(_, areas)| areas.clone()))
        .collect();
    let outputs = sources(&mut walk, outputs)?;
    let mut roots = Vec::new();
    for output in &outputs {
        let areas = output.iter().flat_map(|(_, areas)| areas);
        roots.push(areas.map(|area| walk.node(Node::Area(*area))).collect::<Result<Vec<_>, _>>()?);
    }
    let mut next = 0;
    while let Some(&node) = walk.nodes.get(next) {
        walk.reads[next] = walk.read(node)?;
        next += 1;
    }
    walk.meter.check()?;

    let fed = walk.fed(false);
    let chosen = walk.fed(true);
    let mut needs: BTreeMap<_, Vec<CellKey>> = BTreeMap::new();
    let macros = walk.host.model().definitions().macro_enabled();
    for (at, reaches) in std::mem::take(&mut walk.reaches) {
        for need in reaches.into_iter().flat_map(|reach| needed(reach, macros)) {
            needs.entry(need).or_default().push(at);
        }
    }
    let mut choosing = Vec::new();
    let mut formulas = 0;
    for (id, node) in walk.nodes.iter().enumerate() {
        let Node::Formula(at) = *node else { continue };
        formulas += 1;
        if chosen[id] && walk.host.chooses_references(at) {
            choosing.push(at);
        }
    }
    let mut obstacles: Vec<_> = walk.circles().into_iter()
        .map(|cells| CalculationObstacle { kind: Obstacle::Circle, cells: runs(cells) })
        .collect();
    obstacles.sort_by_key(|circle| circle.cells.first().map(|area| area.0));
    let others = [
        (Obstacle::ChosenByInput, choosing),
        (Obstacle::NotBound, walk.unbound.iter().copied().collect()),
        (Obstacle::WhatIfTable, walk.tables.iter().copied().collect()),
    ];
    obstacles.extend(others.into_iter().filter(|(_, cells)| !cells.is_empty())
        .map(|(kind, cells)| CalculationObstacle { kind, cells: runs(cells) }));

    let linked: Vec<bool> = (0..walk.inputs.len())
        .map(|input| walk.ids.contains_key(&Node::Input(input)))
        .collect();
    let port = |found: Option<(SourceRef, _)>, linked| ScopePort { source: found.map(|(source, _)| source), linked };
    Ok(CalculationScope {
        inputs: inputs.into_iter().zip(linked).map(|(input, linked)| port(input, linked)).collect(),
        outputs: outputs.into_iter().zip(roots)
            .map(|(output, roots)| port(output, roots.iter().any(|root| fed[*root])))
            .collect(),
        formulas,
        fixed: runs(walk.fixed),
        empty: walk.empty.into_iter().map(Area::of).collect(),
        needs: needs.into_iter()
            .map(|((kind, name, origin, available), cells)| {
                CalculationNeed { kind, name, origin, available, cells: runs(cells) }
            })
            .collect(),
        obstacles,
    })
}

/// The cells a bound source shows. `None` when it is not one of the workbook's cells or charts.
fn areas(state: &State, source: &SourceRef) -> Option<Vec<GridArea>> {
    let held = state.session();
    let host = held.host();
    match source {
        SourceRef::Object { sheet, name } => host.chart_reads(sheet.id(), name),
        SourceRef::Name { scope, name } => {
            let (area, spill) = host.stable_name_source(dependencies::lookup_name(host, scope, name).ok()?)?;
            let spilled = spill.then(|| host.spill_area(area.first())).flatten();
            Some(vec![spilled.unwrap_or(area)])
        }
        source => query::source_areas(state, source).ok(),
    }
}

struct Walk<'a> {
    host: &'a HostState,
    meter: &'a mut QueryWork,
    /// Each input's cells.
    inputs: Vec<Vec<GridArea>>,
    ids: HashMap<Node, usize>,
    nodes: Vec<Node>,
    /// What each node reads, by its place in `nodes`.
    reads: Vec<Vec<Read>>,
    fixed: BTreeSet<CellKey>,
    empty: Vec<GridArea>,
    unbound: BTreeSet<CellKey>,
    tables: BTreeSet<CellKey>,
    /// What each formula asks of anything but cells.
    reaches: BTreeMap<CellKey, Vec<FormulaReach>>,
}

impl Walk<'_> {
    fn node(&mut self, node: Node) -> Result<usize, Refusal> {
        if let Some(id) = self.ids.get(&node) {
            return Ok(*id);
        }
        self.meter.work(0, 1, 0)?;
        let id = self.nodes.len();
        self.ids.insert(node, id);
        self.nodes.push(node);
        self.reads.push(Vec::new());
        Ok(id)
    }

    fn is_input(&self, at: CellKey) -> bool {
        self.inputs.iter().flatten().any(|area| area.contains(at))
    }

    fn read(&mut self, node: Node) -> Result<Vec<Read>, Refusal> {
        let mut reads = Vec::new();
        match node {
            Node::Input(_) => {}
            Node::Formula(at) => self.formula(at, &mut reads)?,
            Node::Area(area) => self.area(area, &mut reads)?,
        }
        self.meter.work(0, 0, reads.len() as u64)?;
        Ok(reads)
    }

    fn formula(&mut self, at: CellKey, reads: &mut Vec<Read>) -> Result<(), Refusal> {
        let host = self.host;
        if let Some(table) = host.model().definitions().data_table_containing(at) {
            self.tables.insert(at);
            let (formula, inputs) = table.what_if(at).expect("the table holds the cell");
            let inputs = inputs.into_iter().flat_map(|(input, value)| [input, value]);
            for cell in std::iter::once(formula).chain(inputs) {
                reads.push(Read { to: self.node(Node::Area(GridArea::cell(cell)))?, placed: true });
            }
            return Ok(());
        }
        self.meter.work(1, 0, 0)?;
        let reaches = formula_reach(host, at);
        if reaches.iter().any(|reach| matches!(reach, FormulaReach::Function { provider: None, .. })) {
            for area in host.written_areas(at) {
                reads.push(Read { to: self.node(Node::Area(area))?, placed: true });
            }
        }
        self.reaches.insert(at, reaches);
        let Some((placed, dynamic)) = host.dependency_inputs(at) else {
            self.unbound.insert(at);
            return Ok(());
        };
        let asked = host.place_only_inputs(at);
        let placed = placed.iter().map(|read| (read, true));
        for (read, placed) in placed.chain(dynamic.iter().map(|read| (read, false))) {
            let areas = match *read {
                // The formula's own reads hold what the names it uses refer to.
                Prerequisite::Name(_) => Vec::new(),
                Prerequisite::Cell(at) => vec![GridArea::cell(at)],
                Prerequisite::Area(area) => vec![area],
                Prerequisite::AxisValue(axis) => vec![axis.area()],
                Prerequisite::SheetSpan(span) => span.sheets(host.model()).into_iter().flatten()
                    .map(|sheet| dependencies::on_sheet(span.target(), sheet.id()))
                    .collect(),
            };
            for area in areas.into_iter().filter(|area| !placed || !asked.contains(area)) {
                reads.push(Read { to: self.node(Node::Area(area))?, placed });
            }
        }
        Ok(())
    }

    fn area(&mut self, area: GridArea, reads: &mut Vec<Read>) -> Result<(), Refusal> {
        let host = self.host;
        let mut found = Vec::new();
        for (input, cells) in self.inputs.iter().enumerate() {
            if cells.iter().any(|cells| cells.intersection(area).is_some()) {
                found.push(Node::Input(input));
            }
        }
        let mut held = !found.is_empty();
        let definitions = host.model().definitions();
        let tables: Vec<_> = definitions.data_tables().iter()
            .filter_map(|table| table.area().intersection(area))
            .collect();
        for table in &tables {
            self.meter.work(table.cell_count(), 0, 0)?;
            for row in table.first().row()..=table.last().row() {
                for column in table.first().column()..=table.last().column() {
                    found.push(Node::Formula(CellKey::new(table.sheet(), row, column).expect("inside the table")));
                }
            }
        }
        let producers: BTreeSet<_> = host.dependency_producers(area).collect();
        found.extend(producers.iter().map(|at| Node::Formula(*at)));
        for (at, input) in host.model().cells(area).into_iter().flatten() {
            self.meter.work(1, 0, 0)?;
            held = true;
            if matches!(input, calc_doc_model::CellInput::Formula(_)) {
                found.push(Node::Formula(at));
            } else if !self.is_input(at) && !tables.iter().any(|table| table.contains(at)) {
                self.fixed.insert(at);
            }
        }
        for node in found {
            if matches!(node, Node::Formula(at) if self.is_input(at)) {
                continue;
            }
            held = true;
            reads.push(Read { to: self.node(node)?, placed: true });
        }
        if !held {
            self.empty.push(area);
        }
        Ok(())
    }

    /// Which nodes depend on an input; with `placed`, by what the formula itself names, so that a
    /// range found only by calculating does not count.
    fn fed(&self, placed: bool) -> Vec<bool> {
        let mut readers = vec![Vec::new(); self.nodes.len()];
        for (from, reads) in self.reads.iter().enumerate() {
            for read in reads.iter().filter(|read| read.placed || !placed) {
                readers[read.to].push(from);
            }
        }
        let mut fed = vec![false; self.nodes.len()];
        let mut pending: Vec<_> = (0..self.nodes.len())
            .filter(|id| matches!(self.nodes[*id], Node::Input(_)))
            .collect();
        while let Some(id) = pending.pop() {
            if !std::mem::replace(&mut fed[id], true) {
                pending.extend(&readers[id]);
            }
        }
        fed
    }

    /// The formulas of each circle: the strongly connected parts of the graph (Tarjan, without
    /// recursion, since a chain of formulas can be as long as a column).
    fn circles(&self) -> Vec<Vec<CellKey>> {
        const NEW: usize = usize::MAX;
        let mut order = vec![NEW; self.nodes.len()];
        let mut low = vec![0; self.nodes.len()];
        let mut open = vec![false; self.nodes.len()];
        let (mut count, mut stack, mut circles) = (0, Vec::new(), Vec::new());
        for root in 0..self.nodes.len() {
            if order[root] != NEW {
                continue;
            }
            let mut path = vec![(root, 0)];
            while let Some((node, next)) = path.last_mut() {
                let node = *node;
                if *next == 0 {
                    (order[node], low[node]) = (count, count);
                    count += 1;
                    stack.push(node);
                    open[node] = true;
                }
                if let Some(read) = self.reads[node].get(*next) {
                    *next += 1;
                    if order[read.to] == NEW {
                        path.push((read.to, 0));
                    } else if open[read.to] {
                        low[node] = low[node].min(order[read.to]);
                    }
                    continue;
                }
                path.pop();
                if let Some((reader, _)) = path.last() {
                    low[*reader] = low[*reader].min(low[node]);
                }
                if low[node] == order[node] {
                    let part = stack.split_off(stack.iter().rposition(|held| *held == node).expect("still open"));
                    for member in &part {
                        open[*member] = false;
                    }
                    // Every circle passes through a formula and a range it reads.
                    if part.len() > 1 {
                        circles.push(part.into_iter().filter_map(|id| match self.nodes[id] {
                            Node::Formula(at) => Some(at),
                            _ => None,
                        }).collect());
                    }
                }
            }
        }
        circles
    }
}

/// What the host has to provide for one thing a formula asks for.
fn needed(reach: FormulaReach, macros: bool) -> Vec<(Need, String, Option<String>, bool)> {
    match reach {
        FormulaReach::Workbook(name) => vec![(Need::OtherWorkbook, name, None, true)],
        FormulaReach::Function { name, provider, origin } => {
            let bare = name.get(..5).filter(|start| start.eq_ignore_ascii_case("_xll."));
            let kind = match provider {
                Some(CallableProvider::Vba) => Need::MacroFunction,
                Some(_) => Need::AddIn,
                None if bare.is_some() => Need::AddIn,
                None if macros && origin.is_none() => Need::MacroFunction,
                None => Need::UnknownFunction,
            };
            vec![(kind, name[bare.map_or(0, str::len)..].to_uppercase(), origin, provider.is_some())]
        }
        FormulaReach::Feature { label, needs } => {
            let kinds: BTreeSet<_> = needs.into_iter().filter_map(|need| Some(match need {
                FormulaHostNeed::Clock if label.starts_with("RAND") => Need::RandomNumbers,
                FormulaHostNeed::Clock => Need::Clock,
                FormulaHostNeed::OsCom | FormulaHostNeed::Dde => Need::LiveData,
                FormulaHostNeed::Network => Need::Network,
                FormulaHostNeed::FileTree => Need::Files,
                FormulaHostNeed::WindowsPath | FormulaHostNeed::Identity => Need::Computer,
                FormulaHostNeed::NativeCode => Need::NativeCode,
                FormulaHostNeed::DataConnection => Need::DataConnection,
                FormulaHostNeed::ExternalService => Need::OnlineService,
                // A link is opened by a person, not by the calculation.
                FormulaHostNeed::OpenExternal => return None,
            })).collect();
            // A file is read by its path, which is not a need of its own.
            let file = kinds.contains(&Need::Files);
            kinds.into_iter()
                .filter(|kind| !(file && *kind == Need::Computer))
                .map(|kind| (kind, label.clone(), None, true))
                .collect()
        }
    }
}

/// The cells as few rectangles: runs down a column, joined with equal runs in the next column.
fn runs(cells: impl IntoIterator<Item = CellKey>) -> Vec<Area> {
    let mut cells: Vec<_> = cells.into_iter()
        .map(|at| (at.sheet(), at.column(), at.row()))
        .collect();
    cells.sort_unstable();
    cells.dedup();
    let mut columns: Vec<(SheetId, u32, u32, u32)> = Vec::new();
    for (sheet, column, row) in cells {
        match columns.last_mut() {
            Some(run) if (run.0, run.1, run.3 + 1) == (sheet, column, row) => run.3 = row,
            _ => columns.push((sheet, column, row, row)),
        }
    }
    let mut open: HashMap<(SheetId, u32, u32), usize> = HashMap::new();
    let mut areas: Vec<(SheetId, u32, u32, u32, u32)> = Vec::new();
    for (sheet, column, first, last) in columns {
        match open.get(&(sheet, first, last)) {
            Some(&index) if areas[index].4 + 1 == column => areas[index].4 = column,
            _ => {
                open.insert((sheet, first, last), areas.len());
                areas.push((sheet, first, last, column, column));
            }
        }
    }
    let corner = |sheet, row, column| CellKey::new(sheet, row, column).expect("a cell that was given");
    let mut areas: Vec<_> = areas.into_iter()
        .map(|(sheet, top, bottom, left, right)| {
            Area::of(GridArea::new(corner(sheet, top, left), corner(sheet, bottom, right)).expect("one sheet"))
        })
        .collect();
    areas.sort_unstable_by_key(|area| area.0);
    areas
}
