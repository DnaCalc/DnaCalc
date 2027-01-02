//! The lists of the workbook that is open: its tables, its names that cover a list, and rows under headers on a
//! worksheet that nobody made a table of.

use crate::model::{self, Kind, Source};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{Budget, Evidence, Interest, NameScope, SourceRef, TableInfo, query};
use dna_kit::{Following, Live, Session};
use leptos::prelude::*;

pub(crate) const BUDGET: Budget = Budget { cells: 2_000_000, nodes: 32_768, edges: 2_000_000, bytes: 4 * 1024 * 1024, millis: 20_000 };

/// The most names whose cell is looked at for a list that a formula spills there.
const NAMES: usize = 8;
/// The most worksheets looked at for lists without a table.
const SHEETS: usize = 12;

/// Asks the engine for the value of a formula, as text of a formula. Nothing in the workbook changes.
#[derive(Clone, Copy)]
pub(crate) struct Asked(Following<query::EvaluateDraftPart>);

impl Asked {
    pub(crate) fn new(session: Session) -> Self {
        Self(session.following_with_budget(BUDGET))
    }

    pub(crate) fn at(self, asked: Option<(Key, String)>) -> Live<String> {
        let query = asked.map(|(at, formula)| {
            let len = formula.encode_utf16().count() - 1;
            query::EvaluateDraftPart { at, formula, start: 1, len, calls: false }
        });
        match self.0.at(query) {
            Live::Ready(answer) => Live::Ready(answer.body.literal),
            Live::Refused(reason) => Live::Refused(reason),
            _ => Live::Loading,
        }
    }
}

/// What a list of a worksheet has after its name when a table has the same one.
pub(crate) const WORKSHEET: &str = " (worksheet)";

/// The lists, and which worksheets have nothing in them. `None` until the workbook is read.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Lists {
    pub all: Vec<Source>,
    pub empty: Vec<Sheet>,
    pub known: Known,
}

/// What a formula can name: the tables, and the workbook's names that stand for cells. The last says that it is a spill, known by its first cell.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Known {
    pub tables: Vec<TableInfo>,
    pub names: Vec<(String, Area, bool)>,
}

/// Follows the lists of the workbook: tables first, then names, then those that are neither.
pub(crate) fn lists(session: Session) -> Memo<Option<Lists>> {
    let structure = session.following_with_budget::<query::StructureOf>(BUDGET);
    let census = session.following_with_budget::<query::CensusOf>(BUDGET);
    let (heads, tops) = (session.following_with_budget::<query::Cells>(BUDGET), session.following_with_budget::<query::Cells>(BUDGET));
    let spills: Vec<_> = (0..NAMES).map(|_| session.following_with_budget::<query::Cells>(BUDGET)).collect();
    let lengths = Asked::new(session);

    // What was last read stays while the next answer is on its way, so the board does not blink at a move.
    let made = Memo::new(move |before: Option<&Option<(Vec<Source>, Known)>>| {
        let before = || before.cloned().flatten();
        let Live::Ready(answer) = structure.at(Some(query::StructureOf { scope: SourceRef::Workbook })) else { return before() };
        let (Evidence::Derived { body, .. } | Evidence::Observed { body, .. }) = answer.body else { return None };
        let known = Known {
            tables: body.tables.clone(),
            names: body.ports.iter().filter(|port| port.scope == NameScope::Workbook).map(|port| (port.name.clone(), port.area, port.spill)).collect(),
        };
        // A name can stand for the list a formula spills: the structure gives its first cell, and that cell says
        // how far the list goes.
        let (spilled, wide): (Vec<_>, Vec<_>) = body.ports.into_iter().partition(|port| port.spill);
        let mut areas: Vec<(String, Area)> = wide.into_iter().map(|port| (port.name, port.area)).collect();
        let mut spilled = spilled.into_iter();
        for read in &spills {
            let port = spilled.next();
            let area = port.as_ref().map(|port| port.area);
            if let (Live::Ready(answer), Some(port)) = (read.at(area.map(|area| query::Cells { interest: Interest::Area(area) })), port)
                && let Some(calc_skin::SpillExtent::Filled(area)) = answer.body.cells.first().and_then(|cell| cell.spill.as_ref())
            {
                areas.push((port.name, *area));
            }
        }
        areas.retain(|(name, Area(first, last))| {
            last.2 > first.2 && last.3 > first.3 && !body.tables.iter().any(|table| table.name.eq_ignore_ascii_case(name))
        });
        let mut all: Vec<_> = body.tables.into_iter().map(Source::table).filter(|table| table.body().is_some()).collect();
        // The headers of a named list are the cells of its first row.
        let rows = areas.iter().map(|(_, Area(first, last))| Area(*first, Key(last.0, last.1, first.2, last.3))).collect::<Vec<_>>();
        match heads.at((!rows.is_empty()).then_some(query::Cells { interest: Interest::Areas(rows) })) {
            Live::Ready(answer) => all.extend(areas.into_iter().map(|(name, area)| Source {
                name, kind: Kind::Named, sheet: String::new(), area, headers: 1, totals: 0,
                columns: model::headers(area, &answer.body.cells), calculated: Vec::new(),
            })),
            _ if areas.is_empty() => {}
            _ => return before(),
        }
        Some((all, known))
    });
    // The worksheets in use that have no table, and those with nothing in them.
    let bare = Memo::new(move |before: Option<&Option<(Vec<Area>, Vec<Sheet>)>>| {
        let (made, _) = made.get()?;
        let sheets = session.summary()?.sheets;
        let Live::Ready(answer) = census.at(Some(query::CensusOf { scope: SourceRef::Workbook })) else {
            return before.cloned().flatten();
        };
        let used = |sheet: Sheet| answer.body.sheets.iter().find(|page| page.sheet == sheet).and_then(|page| page.used);
        let open = || sheets.iter().filter(|sheet| sheet.worksheet && sheet.visible).map(|sheet| sheet.sheet);
        let bare = open()
            .filter(|sheet| !made.iter().any(|list| (list.area.0.0, list.area.0.1) == (sheet.0, sheet.1)))
            .filter_map(used)
            .filter(|Area(first, last)| last.2 > first.2 + 1 && last.3 > first.3)
            .take(SHEETS)
            .collect();
        Some((bare, open().filter(|sheet| used(*sheet).is_none()).collect()))
    });
    let found = Memo::new(move |before: Option<&Option<Vec<Source>>>| {
        let (bare, _) = bare.get()?;
        let top = |Area(first, last): &Area| Area(*first, Key(
            last.0, last.1, last.2.min(first.2 + model::HEAD - 1), last.3.min(first.3 + model::COLUMNS as u32 - 1),
        ));
        let read = (!bare.is_empty()).then(|| query::Cells { interest: Interest::Areas(bare.iter().map(top).collect()) });
        let answer = match tops.at(read) {
            Live::Ready(answer) => answer.body.cells,
            _ if bare.is_empty() => Vec::new(),
            _ => return before.cloned().flatten(),
        };
        let sheets = session.summary()?.sheets;
        Some(bare.iter().filter_map(|used| {
            let own: Vec<_> = answer.iter().filter(|cell| (cell.at.0, cell.at.1) == (used.0.0, used.0.1)).cloned().collect();
            let (area, columns) = model::plain(*used, &own)?;
            let name = sheets.iter().find(|sheet| (sheet.sheet.0, sheet.sheet.1) == (used.0.0, used.0.1))?.name.clone();
            Some(Source { sheet: model::sheet_prefix(&name), name, kind: Kind::Plain, area, headers: 1, totals: 0, columns, calculated: Vec::new() })
        }).collect())
    });
    Memo::new(move |before: Option<&Option<Lists>>| {
        let (mut all, known) = made.get()?;
        let before = || before.cloned().flatten();
        let (Some(mut found), Some((_, empty))) = (found.get(), bare.get()) else { return before() };
        // A list ends at its first empty row, whatever else stands further down.
        let asked = found.first().map(|list| (list.area.0, model::lengths(&found)));
        match lengths.at(asked) {
            Live::Ready(answer) => {
                for (list, rows) in found.iter_mut().zip(model::values(&answer)) {
                    list.area.1.2 = list.area.0.2 + rows.parse::<f64>().unwrap_or(0.0) as u32;
                }
                found.retain(|list| list.body().is_some());
            }
            Live::Loading if !found.is_empty() => return before(),
            _ => {}
        }
        // A table may have the name of the worksheet; then the list says that it is the worksheet's.
        for list in &mut found {
            if all.iter().any(|own| own.name.eq_ignore_ascii_case(&list.name)) {
                list.name = format!("{}{WORKSHEET}", list.name);
            }
        }
        all.extend(found);
        Some(Lists { all, empty, known })
    })
}
