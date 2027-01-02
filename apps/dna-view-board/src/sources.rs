//! The lists of the workbook that is open: its tables, its names that cover a list, and rows under headers on a
//! worksheet that nobody made a table of.

use crate::model::{self, Kind, Source};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::address::column_letters;
use calc_skin::{Budget, Evidence, Interest, NameScope, SourceRef, TableInfo, WorkbookCell, query};
use crate::state::State;
use dna_kit::{Following, Live, Session};
use leptos::prelude::*;

pub(crate) const BUDGET: Budget = Budget { cells: 2_000_000, nodes: 32_768, edges: 2_000_000, bytes: 4 * 1024 * 1024, millis: 20_000 };

/// The most names whose cell is looked at for a list that a formula spills there.
const NAMES: usize = 8;
/// The most worksheets looked at for lists without a table.
const SHEETS: usize = 12;
/// The most of those lists.
const PLAIN: usize = 24;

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

/// What a list is called that isn't the only one on its worksheet: its first cell.
pub(crate) fn apart(sheet: &str, first: Key) -> String {
    let plain = sheet.chars().all(|letter| letter.is_alphanumeric() || letter == '_') && !sheet.starts_with(|first: char| first.is_ascii_digit());
    let sheet = if plain { sheet.to_owned() } else { format!("'{}'", sheet.replace('\'', "''")) };
    format!("{sheet}!{}{}", column_letters(first.3), first.2)
}

/// The size of a worksheet.
const ROWS: u32 = 1_048_576;
const COLUMNS: u32 = 16_384;

/// Whether a person gave this name. Excel keeps the print area and the cells of a filter under names of its own.
fn own(name: &str) -> bool {
    !name.starts_with("_xlnm.")
}

/// Asks whether the worksheet's protection keeps a column as it is.
#[derive(Clone, Copy)]
pub(crate) struct Locks {
    session: Session,
    formats: Following<query::CellFormatFor>,
}

impl Locks {
    pub(crate) fn new(session: Session) -> Self {
        Self { session, formats: session.following() }
    }

    /// Cells of which some are locked are left to the workbook, which refuses an entry with its reason. So are those of
    /// a worksheet with ranges that a person may unlock.
    pub(crate) fn hold(self, cells: Option<Area>) -> bool {
        let guarded = cells.filter(|Area(at, _)| self.session.summary().is_some_and(|book| book.sheets.iter().any(|sheet| {
            (sheet.sheet.0, sheet.sheet.1) == (at.0, at.1) && sheet.protection.is_some() && !sheet.edit_ranges.iter().any(|range| range.open)
        })));
        match self.formats.at(guarded.map(|area| query::CellFormatFor { areas: vec![area], active: area.0 })) {
            Live::Ready(facts) => facts.body.common.locked == Some(true),
            _ => false,
        }
    }
}

/// The lists, and which worksheets have nothing in them. `None` until the workbook is read.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Lists {
    pub all: Vec<Source>,
    pub empty: Vec<Sheet>,
    /// Some worksheet has something in it.
    pub used: bool,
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
            names: body.ports.iter().filter(|port| port.scope == NameScope::Workbook && own(&port.name)).map(|port| (port.name.clone(), port.area, port.spill)).collect(),
        };
        // A name can stand for the list a formula spills: the structure gives its first cell, and that cell says
        // how far the list goes.
        let (spilled, wide): (Vec<_>, Vec<_>) = body.ports.into_iter().filter(|port| own(&port.name)).partition(|port| port.spill);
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
    // The worksheets in use, and those with nothing in them.
    let bare = Memo::new(move |before: Option<&Option<(usize, Vec<Area>, Vec<Sheet>)>>| {
        made.with(Option::is_some).then_some(())?;
        let sheets = session.summary()?.sheets;
        let Live::Ready(answer) = census.at(Some(query::CensusOf { scope: SourceRef::Workbook })) else {
            return before.cloned().flatten();
        };
        let used = |sheet: Sheet| answer.body.sheets.iter().find(|page| page.sheet == sheet).and_then(|page| page.used);
        let open = || sheets.iter().filter(|sheet| sheet.worksheet && sheet.visible).map(|sheet| sheet.sheet);
        let all: Vec<Area> = open().filter_map(used).collect();
        Some((all.len(), all, open().filter(|sheet| used(*sheet).is_none()).collect()))
    });
    let state = session.local::<State>();
    let found = Memo::new(move |before: Option<&Option<Vec<Source>>>| {
        let (_, used, _) = bare.get()?;
        let sheets = session.summary()?.sheets;
        let (lists, known) = made.get()?;
        let named: Vec<_> = sheets.iter().map(|sheet| (sheet.sheet, sheet.name.clone())).collect();
        // The headers that a person pointed out, with the rows under them as far as the worksheet is used.
        let heads: Vec<Area> = state.heads.with(|heads| heads.iter().filter_map(|piece| {
            let Area(first, last) = crate::figures::area(piece, &named, &known)?;
            Some(Area(first, Key(last.0, last.1, first.2, last.3)))
        }).collect());
        let taken: Vec<Area> = known.tables.iter().map(|table| table.area).chain(lists.iter().map(|list| list.area)).collect();
        let (free, full): (Vec<Area>, Vec<Area>) = used.iter().copied().partition(|used| !taken.iter().any(|area| (area.0.0, area.0.1) == (used.0.0, used.0.1)));
        let bare: Vec<Area> = free.into_iter().chain(full).take(SHEETS).collect();
        // What a formula spills can reach further than the cells that are in use, so more is read than those.
        let top = |Area(first, last): &Area| Area(*first, Key(
            last.0, last.1, (first.2 + model::HEAD - 1).min(ROWS), (first.3 + model::COLUMNS as u32 - 1).min(COLUMNS),
        ));
        let areas: Vec<Area> = bare.iter().map(top).chain(heads.iter().copied()).collect();
        let none = areas.is_empty();
        let answer = match tops.at((!none).then_some(query::Cells { interest: Interest::Areas(areas) })) {
            Live::Ready(answer) => answer.body.cells,
            _ if none => Vec::new(),
            _ => return before.cloned().flatten(),
        };
        // As far as each worksheet has something, with what its formulas spill.
        let reach = |used: &Area| {
            let spills = |cell: &WorkbookCell| match cell.spill { Some(calc_skin::SpillExtent::Filled(Area(_, last))) => last, _ => cell.at };
            let ends = answer.iter().filter(|cell| (cell.at.0, cell.at.1) == (used.0.0, used.0.1)).map(spills);
            ends.fold(*used, |Area(first, last), end| Area(first, Key(last.0, last.1, last.2.max(end.2), last.3.max(end.3))))
        };
        let bare: Vec<Area> = bare.iter().map(reach).collect();
        let heads: Vec<(Area, Area)> = heads.into_iter().filter_map(|head| {
            let end = bare.iter().chain(&used).find(|used| (used.0.0, used.0.1) == (head.0.0, head.0.1))?.1.2;
            (end > head.0.2).then_some((head, Area(head.0, Key(head.1.0, head.1.1, end, head.1.3))))
        }).collect();
        let bare: Vec<Area> = bare.into_iter().filter(|Area(first, last)| last.2 > first.2 + 1).collect();
        let name = |at: Key| named.iter().find(|(sheet, _)| (sheet.0, sheet.1) == (at.0, at.1)).map(|(_, name)| name.clone());
        let plain = |name: String, sheet: &str, area, columns| Source { name, kind: Kind::Plain, sheet: model::sheet_prefix(sheet), area, headers: 1, totals: 0, columns, calculated: Vec::new() };
        let mut all: Vec<Source> = heads.iter().filter_map(|(head, area)| {
            let sheet = name(head.0)?;
            Some(plain(apart(&sheet, head.0), &sheet, *area, model::headers(*head, &answer)))
        }).collect();
        for used in &bare {
            let here = |at: Key| (at.0, at.1) == (used.0.0, used.0.1);
            let own: Vec<_> = answer.iter().filter(|cell| here(cell.at)).cloned().collect();
            let taken: Vec<Area> = taken.iter().filter(|area| here(area.0)).copied().collect();
            let Some(sheet) = name(used.0) else { continue };
            for (index, (area, columns)) in model::plains(*used, &own, &taken).into_iter().enumerate() {
                // A list that begins where a person pointed is theirs.
                if heads.iter().any(|(_, own)| model::within(*own, area.0) || model::within(area, own.0)) {
                    continue;
                }
                let called = if index == 0 && taken.is_empty() { sheet.clone() } else { apart(&sheet, area.0) };
                all.push(plain(called, &sheet, area, columns));
            }
        }
        all.truncate(PLAIN);
        Some(all)
    });
    Memo::new(move |before: Option<&Option<Lists>>| {
        let (mut all, known) = made.get()?;
        let before = || before.cloned().flatten();
        let (Some(mut found), Some((used, _, empty))) = (found.get(), bare.get()) else { return before() };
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
        Some(Lists { all, empty, used: used > 0, known })
    })
}
