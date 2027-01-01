use crate::{
    State, batch::source_area, invalid, inventory::name_scope, query::QueryWork,
    query::source_areas,
};
use calc_host::value::{CellKey, GridArea, NameId};
use calc_host::{HostState, Prerequisite};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    Dependencies, DependencyAtlas, DependencyAtlasLink, DependencyAtlasSheet, DependencyDirection,
    DependencyEdge, DependencyGrouping, DependencyKind, DependencyReference, DependencySheetGroup,
    DependencyTarget, NameScope, Refusal, SourceRef,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Node {
    Area(GridArea),
    Name(NameId),
    Span(calc_host::SheetSpan),
}

pub(crate) fn deps(
    state: &State,
    of: &SourceRef,
    dir: DependencyDirection,
    depth: u16,
    group: DependencyGrouping,
    meter: &mut QueryWork,
) -> Result<Dependencies, Refusal> {
    let held = state.session(); let host = held.host();
    let roots = match of {
        SourceRef::Name { scope, name } => {
            vec![Node::Name(lookup_name(host, scope, name)?)]
        }
        scope => source_areas(state, scope)?
            .into_iter()
            .map(Node::Area)
            .collect(),
    };
    let mut graph = Graph {
        host,
        meter,
        output: Dependencies::default(),
        ids: HashMap::new(),
        queue: VecDeque::new(),
        edges: BTreeSet::new(),
    };
    for root in roots {
        if !graph.ids.contains_key(&root) {
            let id = graph.add(root, depth)?;
            graph.output.roots.push(id);
        }
    }
    while let Some((subject, id, left)) = graph.queue.pop_front() {
        graph.meter.work(0, 0, 0)?;
        if left == 0 || left < graph.ids[&subject].1 {
            continue;
        }
        match dir {
            DependencyDirection::Precedents => graph.precedents(subject, id, left - 1)?,
            DependencyDirection::Dependents => graph.dependents(subject, id, left - 1)?,
        }
    }
    graph.output.unbound.sort_unstable();
    graph.output.unbound.dedup();
    if group == DependencyGrouping::Sheet {
        let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (id, target) in graph.output.nodes.iter().enumerate() {
            if let Some(sheet) = sheet_of(target) {
                groups.entry(sheet).or_default().push(id);
            }
        }
        graph.output.sheets = groups
            .into_iter()
            .map(|(sheet, members)| DependencySheetGroup { sheet, members })
            .collect();
    }
    Ok(graph.output)
}

pub(crate) fn atlas(host: &HostState, meter: &mut QueryWork) -> Result<DependencyAtlas, Refusal> {
    let mut output = DependencyAtlas::default();
    let mut links = BTreeMap::new();
    let mut names = BTreeMap::new();
    for sheet in host.sheets() {
        meter.work(0, 1, 0)?;
        let consumer = Sheet::of(sheet.id());
        let mut summary = DependencyAtlasSheet {
            sheet: consumer, formulas: 0, unbound: 0, local_references: 0, unattributed_names: 0,
        };
        for (at, input) in host.model().sheet_cells(sheet.id()).into_iter().flatten() {
            meter.work(1, 0, 0)?;
            if !matches!(input, calc_doc_model::CellInput::Formula(_)) {
                continue;
            }
            summary.formulas += 1;
            let Some((placed, dynamic)) = host.dependency_inputs(at) else {
                summary.unbound += 1;
                continue;
            };
            let mut read_sheets = BTreeSet::new();
            for (is_dynamic, reads) in [(false, placed), (true, dynamic)] {
                for prerequisite in reads {
                    let mut observe = |precedent: Sheet| {
                        meter.work(0, 0, 1)?;
                        output.total_references += 1;
                        if precedent == consumer {
                            output.local_references += 1;
                            summary.local_references += 1;
                            return Ok::<(), Refusal>(());
                        }
                        let entry = links.entry((consumer, precedent)).or_insert(DependencyAtlasLink {
                            consumer, precedent, readers: 0, placed: 0, dynamic: 0,
                        });
                        if read_sheets.insert(precedent) {
                            entry.readers += 1;
                        }
                        if is_dynamic { entry.dynamic += 1; } else { entry.placed += 1; }
                        Ok(())
                    };
                    match *prerequisite {
                        Prerequisite::Cell(cell) => observe(Sheet::of(cell.sheet()))?,
                        Prerequisite::Area(area) => observe(Sheet::of(area.sheet()))?,
                        Prerequisite::AxisValue(axis) => observe(Sheet::of(axis.area().sheet()))?,
                        Prerequisite::SheetSpan(span) => {
                            for sheet in span.sheets(host.model()).into_iter().flatten() {
                                observe(Sheet::of(sheet.id()))?;
                            }
                        }
                        Prerequisite::Name(name) => {
                            let sheet = names.entry(name).or_insert_with(|| {
                                host.stable_name_source(name).map(|(area, _)| Sheet::of(area.sheet()))
                            });
                            if let Some(sheet) = *sheet {
                                observe(sheet)?;
                            } else {
                                output.unattributed_names += 1;
                                output.total_references += 1;
                                summary.unattributed_names += 1;
                                meter.work(0, 0, 1)?;
                            }
                        }
                    }
                }
            }
        }
        output.sheets.push(summary);
    }
    output.links = links.into_values().collect();
    Ok(output)
}

struct Graph<'a> {
    host: &'a HostState,
    meter: &'a mut QueryWork,
    output: Dependencies,
    ids: HashMap<Node, (usize, u16)>,
    queue: VecDeque<(Node, usize, u16)>,
    edges: BTreeSet<DependencyEdge>,
}

impl Graph<'_> {
    fn add(&mut self, node: Node, left: u16) -> Result<usize, Refusal> {
        if let Some((id, expanded)) = self.ids.get_mut(&node) {
            if left > *expanded {
                *expanded = left;
                self.queue.push_back((node, *id, left));
            }
            return Ok(*id);
        }
        self.meter.work(0, 1, 0)?;
        let target = match node {
            Node::Area(area) => DependencyTarget::Source(source_area(area)),
            Node::Name(id) => {
                let definition = self
                    .host
                    .name_node(id)
                    .ok_or_else(|| invalid("The defined name is unavailable"))?
                    .definition();
                DependencyTarget::Source(SourceRef::Name {
                    scope: name_scope(definition.scope),
                    name: definition.name.clone(),
                })
            }
            Node::Span(span) => DependencyTarget::SheetSpan {
                area: Area::of(span.target()),
                last: Sheet::of(span.last()),
            },
        };
        let id = self.output.nodes.len();
        self.output.nodes.push(target);
        self.ids.insert(node, (id, left));
        self.queue.push_back((node, id, left));
        Ok(id)
    }

    fn connect(
        &mut self,
        from: usize,
        target: Node,
        kind: DependencyKind,
        left: u16,
    ) -> Result<Option<DependencyEdge>, Refusal> {
        let to = self.add(target, left)?;
        let edge = DependencyEdge { from, to, kind };
        if self.edges.insert(edge) {
            self.meter.work(0, 0, 1)?;
            self.output.edges.push(edge);
            return Ok(Some(edge));
        }
        Ok(None)
    }

    fn reference(
        &mut self,
        edge: DependencyEdge,
        spelling: calc_host::DependencySpelling,
        extent: Option<GridArea>,
    ) -> Result<(), Refusal> {
        let source = if spelling.spill {
            SourceRef::Spill {
                anchor: Key::of(spelling.area.first()),
            }
        } else {
            source_area(spelling.area)
        };
        self.meter.work(0, 0, 1)?;
        self.output.references.push(DependencyReference {
            edge,
            spelling: spelling.spelling,
            source,
            published_extent: extent.map(Area::of),
        });
        Ok(())
    }

    fn precedents(&mut self, subject: Node, id: usize, left: u16) -> Result<(), Refusal> {
        match subject {
            Node::Area(area) if area.cell_count() == 1 => {
                let at = area.first();
                self.meter.work(1, 0, 0)?;
                let Some((placed, dynamic)) = self.host.dependency_inputs(at) else {
                    if self.host.holds_formula(at) {
                        self.output.unbound.push(Key::of(at));
                    }
                    // A cell that another cell's formula fills reads what that formula reads.
                    for first in self.host.spills_outside(area) {
                        self.connect(id, Node::Area(GridArea::cell(first)), DependencyKind::Member, left + 1)?;
                    }
                    return Ok(());
                };
                let own_spill = self.host.spill_area(at).or_else(|| self.host.blocked_spill_area(at));
                let mut spellings: HashMap<GridArea, Vec<_>> = HashMap::new();
                for spelling in self.host.dependency_spellings(at) {
                    self.meter.work(0, 0, 0)?;
                    spellings.entry(spelling.area).or_default().push(spelling);
                }
                for (prerequisite, kind) in placed
                    .iter()
                    .map(|p| (p, DependencyKind::Placed))
                    .chain(dynamic.iter().map(|p| (p, DependencyKind::Dynamic)))
                {
                    // A spill watches the cells it fills or wants, but it does not read them.
                    let watched = match *prerequisite {
                        Prerequisite::Cell(cell) => Some(GridArea::cell(cell)),
                        Prerequisite::Area(area) => Some(area),
                        _ => None,
                    };
                    if kind == DependencyKind::Dynamic
                        && own_spill.is_some_and(|own| watched.is_some_and(|area| own.intersection(area) == Some(area)))
                    {
                        continue;
                    }
                    let (related, kind) = match *prerequisite {
                        Prerequisite::Cell(at) => (Node::Area(GridArea::cell(at)), kind),
                        Prerequisite::Area(area) => (Node::Area(area), kind),
                        Prerequisite::AxisValue(axis) => (Node::Area(axis.area()), kind),
                        Prerequisite::SheetSpan(span) => (Node::Span(span), kind),
                        Prerequisite::Name(name) => (Node::Name(name), DependencyKind::Name),
                    };
                    if let Some(edge) = self.connect(id, related, kind, left)?
                        && let (DependencyKind::Placed, Node::Area(area)) = (kind, related)
                    {
                        for spelling in spellings.remove(&area).into_iter().flatten() {
                            let extent = spelling
                                .spill
                                .then(|| self.host.spill_area(area.first()))
                                .flatten();
                            self.reference(edge, spelling, extent)?;
                        }
                    }
                }
            }
            Node::Area(area) => {
                for at in self.host.dependency_anchors(area).chain(self.host.spills_outside(area)) {
                    self.connect(
                        id,
                        Node::Area(GridArea::cell(at)),
                        DependencyKind::Member,
                        left + 1,
                    )?;
                }
            }
            Node::Span(span) => {
                for sheet in span.sheets(self.host.model()).into_iter().flatten() {
                    let area = on_sheet(span.target(), sheet.id());
                    self.connect(id, Node::Area(area), DependencyKind::Member, left + 1)?;
                }
            }
            Node::Name(name) => {
                for child in self.host.dependency_name_children(name) {
                    self.connect(id, Node::Name(child), DependencyKind::Name, left)?;
                }
            }
        }
        Ok(())
    }

    fn dependents(&mut self, subject: Node, id: usize, left: u16) -> Result<(), Refusal> {
        match subject {
            Node::Area(area) => {
                // What reads a cell that a formula fills depends on the formula.
                let filled = if area.cell_count() == 1 { self.host.spill_area(area.first()) } else { None };
                let area = filled.unwrap_or(area);
                for at in self.host.dependency_readers(area) {
                    self.meter.work(0, 0, 0)?;
                    let Some(edge) = self.connect(
                        id,
                        Node::Area(GridArea::cell(at)),
                        DependencyKind::Reader,
                        left,
                    )?
                    else {
                        continue;
                    };
                    for spelling in self.host.dependency_spellings(at) {
                        self.meter.work(0, 0, 0)?;
                        let extent = spelling
                            .spill
                            .then(|| self.host.spill_area(spelling.area.first()))
                            .flatten();
                        if extent.unwrap_or(spelling.area).intersection(area).is_some() {
                            self.reference(edge, spelling, extent)?;
                        }
                    }
                }
            }
            Node::Name(name) => {
                for at in self.host.dependency_name_readers(name) {
                    self.connect(
                        id,
                        Node::Area(GridArea::cell(at)),
                        DependencyKind::Reader,
                        left,
                    )?;
                }
            }
            Node::Span(_) => {
                unreachable!("the reverse graph starts from worksheet areas and names")
            }
        }
        Ok(())
    }
}

pub(crate) fn lookup_name(host: &HostState, scope: &NameScope, name: &str) -> Result<NameId, Refusal> {
    let scope = match scope {
        NameScope::Workbook => calc_host::NameScope::Workbook,
        NameScope::Sheet(sheet) => calc_host::NameScope::Sheet(sheet.id()),
    };
    host.model()
        .definitions()
        .name_table()
        .lookup(scope, name)
        .map(|node| node.id())
        .ok_or_else(|| invalid("The defined name is unavailable"))
}

pub(crate) fn on_sheet(area: GridArea, sheet: calc_host::value::SheetId) -> GridArea {
    let first = area.first();
    let last = area.last();
    GridArea::new(
        CellKey::new(sheet, first.row(), first.column()).unwrap(),
        CellKey::new(sheet, last.row(), last.column()).unwrap(),
    )
    .unwrap()
}

fn sheet_of(target: &DependencyTarget) -> Option<Sheet> {
    match target {
        DependencyTarget::Source(SourceRef::Cells { sheet, .. })
        | DependencyTarget::Source(SourceRef::Name {
            scope: NameScope::Sheet(sheet),
            ..
        }) => Some(*sheet),
        _ => None,
    }
}
