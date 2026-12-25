//! Pivot structure scenarios against Excel 16.0.20527 (tests/fixtures/pivot/m5-structure, bead dc-8wp.16
//! phase two): whole rows and columns inserted or deleted around a pivot output and around its
//! worksheet-range or table source, then a refresh. `scenarios.tsv` holds what Excel did (the edit's
//! outcome, the pivot's range and source after the edit and after the refresh, the table's range);
//! `cells.tsv` every cell of `Out` and `Src` at stage 2 (after the refresh). DNA Calc starts from the
//! workbook Excel saved before the edits and is compared on the edit's outcome, the pivot's range and
//! source, and every cell of the pivot after a refresh. A refusal where Excel accepted counts as a failure.

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use calc_host::value::{CellKey, CoreRef, GridArea, SheetId};
use calc_host::{
    Axis, AxisChange, AxisEdit, HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead,
    ProjectedValue, ProjectionRequest, SavePolicy, SkinIntent, project,
};
use std::collections::BTreeMap;
use std::sync::Arc;

const SCENARIOS: &str = include_str!("fixtures/pivot/m5-structure/scenarios.tsv");
const CELLS: &str = include_str!("fixtures/pivot/m5-structure/cells.tsv");
const BASE_RANGE: &[u8] = include_bytes!("fixtures/pivot/m5-structure/base-range.xlsx");
const BASE_TABLE: &[u8] = include_bytes!("fixtures/pivot/m5-structure/base-table.xlsx");
// The M7 set (names and saves that M5 took from memory): the same two start workbooks.
const M7_NAMES: &str = include_str!("fixtures/pivot/m7-names/names.tsv");
const M7_CELLS: &str = include_str!("fixtures/pivot/m7-names/cells.tsv");
const M7_CORNERS: &str = include_str!("fixtures/pivot/m7-names/corners.tsv");

struct Excel {
    act: String,
    pivots: [String; 5],
    tables: [String; 5],
}

fn excel(id: &str) -> Excel {
    excel_in(SCENARIOS, id)
}
/// The scenario `id` of a scenarios table (m5's `scenarios.tsv` or m7's `names.tsv`).
fn excel_in(table: &str, id: &str) -> Excel {
    let header: Vec<&str> = table.lines().next().unwrap().split('\t').collect();
    let line = table
        .lines()
        .find(|l| l.split('\t').next() == Some(id))
        .unwrap_or_else(|| panic!("no scenario {id}"));
    let f: Vec<&str> = line.split('\t').collect();
    let at = |name: &str| f[header.iter().position(|h| *h == name).unwrap()].to_owned();
    Excel {
        act: at("act"),
        pivots: ["pivots0", "pivots1", "pivots2", "pivots3", "pivots4"].map(|n| at(n)),
        tables: ["tables0", "tables1", "tables2", "tables3", "tables4"].map(|n| at(n)),
    }
}

fn letters(mut column: u32) -> String {
    let mut s = String::new();
    while column > 0 {
        s.insert(0, char::from(b'A' + ((column - 1) % 26) as u8));
        column = (column - 1) / 26;
    }
    s
}
fn a1(area: GridArea) -> String {
    let (f, l) = (area.first(), area.last());
    if f == l {
        return format!("{}{}", letters(f.column()), f.row());
    }
    format!(
        "{}{}:{}{}",
        letters(f.column()),
        f.row(),
        letters(l.column()),
        l.row()
    )
}
fn at(sheet: SheetId, address: &str) -> CellKey {
    let split = address.find(|c: char| c.is_ascii_digit()).unwrap();
    let (l, d) = address.split_at(split);
    CellKey::new(
        sheet,
        d.parse().unwrap(),
        l.bytes()
            .fold(0u32, |n, b| n * 26 + u32::from(b - b'A' + 1)),
    )
    .unwrap()
}
fn open(bytes: &[u8]) -> HostSession {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
    let mut book =
        HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
    assert!(book.dispatch(SkinIntent::Recalculate).accepted());
    book
}
fn sheet(book: &HostSession, name: &str) -> SheetId {
    book.host()
        .sheets()
        .iter()
        .find(|s| s.name().text().to_string_lossy() == name)
        .unwrap()
        .id()
}
/// `m5@C4:H9@Src!R2C2:R14C5` as DNA Calc holds it: the output area and the cache source in Excel's spelling.
fn pivot_now(book: &HostSession) -> String {
    let state = book.host().model().definitions().pivots();
    let Some(table) = state.tables().next() else {
        return "-".into();
    };
    let cache = &state.caches.caches[&table.cache_id];
    let source = match (&cache.source_name, &cache.source_sheet, &cache.source_range) {
        (Some(name), _, _) => name.clone(),
        (None, Some(sheet), Some(range)) => {
            let (a, b) = range.split_once(':').unwrap_or((range, range));
            let rc = |cell: &str| {
                let split = cell.find(|c: char| c.is_ascii_digit()).unwrap();
                let col = cell[..split]
                    .bytes()
                    .fold(0u32, |n, b| n * 26 + u32::from(b - b'A' + 1));
                format!("R{}C{}", &cell[split..], col)
            };
            format!("{sheet}!{}:{}", rc(a), rc(b))
        }
        _ => "?".into(),
    };
    // Excel's TableRange2: the report filters sit above the table, one row each, then one blank row.
    let mut area = table.area;
    if !table.page_fields.is_empty() {
        let first = area.first();
        let top = first.row() - table.page_fields.len() as u32 - 1;
        area = GridArea::new(
            CellKey::new(first.sheet(), top, first.column()).unwrap(),
            area.last(),
        )
        .unwrap();
    }
    format!(
        "{}@{}@{}",
        table.name.trim_start_matches("pvt_"),
        a1(area),
        source
    )
}
pub(super) fn refresh(book: &mut HostSession) -> Result<(), String> {
    let (sheet, part) = {
        let state = book.host().model().definitions().pivots();
        let table = state.tables().next().unwrap();
        (table.area.sheet(), table.part.clone())
    };
    let receipt = book.dispatch(SkinIntent::Command(
        calc_host::WorkbookCommand::PivotRefresh {
            sheet,
            revision: book.host().revision().get(),
            part,
        },
    ));
    if receipt.accepted() {
        Ok(())
    } else {
        Err(format!("{:?}", receipt.error))
    }
}
/// The non-empty cells inside `area`, as Excel's capture spells them.
fn dna_cells(book: &HostSession, area: GridArea) -> BTreeMap<String, String> {
    let mut keys = Vec::new();
    for r in area.first().row()..=area.last().row() {
        for c in area.first().column()..=area.last().column() {
            keys.push(CellKey::new(area.sheet(), r, c).unwrap());
        }
    }
    let page = project(
        book.host(),
        &ProjectionRequest {
            cells: keys.clone(),
        },
    )
    .unwrap();
    let mut cells = BTreeMap::new();
    for (key, cell) in keys.iter().zip(page.cells()) {
        let value = match cell.value() {
            ProjectedValue::Literal(v) => v.clone(),
            ProjectedValue::Calculated { value, .. } => value.clone(),
            _ => continue,
        };
        let text = match value.core_ref() {
            CoreRef::Number(n) => format!("n\t{n}"),
            CoreRef::Text(t) => format!("s\t{}", String::from_utf16_lossy(t.utf16_code_units())),
            CoreRef::Error(e) => format!("e\t{}", e.excel_spelling()),
            _ => continue,
        };
        cells.insert(format!("{}{}", letters(key.column()), key.row()), text);
    }
    cells
}
fn excel_cells(id: &str, area: GridArea) -> BTreeMap<String, String> {
    excel_cells_at(id, "2", area)
}
fn excel_cells_at(id: &str, stage: &str, area: GridArea) -> BTreeMap<String, String> {
    excel_cells_in(CELLS, id, stage, area)
}
fn excel_cells_in(data: &str, id: &str, stage: &str, area: GridArea) -> BTreeMap<String, String> {
    excel_cells_on(data, id, stage, "Out", area)
}
fn excel_cells_on(
    data: &str,
    id: &str,
    stage: &str,
    sheet: &str,
    area: GridArea,
) -> BTreeMap<String, String> {
    let (top, bottom, left, right) = (
        area.first().row(),
        area.last().row(),
        area.first().column(),
        area.last().column(),
    );
    let mut cells = BTreeMap::new();
    for line in data.lines().skip(1) {
        let f: Vec<&str> = line.splitn(6, '\t').collect();
        if f[0] != id || f[1] != stage || f[2] != sheet {
            continue;
        }
        let split = f[3].find(|c: char| c.is_ascii_digit()).unwrap();
        let col = f[3][..split]
            .bytes()
            .fold(0u32, |n, b| n * 26 + u32::from(b - b'A' + 1));
        let row: u32 = f[3][split..].parse().unwrap();
        if (top..=bottom).contains(&row) && (left..=right).contains(&col) {
            let value = if f[4] == "n" {
                // Excel's repr of a float, compared as a number below.
                format!("n\t{}", f[5].parse::<f64>().unwrap())
            } else if f[4] == "e" {
                // The capture holds Excel's raw error code (HRESULT 0x800A0000 + the CVErr number).
                let code = f[5].parse::<i64>().unwrap() + (1 << 32) - 0x800A_0000;
                let name = match code {
                    2000 => "#NULL!",
                    2007 => "#DIV/0!",
                    2015 => "#VALUE!",
                    2023 => "#REF!",
                    2029 => "#NAME?",
                    2036 => "#NUM!",
                    2042 => "#N/A",
                    2045 => "#SPILL!",
                    other => panic!("error code {other}"),
                };
                format!("e\t{name}")
            } else {
                format!("{}\t{}", f[4], f[5])
            };
            cells.insert(f[3].to_owned(), value);
        }
    }
    cells
}
fn area_on(pivot: &str, sheet: SheetId) -> GridArea {
    let range = pivot.split('@').nth(1).unwrap();
    let (a, b) = range.split_once(':').unwrap_or((range, range));
    GridArea::new(at(sheet, a), at(sheet, b)).unwrap()
}

/// (scenario, sheet, axis, change, first, count): the edit each scenario's Excel script made.
const EDITS: &[(&str, &str, char, char, u32, u32)] = &[
    ("out-ins-row-above", "Out", 'r', 'i', 2, 1),
    ("out-ins-row-first", "Out", 'r', 'i', 4, 1),
    ("out-ins-row-inside", "Out", 'r', 'i', 7, 1),
    ("out-ins-row-last", "Out", 'r', 'i', 9, 1),
    ("out-ins-row-after", "Out", 'r', 'i', 10, 1),
    ("out-ins-rows-three-inside", "Out", 'r', 'i', 6, 3),
    ("out-del-row-above", "Out", 'r', 'd', 1, 1),
    ("out-del-row-first", "Out", 'r', 'd', 4, 1),
    ("out-del-row-header2", "Out", 'r', 'd', 5, 1),
    ("out-del-row-inside", "Out", 'r', 'd', 7, 1),
    ("out-del-row-last", "Out", 'r', 'd', 9, 1),
    ("out-del-rows-across-top", "Out", 'r', 'd', 2, 4),
    ("out-del-rows-across-bottom", "Out", 'r', 'd', 8, 4),
    ("out-ins-col-before", "Out", 'c', 'i', 1, 1),
    ("out-ins-col-first", "Out", 'c', 'i', 3, 1),
    ("out-ins-col-inside", "Out", 'c', 'i', 5, 1),
    ("out-ins-col-last", "Out", 'c', 'i', 8, 1),
    ("out-ins-col-after", "Out", 'c', 'i', 9, 1),
    ("out-del-col-before", "Out", 'c', 'd', 1, 1),
    ("out-del-col-first", "Out", 'c', 'd', 3, 1),
    ("out-del-col-inside", "Out", 'c', 'd', 5, 1),
    ("out-del-col-last", "Out", 'c', 'd', 8, 1),
    ("out-del-cols-across-left", "Out", 'c', 'd', 2, 3),
    ("out-del-cols-across-right", "Out", 'c', 'd', 7, 4),
    ("src-ins-row-above", "Src", 'r', 'i', 1, 1),
    ("src-ins-row-header", "Src", 'r', 'i', 2, 1),
    ("src-ins-row-first-data", "Src", 'r', 'i', 3, 1),
    ("src-ins-row-inside", "Src", 'r', 'i', 8, 1),
    ("src-ins-row-last", "Src", 'r', 'i', 14, 1),
    ("src-ins-row-after", "Src", 'r', 'i', 15, 1),
    ("src-del-row-above", "Src", 'r', 'd', 1, 1),
    ("src-del-row-first-data", "Src", 'r', 'd', 3, 1),
    ("src-del-row-inside", "Src", 'r', 'd', 8, 1),
    ("src-del-row-last", "Src", 'r', 'd', 14, 1),
    ("src-del-row-after", "Src", 'r', 'd', 15, 1),
    ("src-del-rows-across-end", "Src", 'r', 'd', 12, 5),
    ("src-ins-col-before", "Src", 'c', 'i', 1, 1),
    ("src-ins-col-first", "Src", 'c', 'i', 2, 1),
    ("src-ins-col-after", "Src", 'c', 'i', 6, 1),
    ("src-del-col-before", "Src", 'c', 'd', 1, 1),
    ("src-del-col-after", "Src", 'c', 'd', 6, 1),
];

fn edit(
    book: &mut HostSession,
    case: &(&str, &str, char, char, u32, u32),
) -> calc_host::IntentReceipt {
    let target = sheet(book, case.1);
    let axis = if case.2 == 'r' {
        Axis::Rows
    } else {
        Axis::Columns
    };
    let change = if case.3 == 'i' {
        AxisChange::Insert
    } else {
        AxisChange::Delete
    };
    book.dispatch(SkinIntent::EditAxis(
        AxisEdit::new(target, axis, change, case.4, case.5).unwrap(),
    ))
}

#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set.
fn dc_8wp_16__row_and_column_edits_place_pivot_outputs_and_sources_as_excel_does() {
    let mut failures = Vec::new();
    for case in EDITS {
        let want = excel(case.0);
        let mut book = open(BASE_RANGE);
        let before = pivot_now(&book);
        assert_eq!(before, want.pivots[0], "{}: the start workbook", case.0);
        let receipt = edit(&mut book, case);
        if want.act != "ok" {
            // Excel refused: so must DNA Calc, with Excel's text, leaving the pivot as it was.
            if receipt.accepted() {
                failures.push(format!("{}: Excel refused, DNA Calc accepted", case.0));
            } else if !format!("{receipt:?}").contains("will affect a PivotTable") {
                failures.push(format!(
                    "{}: refused without Excel's text: {receipt:?}",
                    case.0
                ));
            }
            assert_eq!(
                pivot_now(&book),
                before,
                "{}: a refused edit changes nothing",
                case.0
            );
            continue;
        }
        if !receipt.accepted() {
            failures.push(format!(
                "{}: Excel accepted, DNA Calc refused: {receipt:?}",
                case.0
            ));
            continue;
        }
        let moved = pivot_now(&book);
        if moved != want.pivots[1] {
            failures.push(format!(
                "{}: after the edit want {} got {moved}",
                case.0, want.pivots[1]
            ));
        }
        // The refresh (a source edit moves what is read; an output edit must keep the pivot refreshable).
        let result = refresh(&mut book);
        let after = pivot_now(&book);
        let want_after = &want.pivots[2];
        let area = area_on(want_after, sheet(&book, "Out"));
        match result {
            Err(why) => failures.push(format!(
                "{}: refresh refused ({why}); Excel gave {want_after}",
                case.0
            )),
            Ok(()) => {
                if &after != want_after {
                    failures.push(format!(
                        "{}: after the refresh want {want_after} got {after}",
                        case.0
                    ));
                } else {
                    let (d, e) = (dna_cells(&book, area), excel_cells(case.0, area));
                    if d != e {
                        failures.push(format!(
                            "{}: refreshed cells differ ({} vs {})",
                            case.0,
                            d.len(),
                            e.len()
                        ));
                    }
                }
            }
        }
        // The save a person would make: kept for the Excel replay when DNACALC_PIVOT_SAVES names a folder.
        if let Some(folder) = std::env::var_os("DNACALC_PIVOT_SAVES").map(std::path::PathBuf::from)
        {
            let mut package = Vec::new();
            if book.save(&SavePolicy::default(), &mut package).is_ok() {
                std::fs::create_dir_all(&folder).unwrap();
                std::fs::write(folder.join(format!("p8-{}.xlsx", case.0)), &package).unwrap();
                let lines: Vec<String> = dna_cells(&book, area)
                    .into_iter()
                    .map(|(a, v)| format!("Out	{a}	{v}"))
                    .collect();
                std::fs::write(
                    folder.join(format!("p8-{}.dna.tsv", case.0)),
                    lines.join(
                        "
",
                    ) + "
",
                )
                .unwrap();
            }
        }
        // Save and reopen keeps what the edit made.
        let mut saved = Vec::new();
        match book.save(&SavePolicy::default(), &mut saved) {
            Ok(_) => {
                let reopened = open(&saved);
                if pivot_now(&reopened) != after {
                    failures.push(format!(
                        "{}: reopened {} want {after}",
                        case.0,
                        pivot_now(&reopened)
                    ));
                }
            }
            Err(why) => failures.push(format!("{}: save refused: {why:?}", case.0)),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} scenarios differ:\n{}",
        failures.len(),
        EDITS.len(),
        failures.join("\n")
    );
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set and saves it to a package.
fn dc_8wp_16__deleting_all_of_an_output_removes_the_pivot_as_excel_does() {
    // out-del-rows-all and out-del-cols-all: Excel removes the pivot (no table is left on the sheet) and the rows or
    // columns go with the other cells of the sheet, which move up or left.
    for (id, axis, first, count) in [
        ("out-del-rows-all", Axis::Rows, 4, 6),
        ("out-del-cols-all", Axis::Columns, 3, 6),
    ] {
        let want = excel(id);
        assert_eq!(want.pivots[0], "m5@C4:H9@Src!R2C2:R14C5", "{id}");
        assert_eq!(want.pivots[1], "-", "{id}");
        let mut book = open(BASE_RANGE);
        let out = sheet(&book, "Out");
        let receipt = book.dispatch(SkinIntent::EditAxis(
            AxisEdit::new(out, axis, AxisChange::Delete, first, count).unwrap(),
        ));
        assert!(receipt.accepted(), "{id}: {receipt:?}");
        assert_eq!(pivot_now(&book), want.pivots[1], "{id}");
        let sheet_area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        assert_eq!(
            dna_cells(&book, sheet_area),
            excel_cells_at(id, "1", sheet_area),
            "{id}: the other cells of the sheet"
        );
        // There is nothing left to refresh, and the save carries no pivot table.
        let mut saved = Vec::new();
        book.save(&SavePolicy::default(), &mut saved)
            .unwrap_or_else(|why| panic!("{id}: save refused: {why:?}"));
        if let Some(folder) = std::env::var_os("DNACALC_PIVOT_SAVES").map(std::path::PathBuf::from)
        {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("p8-{id}.xlsx")), &saved).unwrap();
        }
        let reopened = open(&saved);
        assert_eq!(pivot_now(&reopened), "-", "{id}: reopened");
        assert_eq!(
            dna_cells(&reopened, sheet_area),
            excel_cells_at(id, "1", sheet_area),
            "{id}: reopened cells"
        );
        let text = String::from_utf8_lossy(&saved);
        assert!(
            !text.contains("pivotTables/pivotTable"),
            "{id}: the saved package still names a pivot table part"
        );
    }
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_16__table_source_grows_with_its_table_and_the_next_refresh_reads_the_new_row() {
    // tbl-resize-grow: the row under the table is filled in and the table resized to B2:E15.
    let want = excel("tbl-resize-grow");
    let mut book = open(BASE_TABLE);
    let src = sheet(&book, "Src");
    for (address, text) in [
        ("B15", "West"),
        ("C15", "Alpha"),
        ("D15", "500"),
        ("E15", "9"),
    ] {
        assert!(
            book.dispatch(SkinIntent::EnterCell {
                at: at(src, address),
                text: text.into()
            })
            .accepted()
        );
    }
    // Typing B15 under the table already gives it the row (Excel's AutoExpansion, m5 tbl-type-below: B2:E15); the
    // job's Resize to B2:E15 then changes nothing.
    let area = book.host().model().definitions().tables()[0].area;
    assert_eq!(a1(area), "B2:E15");
    assert_eq!(want.tables[2], "TblSrc=B2:E15");
    assert_eq!(pivot_now(&book), "m5@C4:H9@TblSrc");
    refresh(&mut book).unwrap();
    assert_eq!(pivot_now(&book), want.pivots[2]);
    let area = area_on(&want.pivots[2], sheet(&book, "Out"));
    assert_eq!(dna_cells(&book, area), excel_cells("tbl-resize-grow", area));
}

#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set.
fn dc_8wp_16__table_source_follows_row_edits_on_its_sheet() {
    // Rows inserted inside the table, deleted from it, and inserted above its header: Excel's table range and
    // the pivot over it (the pivot's source is the table's name, so it needs no change).
    for (id, change, first, count) in [
        ("tbl-ins-row-inside", AxisChange::Insert, 8, 1),
        ("tbl-ins-row-header", AxisChange::Insert, 2, 1),
        ("tbl-ins-row-after", AxisChange::Insert, 15, 1),
        ("tbl-del-row-inside", AxisChange::Delete, 8, 1),
        ("tbl-del-row-last", AxisChange::Delete, 14, 1),
        ("tbl-ins-col-before", AxisChange::Insert, 1, 1),
    ] {
        let want = excel(id);
        let mut book = open(BASE_TABLE);
        let src = sheet(&book, "Src");
        let axis = if id.contains("-col-") {
            Axis::Columns
        } else {
            Axis::Rows
        };
        let receipt = book.dispatch(SkinIntent::EditAxis(
            AxisEdit::new(src, axis, change, first, count).unwrap(),
        ));
        assert!(receipt.accepted(), "{id}: {receipt:?}");
        let table = &book.host().model().definitions().tables()[0];
        assert_eq!(
            format!("{}={}", table.name, a1(table.area)),
            want.tables[1],
            "{id}"
        );
        assert_eq!(pivot_now(&book), want.pivots[1], "{id}");
        refresh(&mut book).unwrap_or_else(|why| panic!("{id}: {why}"));
        assert_eq!(pivot_now(&book), want.pivots[2], "{id}");
        let area = area_on(&want.pivots[2], sheet(&book, "Out"));
        assert_eq!(dna_cells(&book, area), excel_cells(id, area), "{id}");
    }
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_16__deleting_every_column_of_a_table_is_still_refused_by_the_table_rule() {
    // Columns inserted into or deleted from a table are followed now (the test below). Deleting all of its columns
    // deletes the table, which the table rule still refuses and leaves the workbook as it was.
    let mut book = open(BASE_TABLE);
    let src = sheet(&book, "Src");
    let before = book.host().revision();
    let receipt = book.dispatch(SkinIntent::EditAxis(
        AxisEdit::new(src, Axis::Columns, AxisChange::Delete, 2, 4).unwrap(),
    ));
    assert!(!receipt.accepted());
    assert!(format!("{receipt:?}").contains("TablePart"), "{receipt:?}");
    assert_eq!(book.host().revision(), before);
}

fn enter(book: &mut HostSession, sheet_name: &str, address: &str, text: &str) {
    let target = sheet(book, sheet_name);
    assert!(
        book.dispatch(SkinIntent::EnterCell {
            at: at(target, address),
            text: text.into()
        })
        .accepted(),
        "{address}"
    );
}
pub(super) fn set_layout(book: &mut HostSession, rows: Vec<i32>, columns: Vec<i32>) -> Result<(), String> {
    set_layout_full(book, rows, columns, Vec::new(), None)
}
pub(super) fn set_layout_full(
    book: &mut HostSession,
    rows: Vec<i32>,
    columns: Vec<i32>,
    pages: Vec<u32>,
    values: Option<Vec<calc_host::PivotValueField>>,
) -> Result<(), String> {
    let (sheet, part) = {
        let table = book
            .host()
            .model()
            .definitions()
            .pivots()
            .tables()
            .next()
            .unwrap()
            .clone();
        (table.area.sheet(), table.part)
    };
    let receipt = book.dispatch(SkinIntent::Command(
        calc_host::WorkbookCommand::PivotSetLayout {
            sheet,
            revision: book.host().revision().get(),
            part,
            rows,
            columns,
            pages,
            values,
        },
    ));
    if receipt.accepted() {
        Ok(())
    } else {
        Err(format!("{:?}", receipt.error))
    }
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_16__output_growing_into_nonblank_cells_collapses_to_one_error_cell_as_excel_does() {
    // Excel (alerts on or off, no dialog over COM) shows the pivot as its top-left cell holding an error when a
    // refresh or a layout change needs cells that are not blank; the pivot keeps its fields and the blocking cells
    // stay. (Decision D4 chose a confirmation; the capture shows Excel has none, so the capture rules.)
    type Setup = fn(&mut HostSession);
    let cases: [(&str, &str, Setup); 6] = [
        ("ovl-nonblank-right", "refresh", |b| {
            enter(b, "Out", "I5", "blocker-I5");
            enter(b, "Src", "C14", "Epsilon");
        }),
        ("ovl-nonblank-below", "refresh", |b| {
            enter(b, "Out", "C10", "blocker-C10");
            enter(b, "Src", "B14", "West");
        }),
        ("ovl-nonblank-below-two", "refresh", |b| {
            enter(b, "Out", "C11", "blocker-C11");
            enter(b, "Src", "B14", "West");
            enter(b, "Src", "B13", "Far");
        }),
        ("ovl-nonblank-formula", "refresh", |b| {
            enter(b, "Out", "I5", "=1+1");
            enter(b, "Src", "C14", "Epsilon");
        }),
        ("ovl-layout-two-rows-into-nonblank", "layout", |b| {
            enter(b, "Out", "C14", "blocker-C14");
        }),
        ("ovl-layout-into-nonblank-right", "layout", |b| {
            enter(b, "Out", "K5", "blocker-K5");
        }),
    ];
    let mut failures = Vec::new();
    for (id, how, setup) in cases {
        let want = excel(id);
        let mut book = open(BASE_RANGE);
        setup(&mut book);
        assert_eq!(pivot_now(&book), want.pivots[0], "{id}: the start");
        let (stage, result) = if how == "refresh" {
            assert_eq!(
                pivot_now(&book),
                want.pivots[1],
                "{id}: edits alone do not move the pivot"
            );
            (2, refresh(&mut book))
        } else {
            let columns = if id.ends_with("right") {
                vec![3]
            } else {
                vec![]
            };
            (1, set_layout(&mut book, vec![0, 1], columns))
        };
        if let Err(why) = result {
            failures.push(format!("{id}: refused where Excel collapsed: {why}"));
            continue;
        }
        let want_now = &want.pivots[stage];
        if &pivot_now(&book) != want_now {
            failures.push(format!("{id}: want {want_now} got {}", pivot_now(&book)));
            continue;
        }
        let out = sheet(&book, "Out");
        let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        let (dna, excel) = (
            dna_cells(&book, area),
            excel_cells_at(id, &stage.to_string(), area),
        );
        if dna != excel {
            failures.push(format!(
                "{id}: cells differ\n  dna   {dna:?}\n  excel {excel:?}"
            ));
        }
        let table = book
            .host()
            .model()
            .definitions()
            .pivots()
            .tables()
            .next()
            .unwrap()
            .clone();
        assert!(table.collapsed, "{id}");
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_16__a_collapsed_pivot_expands_when_room_is_made_and_saves_as_excel_saves_it() {
    let mut book = open(BASE_RANGE);
    enter(&mut book, "Out", "I5", "blocker-I5");
    enter(&mut book, "Src", "C14", "Epsilon");
    refresh(&mut book).unwrap();
    assert_eq!(pivot_now(&book), "m5@C4@Src!R2C2:R14C5");
    // The file shape is Excel's (m7-names col-*): the pivot's location is its one cell with no header row, data
    // row or data column, and the fields and items stay; the output cell holds an error.
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved)
        .expect("a collapsed pivot saves");
    if let Some(folder) = std::env::var_os("DNACALC_PIVOT_SAVES").map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("m7-collapsed-refresh.xlsx"), &saved).unwrap();
    }
    let definition = pivot_part(&saved);
    let location = &definition[definition.find("<location").expect("a location")..];
    let location = &location[..location.find("/>").expect("an empty element")];
    for attribute in [
        "ref=\"C4\"",
        "firstHeaderRow=\"0\"",
        "firstDataRow=\"0\"",
        "firstDataCol=\"0\"",
    ] {
        assert!(location.contains(attribute), "{attribute} in {location}");
    }
    assert!(
        definition.contains("<rowFields")
            && definition.contains("<colFields")
            && definition.contains("<dataFields"),
        "{definition}"
    );
    // Reopened, it is the same collapsed pivot with the same corner.
    let mut again = open(&saved);
    assert_eq!(pivot_now(&again), "m5@C4@Src!R2C2:R14C5");
    assert!(
        again
            .host()
            .model()
            .definitions()
            .pivots()
            .tables()
            .next()
            .unwrap()
            .collapsed
    );
    let out = sheet(&again, "Out");
    let corner = dna_cells(&again, GridArea::new(at(out, "C4"), at(out, "C4")).unwrap());
    assert_eq!(corner.get("C4").map(String::as_str), Some("e	#SPILL!"));
    assert_eq!(
        dna_cells(&again, GridArea::new(at(out, "I5"), at(out, "I5")).unwrap())
            .get("I5")
            .map(String::as_str),
        Some("s	blocker-I5")
    );
    // Clearing the blocker makes room: the next refresh gives the pivot its whole output again.
    enter(&mut again, "Out", "I5", "");
    refresh(&mut again).unwrap();
    let table = again
        .host()
        .model()
        .definitions()
        .pivots()
        .tables()
        .next()
        .unwrap()
        .clone();
    assert!(!table.collapsed);
    assert_eq!(a1(table.area), "C4:I9");
    let mut saved = Vec::new();
    again
        .save(&SavePolicy::default(), &mut saved)
        .expect("an expanded pivot saves");
}

/// The text of the first pivot definition part of a saved package.
fn pivot_part(package: &[u8]) -> String {
    package_part(package, "xl/pivotTables/pivotTable1.xml")
}
pub(super) fn package_part(package: &[u8], part: &str) -> String {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(package.to_vec()));
    let document = calc_doc::open(source, &OpenPolicy::default()).expect("a package");
    String::from_utf8(document.package().read_part(part).expect("the part")).unwrap()
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_16__a_new_pivot_takes_one_cell_when_nonblank_cells_are_in_its_way_and_is_refused_over_a_pivot()
 {
    // ovl-create-onto-nonblank: Row Region, Column Product, Sum of Units at C21 with a blocker in E22.
    let want = excel("ovl-create-onto-nonblank");
    assert!(
        want.pivots[1].starts_with("other@C21@"),
        "{}",
        want.pivots[1]
    );
    let mut book = open(BASE_RANGE);
    enter(&mut book, "Out", "E22", "blocker-E22");
    let (src, out) = (sheet(&book, "Src"), sheet(&book, "Out"));
    let source = GridArea::new(at(src, "B2"), at(src, "E14")).unwrap();
    let create = |book: &mut HostSession, destination: &str| {
        let receipt = book.dispatch(SkinIntent::Command(
            calc_host::WorkbookCommand::PivotCreateLayout {
                revision: book.host().revision().get(),
                source,
                destination: destination.into(),
                rows: vec![0],
                columns: vec![1],
                values: vec![(3, "sum".into())],
                pages: vec![],
            },
        ));
        if receipt.accepted() {
            Ok(())
        } else {
            Err(format!("{:?}", receipt.error))
        }
    };
    create(&mut book, "Out!C21").unwrap();
    let state = book.host().model().definitions().pivots();
    let other = state
        .tables()
        .find(|t| t.area.first() == at(out, "C21"))
        .expect("the new pivot");
    assert!(other.collapsed);
    assert_eq!(a1(other.area), "C21");
    let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
    let cells = dna_cells(&book, area);
    assert_eq!(cells.get("C21").map(String::as_str), Some("e\t#SPILL!"));
    assert_eq!(cells.get("E22").map(String::as_str), Some("s\tblocker-E22"));
    // ovl-create-onto-pivot: the destination is inside pvt_m5.
    let want = excel("ovl-create-onto-pivot");
    let mut book = open(BASE_RANGE);
    let before = book.host().revision();
    let why = create(&mut book, "Out!E6").unwrap_err();
    assert!(
        why.replace("\\\"", "\"").contains(&want.act),
        "want {:?}, got {why}",
        want.act
    );
    assert_eq!(book.host().revision(), before);
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set and saves it to a package.
fn dc_8wp_15__a_pivot_created_from_a_source_beside_another_pivot_follows_excel() {
    // ovl-source-right: Out!I4:L10 filled with `src` (headers Region, Amount in I4:J4, over the marker J5), then a
    // pivot of Out!I4:J10 at C20 with Region rows and the count of Amount captioned `Count Amount`; pvt_m5 is
    // refreshed after (stage 2). Both pivots and every cell of Out!A1:P40 are as Excel's.
    let id = "ovl-source-right";
    let want = excel(id);
    assert!(want.pivots[1].starts_with("ovsrc@C20:D22@Out!R4C9:R10C10;"), "{}", want.pivots[1]);
    let mut book = open(BASE_RANGE);
    let out = sheet(&book, "Out");
    for row in 4..=10 {
        for column in ['I', 'J', 'K', 'L'] {
            enter(&mut book, "Out", &format!("{column}{row}"), "src");
        }
    }
    enter(&mut book, "Out", "I4", "Region");
    enter(&mut book, "Out", "J4", "Amount");
    let receipt = book.dispatch(SkinIntent::Command(
        calc_host::WorkbookCommand::PivotCreateLayout {
            revision: book.host().revision().get(),
            source: GridArea::new(at(out, "I4"), at(out, "J10")).unwrap(),
            destination: "Out!C20".into(),
            rows: vec![0],
            columns: vec![],
            values: vec![(1, "count".into())],
            pages: vec![],
        },
    ));
    assert!(receipt.accepted(), "{receipt:?}");
    let new_part = {
        let state = book.host().model().definitions().pivots();
        let table = state
            .tables()
            .find(|t| t.area.first() == at(out, "C20"))
            .expect("the new pivot");
        table.part.clone()
    };
    // The job's caption (`AddDataField(..., "Count Amount", xlCount)`).
    let receipt = book.dispatch(SkinIntent::Command(
        calc_host::WorkbookCommand::PivotSetLayout {
            sheet: out,
            revision: book.host().revision().get(),
            part: new_part.clone(),
            rows: vec![0],
            columns: vec![],
            pages: vec![],
            values: Some(vec![calc_host::PivotValueField {
                existing: Some(0),
                field: 1,
                subtotal: "count".into(),
                caption: "Count Amount".into(),
            }]),
        },
    ));
    assert!(receipt.accepted(), "{receipt:?}");
    let areas = |book: &HostSession| {
        let state = book.host().model().definitions().pivots();
        let mut areas: Vec<String> = state.tables().map(|t| a1(t.area)).collect();
        areas.sort();
        areas
    };
    assert_eq!(areas(&book), ["C20:D22", "C4:H9"]);
    let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
    assert_eq!(dna_cells(&book, area), excel_cells_at(id, "1", area), "{id}");
    // Stage 2: pvt_m5 refreshed.
    let m5 = {
        let state = book.host().model().definitions().pivots();
        state.tables().find(|t| t.part != new_part).unwrap().part.clone()
    };
    let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::PivotRefresh {
        sheet: out,
        revision: book.host().revision().get(),
        part: m5,
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    assert_eq!(dna_cells(&book, area), excel_cells_at(id, "2", area), "{id}");
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved).unwrap();
    let reopened = open(&saved);
    assert_eq!(areas(&reopened), ["C20:D22", "C4:H9"]);
    assert_eq!(dna_cells(&reopened, area), excel_cells_at(id, "2", area), "{id}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7f3k6__a_table_column_insert_moves_its_row_band_and_refreshes_the_pivot() {
    let id = "tbl-add-listcolumn";
    let want = excel(id);
    let mut book = open(BASE_TABLE);
    let src = sheet(&book, "Src");
    insert_table_column(&mut book, "F", src);
    let table = &book.host().model().definitions().tables()[0];
    assert_eq!(format!("{}={}", table.name, a1(table.area)), want.tables[1]);
    assert_eq!(pivot_now(&book), want.pivots[1]);

    refresh(&mut book).unwrap();
    assert_eq!(pivot_now(&book), want.pivots[2]);
    let area = area_on(&want.pivots[2], sheet(&book, "Out"));
    assert_eq!(dna_cells(&book, area), excel_cells(id, area));
    let src_area = GridArea::new(at(src, "A1"), at(src, "I18")).unwrap();
    assert_eq!(dna_cells(&book, src_area), excel_cells_on(CELLS, id, "2", "Src", src_area));

    for (id, column) in [("tbl-col-add-pos1", "B"), ("tbl-col-add-pos3", "D")] {
        let want = excel_in(M7_NAMES, id);
        let mut book = open(BASE_TABLE);
        let src = sheet(&book, "Src");
        insert_table_column(&mut book, column, src);
        assert_eq!(table_now(&book), want.tables[1], "{id}");
        assert_eq!(format!("{}@{}", pivot_now(&book), cache_field_names(&book)), want.pivots[1], "{id}");
        refresh(&mut book).unwrap();
        assert_eq!(format!("{}@{}", pivot_now(&book), cache_field_names(&book)), want.pivots[2], "{id}");
        let out = area_on(&want.pivots[2], sheet(&book, "Out"));
        assert_eq!(dna_cells(&book, out), excel_cells_in(M7_CELLS, id, "2", out), "{id}");
        let mut saved = Vec::new();
        book.save(&SavePolicy::default(), &mut saved).unwrap();
        let reopened = open(&saved);
        assert_eq!(table_now(&reopened), want.tables[3], "{id}: reopened");
        assert_eq!(format!("{}@{}", pivot_now(&reopened), cache_field_names(&reopened)), want.pivots[3], "{id}: reopened");
        assert_eq!(dna_cells(&reopened, out), excel_cells_in(M7_CELLS, id, "2", out), "{id}: reopened");
    }
}

fn insert_table_column(book: &mut HostSession, column: &str, sheet: SheetId) {
    let table = &book.host().model().definitions().tables()[0];
    let cells = GridArea::new(
        at(sheet, &format!("{column}{}", table.area.first().row())),
        at(sheet, &format!("{column}{}", table.area.last().row())),
    ).unwrap();
    let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Table {
        revision: book.host().revision().get(),
        change: calc_host::TableChange::InsertColumn { part: table.part.clone(), cells },
    }));
    assert!(receipt.accepted(), "{receipt:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7f3k6__inserting_a_table_column_preserves_the_header_format_reference() {
    use super::round_trip::package_with_part_from;
    let styled = package_with_part_from(BASE_TABLE, "xl/styles.xml", |xml| {
        xml.replace("<dxfs count=\"0\"/>", "<dxfs count=\"1\"><dxf><font><b/></font></dxf></dxfs>")
    });
    let part = "xl/tables/table1.xml";
    let styled = package_with_part_from(&styled, part, |xml| {
        xml.replacen("<table ", "<table headerRowDxfId=\"0\" ", 1)
    });
    let mut book = open(&styled);
    let src = sheet(&book, "Src");
    insert_table_column(&mut book, "D", src);
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved).unwrap();
    assert!(package_part(&saved, part).contains("headerRowDxfId=\"0\""));
    let reopened = open(&saved);
    assert_eq!(table_now(&reopened), excel_in(M7_NAMES, "tbl-col-add-pos3").tables[1]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7f3k6__table_column_delete_moves_the_row_band_and_refreshes_the_pivot() {
    let id = "tbl-del-listcolumn-used";
    let want = excel(id);
    let mut book = open(BASE_TABLE);
    let src = sheet(&book, "Src");
    let table = &book.host().model().definitions().tables()[0];
    let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Table {
        revision: book.host().revision().get(),
        change: calc_host::TableChange::DeleteColumn {
            part: table.part.clone(),
            cells: GridArea::new(at(src, "C2"), at(src, "C14")).unwrap(),
        },
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    let table = &book.host().model().definitions().tables()[0];
    assert_eq!(format!("{}={}", table.name, a1(table.area)), want.tables[1]);
    assert_eq!(pivot_now(&book), want.pivots[1]);
    refresh(&mut book).unwrap();
    assert_eq!(pivot_now(&book), want.pivots[2]);
    let out = area_on(&want.pivots[2], sheet(&book, "Out"));
    assert_eq!(dna_cells(&book, out), excel_cells(id, out));
    let source = GridArea::new(at(src, "A1"), at(src, "I18")).unwrap();
    assert_eq!(dna_cells(&book, source), excel_cells_on(CELLS, id, "2", "Src", source));
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved).unwrap();
    let reopened = open(&saved);
    assert_eq!(pivot_now(&reopened), want.pivots[3]);
    assert_eq!(dna_cells(&reopened, out), excel_cells(id, out));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_7f3k6__table_row_add_and_delete_move_the_column_band_and_refresh_the_pivot() {
    for (id, row, region) in [
        ("tbl-add-listrow", 15, Some("West")),
        ("tbl-add-listrow-existing-keys", 15, Some("North")),
        ("tbl-del-listrow", 7, None),
    ] {
        let insert = region.is_some();
        let want = excel(id);
        let mut book = open(BASE_TABLE);
        let src = sheet(&book, "Src");
        let table = &book.host().model().definitions().tables()[0];
        let cells = GridArea::new(
            at(src, &format!("B{row}")), at(src, &format!("E{row}")),
        ).unwrap();
        let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Table {
            revision: book.host().revision().get(),
            change: calc_host::TableChange::ShiftRow { part: table.part.clone(), cells, insert },
        }));
        assert!(receipt.accepted(), "{id}: {receipt:?}");
        if let Some(region) = region {
            for (address, value) in [("B15", region), ("C15", "Alpha"), ("D15", "500"), ("E15", "9")] {
                let receipt = book.dispatch(SkinIntent::EnterCell { at: at(src, address), text: value.into() });
                assert!(receipt.accepted(), "{id} {address}: {receipt:?}");
            }
        }
        let table = &book.host().model().definitions().tables()[0];
        assert_eq!(format!("{}={}", table.name, a1(table.area)), want.tables[1], "{id}");
        assert_eq!(pivot_now(&book), want.pivots[1], "{id}");
        let source = GridArea::new(at(src, "A1"), at(src, "I19")).unwrap();
        assert_eq!(dna_cells(&book, source), excel_cells_on(CELLS, id, "1", "Src", source), "{id}: before refresh");
        refresh(&mut book).unwrap();
        assert_eq!(pivot_now(&book), want.pivots[2], "{id}");
        let out = area_on(&want.pivots[2], sheet(&book, "Out"));
        assert_eq!(dna_cells(&book, out), excel_cells(id, out), "{id}");
        assert_eq!(dna_cells(&book, source), excel_cells_on(CELLS, id, "2", "Src", source), "{id}");
        let mut saved = Vec::new();
        book.save(&SavePolicy::default(), &mut saved).unwrap();
        let reopened = open(&saved);
        assert_eq!(pivot_now(&reopened), want.pivots[3], "{id}: reopened");
        assert_eq!(dna_cells(&reopened, out), excel_cells(id, out), "{id}: reopened");
    }
}

/// (scenario, workbook, change, first column, count): a column edit on the source sheet, then a refresh.
const COLUMN_EDITS: &[(&str, bool, char, u32, u32)] = &[
    // A worksheet-range source Src!B2:E14 (Region, Product, Amount, Units).
    ("src-ins-col-inside", false, 'i', 4, 1),
    ("src-ins-col-last", false, 'i', 5, 1),
    ("src-del-col-inside-unused", false, 'd', 5, 1),
    ("src-del-col-first", false, 'd', 2, 1),
    ("src-del-col-inside-used", false, 'd', 3, 1),
    // A table source TblSrc over the same cells: the table follows the edit, the pivot follows the table.
    ("tbl-ins-col-inside", true, 'i', 4, 1),
    ("tbl-ins-col-first", true, 'i', 2, 1),
    ("tbl-ins-col-last", true, 'i', 5, 1),
    ("tbl-del-col-unused", true, 'd', 5, 1),
    ("tbl-del-col-first", true, 'd', 2, 1),
    ("tbl-del-col-inside-used", true, 'd', 3, 1),
];

#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set and saves them to packages.
fn dc_8wp_16__a_source_column_inserted_or_deleted_remaps_the_pivot_fields_on_refresh_as_excel_does()
{
    let mut failures = Vec::new();
    for &(id, table, change, first, count) in COLUMN_EDITS {
        let want = excel(id);
        let mut book = open(if table { BASE_TABLE } else { BASE_RANGE });
        let src = sheet(&book, "Src");
        let change = if change == 'i' {
            AxisChange::Insert
        } else {
            AxisChange::Delete
        };
        let receipt = book.dispatch(SkinIntent::EditAxis(
            AxisEdit::new(src, Axis::Columns, change, first, count).unwrap(),
        ));
        if !receipt.accepted() {
            failures.push(format!(
                "{id}: Excel accepted, DNA Calc refused: {receipt:?}"
            ));
            continue;
        }
        if pivot_now(&book) != want.pivots[1] {
            failures.push(format!(
                "{id}: after the edit want {} got {}",
                want.pivots[1],
                pivot_now(&book)
            ));
            continue;
        }
        if table {
            let t = &book.host().model().definitions().tables()[0];
            let now = format!("{}={}", t.name, a1(t.area));
            if now != want.tables[1] {
                failures.push(format!("{id}: the table want {} got {now}", want.tables[1]));
                continue;
            }
        }
        if let Err(why) = refresh(&mut book) {
            failures.push(format!(
                "{id}: refresh refused ({why}); Excel gave {}",
                want.pivots[2]
            ));
            continue;
        }
        let after = pivot_now(&book);
        if after != want.pivots[2] {
            failures.push(format!(
                "{id}: after the refresh want {} got {after}",
                want.pivots[2]
            ));
            continue;
        }
        let area = area_on(&want.pivots[2], sheet(&book, "Out"));
        let (dna, excel) = (dna_cells(&book, area), excel_cells(id, area));
        if dna != excel {
            failures.push(format!(
                "{id}: refreshed cells differ\n  dna   {dna:?}\n  excel {excel:?}"
            ));
        }
        // The save a person would make reopens to the same pivot and cells.
        let mut saved = Vec::new();
        match book.save(&SavePolicy::default(), &mut saved) {
            Ok(_) => {
                if let Some(folder) =
                    std::env::var_os("DNACALC_PIVOT_SAVES").map(std::path::PathBuf::from)
                {
                    std::fs::create_dir_all(&folder).unwrap();
                    std::fs::write(folder.join(format!("p8-{id}.xlsx")), &saved).unwrap();
                }
                let reopened = open(&saved);
                if pivot_now(&reopened) != after {
                    failures.push(format!(
                        "{id}: reopened {} want {after}",
                        pivot_now(&reopened)
                    ));
                } else if dna_cells(&reopened, area) != excel {
                    failures.push(format!("{id}: reopened cells differ"));
                }
            }
            Err(why) => failures.push(format!("{id}: save refused: {why:?}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} scenarios differ:\n{}",
        failures.len(),
        COLUMN_EDITS.len(),
        failures.join("\n")
    );
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_16__a_source_that_leaves_no_value_field_refreshes_to_the_one_cell_error_stub_as_excel_does()
 {
    // src-del-cols-all, src-clear-all, src-del-row-header: the refresh is accepted and the pivot is its top-left cell
    // holding an error; the cells around it stay.
    type Setup = fn(&mut HostSession);
    let cases: [(&str, Setup); 3] = [
        ("src-del-cols-all", |b| {
            let src = sheet(b, "Src");
            assert!(
                b.dispatch(SkinIntent::EditAxis(
                    AxisEdit::new(src, Axis::Columns, AxisChange::Delete, 2, 4).unwrap()
                ))
                .accepted()
            );
        }),
        ("src-clear-all", |b| {
            for row in 2..=14u32 {
                for column in ["B", "C", "D", "E"] {
                    enter(b, "Src", &format!("{column}{row}"), "");
                }
            }
        }),
        ("src-del-row-header", |b| {
            let src = sheet(b, "Src");
            assert!(
                b.dispatch(SkinIntent::EditAxis(
                    AxisEdit::new(src, Axis::Rows, AxisChange::Delete, 2, 1).unwrap()
                ))
                .accepted()
            );
        }),
    ];
    let mut failures = Vec::new();
    for (id, setup) in cases {
        let want = excel(id);
        let mut book = open(BASE_RANGE);
        setup(&mut book);
        if pivot_now(&book) != want.pivots[1] {
            failures.push(format!(
                "{id}: after the edit want {} got {}",
                want.pivots[1],
                pivot_now(&book)
            ));
            continue;
        }
        if let Err(why) = refresh(&mut book) {
            failures.push(format!("{id}: refused where Excel left the stub: {why}"));
            continue;
        }
        if pivot_now(&book) != want.pivots[2] {
            failures.push(format!(
                "{id}: want {} got {}",
                want.pivots[2],
                pivot_now(&book)
            ));
            continue;
        }
        let out = sheet(&book, "Out");
        let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        let (dna, excel) = (dna_cells(&book, area), excel_cells(id, area));
        if dna != excel {
            failures.push(format!(
                "{id}: cells differ\n  dna   {dna:?}\n  excel {excel:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_16__a_source_cut_to_its_header_row_refuses_the_refresh_with_excels_text_and_changes_nothing()
 {
    // src-del-rows-all-data: the range is left as the header row alone.
    let want = excel("src-del-rows-all-data");
    let mut book = open(BASE_RANGE);
    let src = sheet(&book, "Src");
    assert!(
        book.dispatch(SkinIntent::EditAxis(
            AxisEdit::new(src, Axis::Rows, AxisChange::Delete, 3, 12).unwrap()
        ))
        .accepted()
    );
    assert_eq!(pivot_now(&book), want.pivots[1]);
    let before = book.host().revision();
    let why = refresh(&mut book).unwrap_err();
    let first_sentence = "This command requires at least two rows of source data. You cannot use the command on a selection in only one row.";
    assert!(why.contains(first_sentence), "{why}");
    assert_eq!(book.host().revision(), before);
    assert_eq!(pivot_now(&book), want.pivots[2]);
    let out = sheet(&book, "Out");
    let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
    assert_eq!(
        dna_cells(&book, area),
        excel_cells("src-del-rows-all-data", area)
    );
}

// ---- M7: names and saves that M5 took from memory (bead dc-8wp, tests/fixtures/pivot/m7-names) ----

/// `Field1|Field2|...` the cache's field names, as the m7 capture lists a pivot's fields.
fn cache_field_names(book: &HostSession) -> String {
    let state = book.host().model().definitions().pivots();
    let table = state.tables().next().expect("a pivot");
    state.caches.caches[&table.cache_id]
        .fields
        .iter()
        .map(|f| f.name.clone())
        .collect::<Vec<_>>()
        .join("|")
}

#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set.
fn dc_8wp_16__a_blank_source_header_is_the_field_named_by_its_position_as_excel_names_it() {
    // Excel (16.0.20527, m7-names hdr-*): a pivot over a range whose header cell is blank names that field
    // `Field` and the column's position in the range, not `Column<n>`; a space is a name, a number is its text, and a
    // header that repeats a name is that name with 2.
    type Act = fn(&mut HostSession);
    let cases: [(&str, Act); 7] = [
        ("hdr-blank-unused-last", |b| enter(b, "Src", "E2", "")),
        ("hdr-blank-used-product", |b| enter(b, "Src", "C2", "")),
        ("hdr-blank-first", |b| enter(b, "Src", "B2", "")),
        ("hdr-blank-then-column-before", |b| {
            enter(b, "Src", "E2", "");
            let src = sheet(b, "Src");
            assert!(
                b.dispatch(SkinIntent::EditAxis(
                    AxisEdit::new(src, Axis::Columns, AxisChange::Insert, 1, 1).unwrap()
                ))
                .accepted()
            );
        }),
        ("hdr-space", |b| enter(b, "Src", "E2", " ")),
        ("hdr-number", |b| enter(b, "Src", "E2", "42")),
        ("hdr-duplicate-name", |b| enter(b, "Src", "E2", "Region")),
    ];
    let mut failures = Vec::new();
    for (id, act) in cases {
        let want = excel_in(M7_NAMES, id);
        let mut book = open(BASE_RANGE);
        act(&mut book);
        if let Err(why) = refresh(&mut book) {
            failures.push(format!(
                "{id}: refresh refused ({why}); Excel gave {}",
                want.pivots[2]
            ));
            continue;
        }
        let now = format!("{}@{}", pivot_now(&book), cache_field_names(&book));
        if now != want.pivots[2] {
            failures.push(format!("{id}: want {} got {now}", want.pivots[2]));
            continue;
        }
        let area = area_on(&want.pivots[2], sheet(&book, "Out"));
        let (dna, excel) = (
            dna_cells(&book, area),
            excel_cells_in(M7_CELLS, id, "2", area),
        );
        if dna != excel {
            failures.push(format!(
                "{id}: cells differ\n  dna   {dna:?}\n  excel {excel:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set.
fn dc_8wp_16__a_source_that_loses_its_value_fields_keeps_the_captured_labels() {
    type Act = fn(&mut HostSession);
    let cases: [(&str, bool, Act); 5] = [
        ("stub-delete-value-column", false, |b| {
            let src = sheet(b, "Src");
            assert!(
                b.dispatch(SkinIntent::EditAxis(
                    AxisEdit::new(src, Axis::Columns, AxisChange::Delete, 4, 1).unwrap()
                ))
                .accepted()
            );
        }),
        ("stub-rename-value-header", false, |b| {
            enter(b, "Src", "D2", "Total")
        }),
        ("stub-table-delete-value-column", true, |b| {
            let src = sheet(b, "Src");
            assert!(
                b.dispatch(SkinIntent::EditAxis(
                    AxisEdit::new(src, Axis::Columns, AxisChange::Delete, 4, 1).unwrap()
                ))
                .accepted()
            );
        }),
        ("hdr-blank-used-amount", false, |b| {
            enter(b, "Src", "D2", "")
        }),
        ("hdr-blank-two", false, |b| {
            enter(b, "Src", "D2", "");
            enter(b, "Src", "E2", "");
        }),
    ];
    let mut matched = 0;
    let mut failures = Vec::new();
    for (id, table, act) in cases {
        let want = excel_in(M7_NAMES, id);
        let mut book = open(if table { BASE_TABLE } else { BASE_RANGE });
        act(&mut book);
        if let Err(why) = refresh(&mut book) {
            failures.push(format!("{id}: {why}"));
            continue;
        }
        let check = |book: &HostSession, stage: usize| {
            let out = sheet(book, "Out");
            let area = GridArea::new(at(out, "C4"), at(out, "H9")).unwrap();
            assert_eq!(
                format!("{}@{}", pivot_now(book), cache_field_names(book)),
                want.pivots[stage],
                "{id} stage {stage}"
            );
            assert_eq!(
                dna_cells(book, area),
                excel_cells_in(M7_CELLS, id, "2", area),
                "{id} stage {stage}"
            );
            // The five Excel saves in pivot-m7-20261109 use the same field and axis layout.
            let pivot = book
                .host()
                .model()
                .definitions()
                .pivots()
                .tables()
                .next()
                .unwrap();
            assert!(pivot.data_fields.is_empty(), "{id} stage {stage}");
            assert_eq!(pivot.row_fields, [0]);
            assert_eq!(pivot.column_fields, [1]);
            for (name, offset) in [
                ("firstHeaderRow", "1"),
                ("firstDataRow", "2"),
                ("firstDataCol", "1"),
            ] {
                assert_eq!(pivot.location[name], offset, "{id} stage {stage}");
            }
            for (items, labels) in [(&pivot.row_items, 3), (&pivot.col_items, 4)] {
                assert_eq!(items.len(), labels + 1);
                for (index, item) in items[..labels].iter().enumerate() {
                    assert_eq!((item.kind.as_str(), item.repeat), ("data", 0));
                    assert_eq!(item.indexes, [index as u32]);
                }
                assert_eq!(items[labels].kind, "grand");
            }
        };
        check(&book, 2);
        let mut saved = Vec::new();
        book.save(&SavePolicy::default(), &mut saved).unwrap();
        if let Some(folder) = std::env::var_os("DNACALC_PIVOT_SAVES").map(std::path::PathBuf::from)
        {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("m7-{id}.xlsx")), &saved).unwrap();
        }
        let mut reopened = open(&saved);
        check(&reopened, 3);
        refresh(&mut reopened).unwrap();
        check(&reopened, 4);
        matched += 1;
    }
    println!("M7 labels-only scenarios: {matched}/5 match");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set.
fn dc_8wp_16__a_source_that_loses_every_field_gives_the_empty_pivot_frame_unless_cells_are_in_the_way()
 {
    // Excel (m7-names stub-clear-source, stub-delete-all-columns, markers far away): the pivot has no field left and
    // is the frame C4:E21 of empty cells. The M5 scenarios src-clear-all and src-del-cols-all had markers in the
    // frame, which is why Excel gave one error cell there (tested above).
    type Act = fn(&mut HostSession);
    let cases: [(&str, Act); 2] = [
        ("stub-clear-source", |b| {
            for row in 2..=14u32 {
                for column in ["B", "C", "D", "E"] {
                    enter(b, "Src", &format!("{column}{row}"), "");
                }
            }
        }),
        ("stub-delete-all-columns", |b| {
            let src = sheet(b, "Src");
            assert!(
                b.dispatch(SkinIntent::EditAxis(
                    AxisEdit::new(src, Axis::Columns, AxisChange::Delete, 2, 4).unwrap()
                ))
                .accepted()
            );
        }),
    ];
    for (id, act) in cases {
        let want = excel_in(M7_NAMES, id);
        let mut book = open(BASE_RANGE);
        // The m7 start workbook has its markers far from the pivot.
        for marker in ["C2", "B5", "J5", "C12"] {
            enter(&mut book, "Out", marker, "");
        }
        enter(&mut book, "Out", "A60", "m-far-below");
        enter(&mut book, "Out", "Z5", "m-far-right");
        act(&mut book);
        refresh(&mut book).unwrap_or_else(|why| panic!("{id}: {why}"));
        let now = format!("{}@{}", pivot_now(&book), cache_field_names(&book));
        assert_eq!(now, want.pivots[2], "{id}");
        let table = book
            .host()
            .model()
            .definitions()
            .pivots()
            .tables()
            .next()
            .unwrap()
            .clone();
        assert!(!table.collapsed, "{id}");
        assert_eq!(a1(table.area), "C4:E21", "{id}");
        let out = sheet(&book, "Out");
        let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        assert_eq!(
            dna_cells(&book, area),
            excel_cells_in(M7_CELLS, id, "2", area),
            "{id}"
        );
        // The frame saves, and the file reopens to the same empty pivot.
        let mut saved = Vec::new();
        book.save(&SavePolicy::default(), &mut saved)
            .unwrap_or_else(|why| panic!("{id}: {why:?}"));
        if let Some(folder) = std::env::var_os("DNACALC_PIVOT_SAVES").map(std::path::PathBuf::from)
        {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("m7-{id}.xlsx")), &saved).unwrap();
        }
        let again = open(&saved);
        assert_eq!(
            format!("{}@{}", pivot_now(&again), cache_field_names(&again)),
            want.pivots[2],
            "{id}: reopened"
        );
    }
}

#[test]
/// Native-only: reads the m7 capture of the collapsed pivot's corner.
fn dc_8wp_16__the_collapsed_corner_is_spill_live_and_reopened_and_value_in_the_file_as_excel_has_it()
 {
    // m7-names corners.tsv: in every stage of every collapsed scenario (built, refreshed, saved and reopened,
    // reopened and refreshed) the corner reads Value2 -2146826243 (2045, #SPILL!), Text and Formula "#SPILL!". The
    // `#VALUE!` the UI28 capture holds for it is how Excel's file spells the corner (`t="e"`, `<v>#VALUE!</v>` and
    // `vm`, with the value metadata of an `_error` rich value), which the UI28 comparison reads.
    let mut collapsed = 0;
    for line in M7_CORNERS.lines().skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        if !f[0].starts_with("col-") || f[6] != "#SPILL!" {
            continue;
        }
        collapsed += 1;
        assert_eq!(
            (f[3], f[4], f[5]),
            ("e", "-2146826243", "#SPILL!"),
            "{line}"
        );
    }
    assert!(collapsed >= 20, "{collapsed}");
}

/// `TblSrc=B2:F14=Region|Product|...` the first table of the workbook, as the m7 capture lists a table.
fn table_now(book: &HostSession) -> String {
    let t = &book.host().model().definitions().tables()[0];
    format!("{}={}={}", t.name, a1(t.area), t.columns.join("|"))
}

#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set.
fn dc_8wp_16__a_column_inserted_into_a_table_is_named_after_its_left_neighbour_as_excel_names_it() {
    // m7-names tbl-col-sheet-insert-*: Excel names the column `Column<n>` after the column on its left; the
    // pivot over the table takes the name at its next refresh. (The naming rule over more neighbours is tested
    // on the rule itself, calc-doc-model's table_names, from the same capture.)
    let cases: [(&str, &[u32]); 2] = [
        ("tbl-col-sheet-insert-inside", &[4]),
        ("tbl-col-sheet-insert-first", &[3, 3]),
    ];
    for (id, inserts) in cases {
        let want = excel_in(M7_NAMES, id);
        let mut book = open(BASE_TABLE);
        let src = sheet(&book, "Src");
        for column in inserts {
            let receipt = book.dispatch(SkinIntent::EditAxis(
                AxisEdit::new(src, Axis::Columns, AxisChange::Insert, *column, 1).unwrap(),
            ));
            assert!(receipt.accepted(), "{id}: {receipt:?}");
        }
        assert_eq!(table_now(&book), want.tables[1], "{id}: after the edit");
        refresh(&mut book).unwrap_or_else(|why| panic!("{id}: {why}"));
        assert_eq!(
            format!("{}@{}", pivot_now(&book), cache_field_names(&book)),
            want.pivots[2],
            "{id}: refreshed"
        );
    }
}

#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set.
fn dc_8wp_16__blank_headers_of_a_new_table_take_the_smallest_free_column_numbers() {
    // Excel names a cleared table header `Column` and the smallest number no other header has, in column order
    // (m7-names hdr-table-*, tbln-blank-*; the rule itself is tested in calc-doc-model's table_names). Creating a
    // table over blank headers was not captured: it follows the same rule here, and was `Column<position>`.
    let mut book = open(BASE_RANGE);
    for (cell, text) in [
        ("G5", "a"),
        ("H5", ""),
        ("I5", "Column1"),
        ("J5", ""),
        ("G6", "1"),
        ("H6", "2"),
        ("I6", "3"),
        ("J6", "4"),
    ] {
        enter(&mut book, "Src", cell, text);
    }
    let src = sheet(&book, "Src");
    let area = GridArea::new(at(src, "G5"), at(src, "J6")).unwrap();
    let revision = book.host().revision().get();
    let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Table {
        revision,
        change: calc_host::TableChange::Create {
            area,
            name: "TblNew".into(),
        },
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    let table = book
        .host()
        .model()
        .definitions()
        .tables()
        .iter()
        .find(|t| t.name == "TblNew")
        .unwrap()
        .clone();
    assert_eq!(table.columns.join("|"), "a|Column2|Column1|Column3");
}

/// The `lay-*` scenarios of M5 (pivot-job.ps1 kind m5, mode `rangeclean`: markers only at A1, A60 and Z5): a layout
/// change on a pivot whose source may have been edited without a refresh. Fields: Region 0, Product 1, Amount 2,
/// Units 3. (scenario, source edits before the change, rows, columns, report filters).
type LayoutCase = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [i32],
    &'static [i32],
    &'static [u32],
);
const LAYOUTS: &[LayoutCase] = &[
    ("lay-swap-axes-clean", &[], &[1], &[0], &[]),
    (
        "lay-swap-axes-after-source-edit",
        &[("D3", "99999"), ("C4", "Zeta")],
        &[1],
        &[0],
        &[],
    ),
    (
        "lay-move-position-after-source-edit",
        &[("D3", "99999")],
        &[1, 0],
        &[],
        &[],
    ),
    (
        "lay-hide-column-after-source-edit",
        &[("D3", "99999")],
        &[0],
        &[],
        &[],
    ),
    (
        "lay-new-item-visible-after-source-edit",
        &[("B3", "West")],
        &[0, 1],
        &[],
        &[],
    ),
    ("lay-clean-two-rows", &[], &[0, 1], &[], &[]),
    (
        "lay-clean-products-to-rows-regions-to-cols",
        &[],
        &[1],
        &[0],
        &[],
    ),
    ("lay-clean-hide-product", &[], &[0], &[], &[]),
    ("lay-clean-hide-region", &[], &[], &[1], &[]),
    ("lay-clean-add-units-column", &[], &[0], &[1, 3], &[]),
    (
        "lay-clean-source-edit-then-two-rows",
        &[("E3", "1000"), ("D4", "West")],
        &[0, 1],
        &[],
        &[],
    ),
    // Product to the report filter (Orientation 3): it shows (All) two rows above the table.
    ("lay-clean-page-product", &[], &[0], &[], &[1]),
    (
        "lay-page-field-after-source-edit",
        &[("D3", "99999")],
        &[0],
        &[],
        &[1],
    ),
];

/// The pivot table and cache definition parts of the workbook Excel saved after the scenario's refresh
/// (`pivot-fixtures.py parts`).
fn excel_saved_part(id: &str) -> Option<(&'static str, &'static str)> {
    macro_rules! saved {
        ($($name:literal),* $(,)?) => {
            match id {
                $($name => Some((
                    include_str!(concat!("fixtures/pivot/m5-structure/saved/", $name, ".pivotTable1.xml")),
                    include_str!(concat!("fixtures/pivot/m5-structure/saved/", $name, ".pivotCacheDefinition1.xml")),
                )),)*
                _ => None,
            }
        };
    }
    saved!(
        "out-del-cells-partial-up",
        "out-ins-cells-partial-down",
        "lay-add-data-after-source-edit",
        "lay-clean-add-data",
        "lay-clean-add-units-column",
        "lay-clean-hide-product",
        "lay-clean-hide-region",
        "lay-clean-page-product",
        "lay-clean-products-to-rows-regions-to-cols",
        "lay-clean-source-edit-then-two-rows",
        "lay-clean-two-rows",
        "lay-data-to-row-after-source-edit",
        "lay-hide-column-after-source-edit",
        "lay-move-position-after-source-edit",
        "lay-new-item-visible-after-source-edit",
        "lay-page-field-after-source-edit",
        "lay-swap-axes-after-source-edit",
        "lay-swap-axes-clean",
    )
}

/// The start tags of an XML text in document order: (element path above it, local name, attributes without namespace
/// declarations).
fn xml_tags(xml: &str) -> Vec<(Vec<String>, String, BTreeMap<String, String>)> {
    let mut tags = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut rest = xml;
    while let Some(open) = rest.find('<') {
        let close = rest[open..].find('>').expect("a closed tag") + open;
        let tag = &rest[open + 1..close];
        rest = &rest[close + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            let name = name.rsplit(':').next().unwrap().trim();
            assert_eq!(path.pop().as_deref(), Some(name), "balanced tags");
            continue;
        }
        let empty = tag.ends_with('/');
        let tag = tag.trim_end_matches('/');
        let (name, attributes) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let name = name.rsplit(':').next().unwrap().to_owned();
        let mut pairs = BTreeMap::new();
        let mut text = attributes;
        while let Some(eq) = text.find("=\"") {
            let key = text[..eq].trim();
            let end = text[eq + 2..].find('"').unwrap() + eq + 2;
            if key != "xmlns" && !key.starts_with("xmlns:") {
                pairs.insert(key.to_owned(), text[eq + 2..end].to_owned());
            }
            text = &text[end + 1..];
        }
        tags.push((path.clone(), name.clone(), pairs));
        if !empty {
            path.push(name);
        }
    }
    tags
}

/// The layout a pivot table part records, one line per element in document order: its location, fields, axes, axis
/// items, report filters and value fields with their attributes (an omitted `x@v`, `i@r` or `i@i` written as its
/// default). A pivot field item names its cache item by value, from the cache definition, so the comparison does not
/// depend on the order of the cache's shared items. Everything else in the part (style, extensions, root attributes)
/// is left out: this compares the saved layout, not the bytes.
fn saved_layout(table: &str, cache: &str) -> Vec<String> {
    const CONTAINERS: [&str; 8] = [
        "location",
        "pivotFields",
        "rowFields",
        "rowItems",
        "colFields",
        "colItems",
        "pageFields",
        "dataFields",
    ];
    let mut shared: Vec<Vec<String>> = Vec::new();
    for (path, name, attributes) in xml_tags(cache) {
        if name == "cacheField" {
            shared.push(Vec::new());
        } else if path.last().map(String::as_str) == Some("sharedItems") {
            let value = attributes.get("v").cloned().unwrap_or_default();
            shared.last_mut().unwrap().push(format!("{name}:{value}"));
        }
    }
    let mut lines = Vec::new();
    let mut field = 0usize;
    for (path, name, mut pairs) in xml_tags(table) {
        let inside = path.len() >= 2 && CONTAINERS.contains(&path[1].as_str())
            || path.len() == 1 && CONTAINERS.contains(&name.as_str());
        if !inside {
            continue;
        }
        match name.as_str() {
            "pivotField" if path.len() == 2 => field += 1,
            "item" => {
                if let Some(x) = pairs.get("x").and_then(|x| x.parse::<usize>().ok()) {
                    let value = shared
                        .get(field - 1)
                        .and_then(|items| items.get(x))
                        .cloned()
                        .unwrap_or_else(|| format!("?{x}"));
                    pairs.insert("x".into(), value);
                }
            }
            "x" => {
                pairs.entry("v".into()).or_insert_with(|| "0".into());
            }
            "i" => {
                for key in ["r", "i"] {
                    if pairs.get(key).map(String::as_str) == Some("0") {
                        pairs.remove(key);
                    }
                }
            }
            _ => {}
        }
        let attributes: Vec<String> = pairs.iter().map(|(k, v)| format!("{k}={v}")).collect();
        lines.push(format!(
            "{}/{name} {}",
            path[1..].join("/"),
            attributes.join(" ")
        ));
    }
    lines
}

/// The calculated items a cache definition part records, one line per element under `calculatedItems` in document
/// order with its attributes, after the cache's formula items (`sharedItems` entries flagged `f`) by value.
fn saved_calculated_items(cache: &str) -> Vec<String> {
    xml_tags(cache)
        .into_iter()
        .filter(|(path, name, attributes)| {
            name == "calculatedItems"
                || path.iter().any(|p| p == "calculatedItems")
                || path.last().map(String::as_str) == Some("sharedItems") && attributes.contains_key("f")
        })
        .map(|(path, name, attributes)| {
            let pairs: Vec<String> = attributes.iter().map(|(k, v)| format!("{k}={v}")).collect();
            format!("{}/{name} {}", path[1..].join("/"), pairs.join(" "))
        })
        .collect()
}

/// The base workbook as the `rangeclean` mode built it: the markers near the output are elsewhere.
fn open_clean() -> HostSession {
    let mut book = open(BASE_RANGE);
    for address in ["C2", "B5", "J5", "C12"] {
        enter(&mut book, "Out", address, "");
    }
    enter(&mut book, "Out", "A60", "m-far-below");
    enter(&mut book, "Out", "Z5", "m-far-right");
    book
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_15__a_column_typed_beside_a_range_source_is_no_pivot_field() {
    // lay-source-column-added (rangeclean): `Extra` and 1 typed into Src!F2:F3, beside the source Src!B2:E14; Excel
    // has no such pivot field (`PivotFields("Extra")` fails), and its refresh keeps the range and the output.
    let id = "lay-source-column-added";
    let want = excel(id);
    assert!(want.act.contains("PivotFields"), "{}", want.act);
    let mut book = open_clean();
    enter(&mut book, "Src", "F2", "Extra");
    enter(&mut book, "Src", "F3", "1");
    let out = sheet(&book, "Out");
    let part = book.host().model().definitions().pivots().tables().next().unwrap().part.clone();
    let revision = book.host().revision();
    let receipt = book.dispatch(SkinIntent::Command(
        calc_host::WorkbookCommand::PivotSetLayout {
            sheet: out,
            revision: revision.get(),
            part,
            rows: vec![0, 4],
            columns: vec![1],
            pages: vec![],
            values: None,
        },
    ));
    assert!(!receipt.accepted(), "{receipt:?}");
    assert_eq!(book.host().revision(), revision);
    let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
    assert_eq!(pivot_now(&book), want.pivots[1]);
    assert_eq!(dna_cells(&book, area), excel_cells_at(id, "1", area));
    refresh(&mut book).unwrap();
    assert_eq!(pivot_now(&book), want.pivots[2]);
    assert_eq!(dna_cells(&book, area), excel_cells_at(id, "2", area));
}

/// Value fields as the job's Add-Data made them (`AddDataField(field, caption, xlSum)`): (the position of the value
/// field kept, source field, aggregation, caption).
type Values = &'static [(Option<u32>, u32, &'static str, &'static str)];
const SUM_AMOUNT_AND_UNITS: Values = &[
    (Some(0), 2, "sum", "Sum Amount"),
    (None, 3, "sum", "Sum Units"),
];
/// The `lay-*` scenarios that add a value field: Values go last on the columns, or onto the rows
/// (`DataPivotField.Orientation = 1`). (scenario, source edits, rows, columns, value fields).
#[allow(clippy::type_complexity)]
const VALUE_LAYOUTS: &[(&str, &[(&str, &str)], &[i32], &[i32], Values)] = &[
    (
        "lay-clean-add-data",
        &[],
        &[0],
        &[1, -2],
        SUM_AMOUNT_AND_UNITS,
    ),
    (
        "lay-add-data-after-source-edit",
        &[("D3", "99999")],
        &[0],
        &[1, -2],
        SUM_AMOUNT_AND_UNITS,
    ),
    (
        "lay-data-to-row-after-source-edit",
        &[("D3", "99999")],
        &[0, -2],
        &[1],
        SUM_AMOUNT_AND_UNITS,
    ),
];

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_15__layout_changes_on_an_unrefreshed_pivot_follow_excel() {
    let mut failures = Vec::new();
    let cases = LAYOUTS
        .iter()
        .map(|&(id, edits, rows, columns, pages)| (id, edits, rows, columns, pages, None))
        .chain(
            VALUE_LAYOUTS
                .iter()
                .map(|&(id, edits, rows, columns, values)| {
                    (id, edits, rows, columns, &[][..], Some(values))
                }),
        )
        .collect::<Vec<_>>();
    for (id, source_edits, rows, columns, pages, values) in &cases {
        let values = values.map(|values| {
            values
                .iter()
                .map(
                    |&(existing, field, subtotal, caption)| calc_host::PivotValueField {
                        existing,
                        field,
                        subtotal: subtotal.into(),
                        caption: caption.into(),
                    },
                )
                .collect()
        });
        let want = excel(id);
        let mut book = open_clean();
        for (address, text) in *source_edits {
            enter(&mut book, "Src", address, text);
        }
        let out = sheet(&book, "Out");
        let sheet_area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        if let Err(why) = set_layout_full(
            &mut book,
            rows.to_vec(),
            columns.to_vec(),
            pages.to_vec(),
            values,
        ) {
            failures.push(format!(
                "{id}: refused where Excel changed the layout: {why}"
            ));
            continue;
        }
        for stage in [1, 2] {
            if stage == 2 {
                if let Err(why) = refresh(&mut book) {
                    failures.push(format!("{id}: refresh refused: {why}"));
                    break;
                }
            }
            if pivot_now(&book) != want.pivots[stage] {
                failures.push(format!(
                    "{id} stage {stage}: want {} got {}",
                    want.pivots[stage],
                    pivot_now(&book)
                ));
                break;
            }
            let (dna, excel) = (
                dna_cells(&book, sheet_area),
                excel_cells_at(id, &stage.to_string(), sheet_area),
            );
            if dna != excel {
                let differ: Vec<String> = excel
                    .keys()
                    .chain(dna.keys())
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .filter(|a| dna.get(*a) != excel.get(*a))
                    .map(|a| format!("{a}: dna {:?} excel {:?}", dna.get(a), excel.get(a)))
                    .collect();
                failures.push(format!("{id} stage {stage}: {}", differ.join("; ")));
                break;
            }
            if stage == 2 {
                // Stage 3: saved and reopened, the pivot and its cells are as Excel's own save holds them.
                let mut saved = Vec::new();
                if let Err(why) = book.save(&SavePolicy::default(), &mut saved) {
                    failures.push(format!("{id}: save refused: {why:?}"));
                    break;
                }
                if let Some(folder) =
                    std::env::var_os("DNACALC_PIVOT_SAVES").map(std::path::PathBuf::from)
                {
                    std::fs::create_dir_all(&folder).unwrap();
                    std::fs::write(folder.join(format!("p7-{id}.xlsx")), &saved).unwrap();
                }
                if let Some((table, cache)) = excel_saved_part(id) {
                    let (dna, excel) = (
                        saved_layout(
                            &pivot_part(&saved),
                            &package_part(&saved, "xl/pivotCache/pivotCacheDefinition1.xml"),
                        ),
                        saved_layout(table, cache),
                    );
                    if dna != excel {
                        let first = dna.iter().zip(&excel).position(|(a, b)| a != b);
                        let at = first.unwrap_or(dna.len().min(excel.len()));
                        failures.push(format!(
                            "{id} saved part differs at line {at} of {}/{}: DNA {:?}, Excel {:?}",
                            dna.len(),
                            excel.len(),
                            &dna[at..(at + 4).min(dna.len())],
                            &excel[at..(at + 4).min(excel.len())]
                        ));
                    }
                }
                let reopened = open(&saved);
                if pivot_now(&reopened) != want.pivots[3] {
                    failures.push(format!(
                        "{id} reopened: want {} got {}",
                        want.pivots[3],
                        pivot_now(&reopened)
                    ));
                } else if dna_cells(&reopened, sheet_area) != excel {
                    failures.push(format!("{id} reopened: cells differ"));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_15__a_value_field_added_to_a_collapsed_pivot_keeps_it_collapsed() {
    // m7 col-collapsed-edit-field: a blocker in C14, Product to the rows (the pivot takes one cell), then a second
    // value field `Sum Units` (Values go to the columns). Excel keeps the one cell and the fields, refreshed too.
    let id = "col-collapsed-edit-field";
    let want = excel_in(M7_NAMES, id);
    let mut book = open_clean();
    enter(&mut book, "Out", "C14", "blocker-C14");
    set_layout(&mut book, vec![0, 1], vec![]).unwrap();
    assert_eq!(pivot_now(&book), "m5@C4@Src!R2C2:R14C5");
    let values = vec![
        calc_host::PivotValueField {
            existing: Some(0),
            field: 2,
            subtotal: "sum".into(),
            caption: "Sum Amount".into(),
        },
        calc_host::PivotValueField {
            existing: None,
            field: 3,
            subtotal: "sum".into(),
            caption: "Sum Units".into(),
        },
    ];
    set_layout_full(&mut book, vec![0, 1], vec![-2], vec![], Some(values)).unwrap();
    let table = book
        .host()
        .model()
        .definitions()
        .pivots()
        .tables()
        .next()
        .unwrap()
        .clone();
    assert!(table.collapsed);
    assert_eq!(table.data_fields.len(), 2);
    refresh(&mut book).unwrap();
    // names.tsv spells a pivot as name@range@source@fields; the fields list now ends with Values.
    let mut fields = want.pivots[2].split('@');
    assert_eq!(
        format!(
            "{}@{}@{}",
            fields.next().unwrap(),
            fields.next().unwrap(),
            fields.next().unwrap()
        ),
        pivot_now(&book)
    );
    let out = sheet(&book, "Out");
    let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
    assert_eq!(
        dna_cells(&book, area),
        excel_cells_in(M7_CELLS, id, "2", area)
    );
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved).unwrap();
    let reopened = open(&saved);
    assert_eq!(pivot_now(&reopened), "m5@C4@Src!R2C2:R14C5");
    assert_eq!(
        reopened
            .host()
            .model()
            .definitions()
            .pivots()
            .tables()
            .next()
            .unwrap()
            .data_fields
            .len(),
        2
    );
}

/// Every pivot of the workbook as Excel's scenarios spell them, in name order.
fn pivots_now(book: &HostSession) -> Vec<String> {
    let state = book.host().model().definitions().pivots();
    let mut all: Vec<String> = state
        .tables()
        .map(|table| {
            format!(
                "{}@{}",
                table.name.trim_start_matches("pvt_"),
                a1(table.area)
            )
        })
        .collect();
    all.sort();
    all
}
/// Excel's `name@range@source` list of a scenario stage as `name@range`, in name order.
fn excel_pivots(stage: &str) -> Vec<String> {
    let mut all: Vec<String> = stage
        .split(';')
        .map(|pivot| pivot.split('@').take(2).collect::<Vec<_>>().join("@"))
        .collect();
    all.sort();
    all
}
fn move_pivot(book: &mut HostSession, name: &str, destination: &str) -> Result<(), String> {
    let (sheet, part) = {
        let state = book.host().model().definitions().pivots();
        let table = state.tables().find(|t| t.name == name).unwrap();
        (table.area.sheet(), table.part.clone())
    };
    let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::PivotMove {
        sheet,
        revision: book.host().revision().get(),
        part,
        destination: destination.into(),
    }));
    if receipt.accepted() {
        Ok(())
    } else {
        Err(format!("{:?}", receipt.error))
    }
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_16__moving_a_pivot_with_location_follows_excel() {
    // PivotTable.Location (Move PivotTable) on pvt_m5 at C4:H9: into free cells the pivot is drawn whole at its new
    // first cell and the old cells are emptied; onto nonblank cells it takes one cell holding #SPILL!; onto another
    // pivot Excel refuses with its text and nothing changes (m5 ovl-move-location-*, m7 col-move-location).
    let mut failures = Vec::new();
    for (id, clean, blocker) in [
        ("ovl-move-location-free", false, None),
        ("ovl-move-location-onto-nonblank", false, Some("M5")),
        ("col-move-location", true, Some("M5")),
    ] {
        let m7 = id.starts_with("col-");
        let want = if m7 {
            excel_in(M7_NAMES, id)
        } else {
            excel(id)
        };
        let mut book = if clean {
            open_clean()
        } else {
            open(BASE_RANGE)
        };
        if let Some(address) = blocker {
            enter(&mut book, "Out", address, &format!("blocker-{address}"));
        }
        let destination = if id.ends_with("free") {
            "Out!$M$20"
        } else {
            "Out!$M$4"
        };
        if let Err(why) = move_pivot(&mut book, "pvt_m5", destination) {
            failures.push(format!("{id}: refused where Excel moved the pivot: {why}"));
            continue;
        }
        let out = sheet(&book, "Out");
        let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        for stage in [1usize, 2] {
            if stage == 2 {
                if let Err(why) = refresh(&mut book) {
                    failures.push(format!("{id}: refresh refused: {why}"));
                    break;
                }
            }
            if pivots_now(&book) != excel_pivots(&want.pivots[stage]) {
                failures.push(format!(
                    "{id} stage {stage}: want {} got {:?}",
                    want.pivots[stage],
                    pivots_now(&book)
                ));
                break;
            }
            // M7 keeps the cells of stage 2 only.
            if m7 && stage == 1 {
                continue;
            }
            let (dna, excel) = (
                dna_cells(&book, area),
                excel_cells_in(
                    if m7 { M7_CELLS } else { CELLS },
                    id,
                    &stage.to_string(),
                    area,
                ),
            );
            if dna != excel {
                failures.push(format!(
                    "{id} stage {stage}: dna {dna:?}\n  excel {excel:?}"
                ));
                break;
            }
        }
        let mut saved = Vec::new();
        match book.save(&SavePolicy::default(), &mut saved) {
            Ok(_) => {
                let reopened = open(&saved);
                if pivots_now(&reopened) != excel_pivots(&want.pivots[3]) {
                    failures.push(format!(
                        "{id} reopened: want {} got {:?}",
                        want.pivots[3],
                        pivots_now(&reopened)
                    ));
                } else if dna_cells(&reopened, area) != dna_cells(&book, area) {
                    failures.push(format!("{id} reopened: cells differ"));
                }
            }
            Err(why) => failures.push(format!("{id}: save refused: {why:?}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of 3 differ:\n{}",
        failures.len(),
        failures.join("\n")
    );

    // ovl-move-location-onto-pivot: a second pivot (Region rows, Sum Units) at M4, then pvt_m5 moved to M4.
    let id = "ovl-move-location-onto-pivot";
    let want = excel(id);
    let mut book = open(BASE_RANGE);
    let (src, out) = (sheet(&book, "Src"), sheet(&book, "Out"));
    let receipt = book.dispatch(SkinIntent::Command(
        calc_host::WorkbookCommand::PivotCreateLayout {
            revision: book.host().revision().get(),
            source: GridArea::new(at(src, "B2"), at(src, "E14")).unwrap(),
            destination: "Out!M4".into(),
            rows: vec![0],
            columns: vec![],
            values: vec![(3, "sum".into())],
            pages: vec![],
        },
    ));
    assert!(receipt.accepted(), "{receipt:?}");
    let (other, other_part) = {
        let state = book.host().model().definitions().pivots();
        let table = state
            .tables()
            .find(|t| t.area.first() == at(out, "M4"))
            .unwrap();
        (table.name.clone(), table.part.clone())
    };
    // The job captioned the value field `Sum Units`.
    let receipt = book.dispatch(SkinIntent::Command(
        calc_host::WorkbookCommand::PivotSetLayout {
            sheet: out,
            revision: book.host().revision().get(),
            part: other_part,
            rows: vec![0],
            columns: vec![],
            pages: vec![],
            values: Some(vec![calc_host::PivotValueField {
                existing: Some(0),
                field: 3,
                subtotal: "sum".into(),
                caption: "Sum Units".into(),
            }]),
        },
    ));
    assert!(receipt.accepted(), "{receipt:?}");
    let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
    let (cells, revision, pivots) = (
        dna_cells(&book, area),
        book.host().revision(),
        pivots_now(&book),
    );
    let why = move_pivot(&mut book, "pvt_m5", "Out!$M$4").unwrap_err();
    // Excel names the pivot in the way: pvt_other there, the created pivot's own name here.
    let text = want.act.replace("pvt_other", &other);
    assert!(
        why.replace("\\\"", "\"").contains(&text),
        "want {text:?}, got {why}"
    );
    assert_eq!(book.host().revision(), revision);
    assert_eq!(pivots_now(&book), pivots);
    assert_eq!(dna_cells(&book, area), cells);
    let excel = excel_cells_at(id, "1", area);
    assert_eq!(cells, excel);
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_16__shifting_cells_beside_a_pivot_or_inside_its_source_follows_excel() {
    // Insert or delete cells with a shift (Range.Insert(xlShiftDown), Range.Delete(xlShiftUp)): beside the output
    // nothing happens to the pivot (out-ins-cells-beside-down); inside the worksheet source over two of its four
    // columns the source reference stays Src!R2C2:R14C5 and the next refresh reads the moved cells, a blank Product
    // among them (src-ins-cells-partial-down, src-del-cells-partial-up: the output grows to C4:I9).
    let mut failures = Vec::new();
    for (id, sheet_name, first, last, insert) in [
        ("out-ins-cells-beside-down", "Out", "I6", "J6", true),
        ("src-ins-cells-partial-down", "Src", "C8", "D8", true),
        ("src-del-cells-partial-up", "Src", "C8", "D8", false),
    ] {
        let want = excel(id);
        let mut book = open(BASE_RANGE);
        let target = sheet(&book, sheet_name);
        let receipt = book.dispatch(SkinIntent::Command(
            calc_host::WorkbookCommand::ShiftCells {
                area: GridArea::new(at(target, first), at(target, last)).unwrap(),
                down: true,
                insert,
                from_after: false,
            },
        ));
        if !receipt.accepted() {
            failures.push(format!(
                "{id}: refused where Excel shifted the cells: {:?}",
                receipt.error
            ));
            continue;
        }
        let out = sheet(&book, "Out");
        let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        for stage in [1usize, 2] {
            if stage == 2 {
                if let Err(why) = refresh(&mut book) {
                    failures.push(format!("{id}: refresh refused: {why}"));
                    break;
                }
            }
            if pivot_now(&book) != want.pivots[stage] {
                failures.push(format!(
                    "{id} stage {stage}: want {} got {}",
                    want.pivots[stage],
                    pivot_now(&book)
                ));
                break;
            }
            let (dna, excel) = (
                dna_cells(&book, area),
                excel_cells_at(id, &stage.to_string(), area),
            );
            if dna != excel {
                failures.push(format!(
                    "{id} stage {stage}: dna {dna:?}\n  excel {excel:?}"
                ));
                break;
            }
        }
        let mut saved = Vec::new();
        match book.save(&SavePolicy::default(), &mut saved) {
            Ok(_) => {
                let reopened = open(&saved);
                if pivot_now(&reopened) != want.pivots[3] {
                    failures.push(format!(
                        "{id} reopened: want {} got {}",
                        want.pivots[3],
                        pivot_now(&reopened)
                    ));
                } else if dna_cells(&reopened, area) != dna_cells(&book, area) {
                    failures.push(format!("{id} reopened: cells differ"));
                }
            }
            Err(why) => failures.push(format!("{id}: save refused: {why:?}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of 3 differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // Shifting C7:D7 (the row label North and the cell right of it) inside the output changes the pivot, not the
    // cells around it (C12 stays): out-del-cells-partial-up (a shift up) hides the item North, its row goes and the
    // totals leave it out; out-ins-cells-partial-down (a shift down) adds the calculated item `Formula1` with no
    // formula before North, its row blank and the totals unchanged. Both hold through a refresh and a reopen, and the
    // saved layout and calculated item are those of Excel's save.
    for (id, insert) in [
        ("out-del-cells-partial-up", false),
        ("out-ins-cells-partial-down", true),
    ] {
        let want = excel(id);
        let mut book = open(BASE_RANGE);
        let out = sheet(&book, "Out");
        let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        let receipt = book.dispatch(SkinIntent::Command(
            calc_host::WorkbookCommand::ShiftCells {
                area: GridArea::new(at(out, "C7"), at(out, "D7")).unwrap(),
                down: true,
                insert,
                from_after: false,
            },
        ));
        assert!(receipt.accepted(), "{id}: {receipt:?}");
        assert_eq!(pivot_now(&book), want.pivots[1], "{id}");
        assert_eq!(
            dna_cells(&book, area),
            excel_cells_at(id, "1", area),
            "{id}"
        );
        refresh(&mut book).unwrap();
        assert_eq!(pivot_now(&book), want.pivots[2], "{id}");
        assert_eq!(
            dna_cells(&book, area),
            excel_cells_at(id, "2", area),
            "{id}"
        );
        let mut saved = Vec::new();
        book.save(&SavePolicy::default(), &mut saved).unwrap();
        if let Some(folder) = std::env::var_os("DNACALC_PIVOT_SAVES").map(std::path::PathBuf::from) {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("p8-{id}.xlsx")), &saved).unwrap();
        }
        let (table, cache) = excel_saved_part(id).unwrap();
        let dna_cache = package_part(&saved, "xl/pivotCache/pivotCacheDefinition1.xml");
        assert_eq!(
            saved_layout(&pivot_part(&saved), &dna_cache),
            saved_layout(table, cache),
            "{id}"
        );
        assert_eq!(
            saved_calculated_items(&dna_cache),
            saved_calculated_items(cache),
            "{id}"
        );
        let mut reopened = open(&saved);
        assert_eq!(pivot_now(&reopened), want.pivots[3], "{id}");
        assert_eq!(
            dna_cells(&reopened, area),
            excel_cells_at(id, "2", area),
            "{id}"
        );
        // Excel's refresh of its reopened save keeps the range (stage 4); its cells were not read.
        refresh(&mut reopened).unwrap();
        assert_eq!(pivot_now(&reopened), want.pivots[4], "{id}");
        assert_eq!(
            dna_cells(&reopened, area),
            excel_cells_at(id, "2", area),
            "{id}"
        );
    }
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set and saves it to a package.
fn dc_8wp_16__writing_and_clearing_pivot_output_cells_follow_excel() {
    // out-set-data-cell: a value typed into a data cell is refused with Excel's text and nothing changes.
    let want = excel("out-set-data-cell");
    let mut book = open(BASE_RANGE);
    let out = sheet(&book, "Out");
    let revision = book.host().revision();
    let receipt = book.dispatch(SkinIntent::EnterCell {
        at: at(out, "D7"),
        text: "1".into(),
    });
    assert!(!receipt.accepted());
    assert!(format!("{receipt:?}").contains(&want.act), "{receipt:?}");
    assert_eq!(book.host().revision(), revision);
    // out-clear-all (Range("C4:H9").Clear) and out-clear-pivot-table (TableRange2.Clear): clearing all of the output
    // removes the pivot; the other cells stay; the save has no pivot table and there is nothing to refresh.
    for id in ["out-clear-all", "out-clear-pivot-table"] {
        let want = excel(id);
        assert_eq!(want.pivots[1], "-", "{id}");
        let mut book = open(BASE_RANGE);
        let out = sheet(&book, "Out");
        let receipt = book.dispatch(SkinIntent::Edit {
            edits: vec![calc_host::CellEdit::Clear {
                area: GridArea::new(at(out, "C4"), at(out, "H9")).unwrap(),
            }],
        });
        assert!(receipt.accepted(), "{id}: {receipt:?}");
        assert_eq!(pivot_now(&book), "-", "{id}");
        // Undo brings the pivot back; redo takes it away again.
        assert!(book.dispatch(SkinIntent::Undo).accepted(), "{id}");
        assert_eq!(pivot_now(&book), "m5@C4:H9@Src!R2C2:R14C5", "{id}: undone");
        assert!(book.dispatch(SkinIntent::Redo).accepted(), "{id}");
        assert_eq!(pivot_now(&book), "-", "{id}: redone");
        let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        assert_eq!(
            dna_cells(&book, area),
            excel_cells_at(id, "1", area),
            "{id}"
        );
        let mut saved = Vec::new();
        book.save(&SavePolicy::default(), &mut saved)
            .unwrap_or_else(|why| panic!("{id}: save refused: {why:?}"));
        assert!(
            !String::from_utf8_lossy(&saved).contains("pivotTables/pivotTable"),
            "{id}: the saved package still names a pivot table part"
        );
        let reopened = open(&saved);
        assert_eq!(pivot_now(&reopened), "-", "{id}: reopened");
        assert_eq!(
            dna_cells(&reopened, area),
            excel_cells_at(id, "1", area),
            "{id}: reopened"
        );
    }
    // A clear of part of the output is not measured: refused, nothing changed.
    let mut book = open(BASE_RANGE);
    let out = sheet(&book, "Out");
    let revision = book.host().revision();
    let receipt = book.dispatch(SkinIntent::Edit {
        edits: vec![calc_host::CellEdit::Clear {
            area: GridArea::new(at(out, "C4"), at(out, "H8")).unwrap(),
        }],
    });
    assert!(!receipt.accepted());
    assert_eq!(book.host().revision(), revision);
}

#[test]
/// Native-only: opens the Excel-saved workbook files of the fixture set.
fn dc_8wp_16__other_pivots_source_edits_and_table_rows_then_refresh_follow_excel() {
    // M5 scenarios the earlier tests did not replay, each an edit then a refresh of pvt_m5, compared on every
    // pivot's range after the edit and after the refresh and on Out!A1:P40 after the refresh.
    type Act = fn(&mut HostSession);
    fn rows(book: &mut HostSession, change: AxisChange, first: u32) {
        let src = sheet(book, "Src");
        assert!(
            book.dispatch(SkinIntent::EditAxis(
                AxisEdit::new(src, Axis::Rows, change, first, 1).unwrap()
            ))
            .accepted()
        );
    }
    fn other(book: &mut HostSession, destination: &str) {
        // pvt_other: Region on the rows, the sum of Units, created over the same source (it takes one cell: the
        // base workbook's markers are in its way).
        let src = sheet(book, "Src");
        let receipt = book.dispatch(SkinIntent::Command(
            calc_host::WorkbookCommand::PivotCreateLayout {
                revision: book.host().revision().get(),
                source: GridArea::new(at(src, "B2"), at(src, "E14")).unwrap(),
                destination: destination.into(),
                rows: vec![0],
                columns: vec![],
                values: vec![(3, "sum".into())],
                pages: vec![],
            },
        ));
        assert!(receipt.accepted(), "{receipt:?}");
    }
    let cases: [(&str, bool, Act); 11] = [
        ("ovl-other-pivot-below", false, |b| {
            other(b, "Out!C11");
            enter(b, "Src", "B14", "West");
        }),
        ("ovl-other-pivot-right", false, |b| {
            other(b, "Out!I4");
            enter(b, "Src", "C14", "Epsilon");
        }),
        ("rng-add-row-below", false, |b| {
            for (address, text) in [
                ("B15", "West"),
                ("C15", "Alpha"),
                ("D15", "500"),
                ("E15", "9"),
            ] {
                enter(b, "Src", address, text);
            }
        }),
        ("src-edit-header", false, |b| enter(b, "Src", "C2", "Item")),
        ("src-edit-value-then-refresh", false, |b| {
            enter(b, "Src", "E3", "1000");
            enter(b, "Src", "D4", "East");
        }),
        ("tbl-del-row-first-data", true, |b| {
            rows(b, AxisChange::Delete, 3)
        }),
        ("tbl-ins-row-first-data", true, |b| {
            rows(b, AxisChange::Insert, 3)
        }),
        ("tbl-ins-row-last", true, |b| {
            rows(b, AxisChange::Insert, 14)
        }),
        ("tbl-del-row-after", true, |b| {
            rows(b, AxisChange::Delete, 15)
        }),
        ("tbl-resize-shrink", true, |b| {
            let src = sheet(b, "Src");
            let part = b.host().model().definitions().tables()[0].part.clone();
            let receipt = b.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Table {
                revision: b.host().revision().get(),
                change: calc_host::TableChange::Resize {
                    part,
                    area: GridArea::new(at(src, "B2"), at(src, "E10")).unwrap(),
                },
            }));
            assert!(receipt.accepted(), "{receipt:?}");
        }),
        ("tbl-rename-header", true, |b| {
            // Excel takes C2 typed as `Item` as the column's new name; DNA Calc's route is the table command.
            let part = b.host().model().definitions().tables()[0].part.clone();
            let receipt = b.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Table {
                revision: b.host().revision().get(),
                change: calc_host::TableChange::RenameColumn {
                    part,
                    column: 3,
                    name: "Item".into(),
                },
            }));
            assert!(receipt.accepted(), "{receipt:?}");
        }),
    ];
    // DNA Calc names the created pivot itself (PivotTable1); the job named it pvt_other.
    let now = |book: &HostSession| {
        let mut all: Vec<String> = pivots_now(book)
            .into_iter()
            .map(|p| p.replace("PivotTable1@", "other@"))
            .collect();
        all.sort();
        all
    };
    let mut failures = Vec::new();
    for (id, table, act) in cases {
        let want = excel(id);
        let mut book = open(if table { BASE_TABLE } else { BASE_RANGE });
        act(&mut book);
        if now(&book) != excel_pivots(&want.pivots[1]) {
            failures.push(format!(
                "{id} after the edit: want {} got {:?}",
                want.pivots[1],
                now(&book)
            ));
            continue;
        }
        if table {
            let tables = book.host().model().definitions().tables();
            let now = format!("{}={}", tables[0].name, a1(tables[0].area));
            if now != want.tables[1] {
                failures.push(format!("{id} table: want {} got {now}", want.tables[1]));
                continue;
            }
        }
        let (sheet_id, part) = {
            let state = book.host().model().definitions().pivots();
            let table = state.tables().find(|t| t.name == "pvt_m5").unwrap();
            (table.area.sheet(), table.part.clone())
        };
        let receipt = book.dispatch(SkinIntent::Command(
            calc_host::WorkbookCommand::PivotRefresh {
                sheet: sheet_id,
                revision: book.host().revision().get(),
                part,
            },
        ));
        if !receipt.accepted() {
            failures.push(format!("{id}: refresh refused: {:?}", receipt.error));
            continue;
        }
        if now(&book) != excel_pivots(&want.pivots[2]) {
            failures.push(format!(
                "{id} refreshed: want {} got {:?}",
                want.pivots[2],
                now(&book)
            ));
            continue;
        }
        let out = sheet(&book, "Out");
        let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        if dna_cells(&book, area) != excel_cells(id, area) {
            failures.push(format!("{id}: refreshed cells differ"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_8wp_16__typing_next_to_a_table_grows_it_and_the_pivot_reads_it_as_excel_does() {
    // Excel's table AutoExpansion (Range.Value2 into the blank row under TblSrc B2:E14, or the column right of
    // it): the table takes the row or column, and the pivot over the table reads it at its next refresh. A column
    // typed into its header cell takes that text; one typed below its header is named after its left neighbour.
    type Cells = &'static [(&'static str, &'static str)];
    let row_below =
        |product: &'static str, region: &'static str| -> [(&'static str, &'static str); 4] {
            [
                ("B15", region),
                ("C15", product),
                ("D15", "500"),
                ("E15", "9"),
            ]
        };
    let west_alpha = row_below("Alpha", "West");
    let north_alpha = row_below("Alpha", "North");
    let west_epsilon = row_below("Epsilon", "West");
    let cases: [(&str, bool, &[(&str, &str)]); 6] = [
        ("tbl-type-below", false, &west_alpha),
        ("tbl-type-below-existing-keys", false, &north_alpha),
        ("tbl-grow-new-product", false, &west_epsilon),
        (
            "tbl-type-right-header",
            false,
            &[("F2", "Extra"), ("F3", "1")] as Cells,
        ),
        ("tbl-col-type-right", true, &[("F3", "x")] as Cells),
        (
            "tbl-col-type-header-right",
            true,
            &[("F2", "Extra")] as Cells,
        ),
    ];
    let mut failures = Vec::new();
    for (id, m7, typed) in cases {
        let want = if m7 {
            excel_in(M7_NAMES, id)
        } else {
            excel(id)
        };
        let mut book = open(BASE_TABLE);
        for (address, text) in typed {
            enter(&mut book, "Src", address, text);
        }
        let table = book.host().model().definitions().tables()[0].clone();
        // m5 spells a table name=range, m7 name=range=columns.
        let now = if m7 {
            format!(
                "{}={}={}",
                table.name,
                a1(table.area),
                table.columns.join("|")
            )
        } else {
            format!("{}={}", table.name, a1(table.area))
        };
        if now != want.tables[1] {
            failures.push(format!("{id}: table want {} got {now}", want.tables[1]));
            continue;
        }
        if m7 {
            continue;
        }
        if let Err(why) = refresh(&mut book) {
            failures.push(format!("{id}: refresh refused: {why}"));
            continue;
        }
        if pivot_now(&book) != want.pivots[2] {
            failures.push(format!(
                "{id}: refreshed want {} got {}",
                want.pivots[2],
                pivot_now(&book)
            ));
            continue;
        }
        let out = sheet(&book, "Out");
        let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
        if dna_cells(&book, area) != excel_cells(id, area) {
            failures.push(format!("{id}: refreshed cells differ"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of 6 differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set and saves it to a package.
fn dc_8wp_16__typing_over_a_row_label_renames_the_item_as_excel_does() {
    // m5 out-set-label-cell: `Renamed` typed into C7 (North) renames the item; it keeps its place and its values,
    // and the caption stays through a refresh, a save and a reopen.
    let id = "out-set-label-cell";
    let want = excel(id);
    let mut book = open(BASE_RANGE);
    let out = sheet(&book, "Out");
    let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
    let receipt = book.dispatch(SkinIntent::EnterCell {
        at: at(out, "C7"),
        text: "Renamed".into(),
    });
    assert!(receipt.accepted(), "{receipt:?}");
    assert_eq!(pivot_now(&book), want.pivots[1]);
    assert_eq!(dna_cells(&book, area), excel_cells_at(id, "1", area));
    refresh(&mut book).unwrap();
    assert_eq!(pivot_now(&book), want.pivots[2]);
    assert_eq!(dna_cells(&book, area), excel_cells_at(id, "2", area));
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved).unwrap();
    assert!(
        pivot_part(&saved).contains("n=\"Renamed\""),
        "{}",
        pivot_part(&saved)
    );
    let mut reopened = open(&saved);
    assert_eq!(dna_cells(&reopened, area), excel_cells_at(id, "2", area));
    refresh(&mut reopened).unwrap();
    assert_eq!(pivot_now(&reopened), want.pivots[4]);
    assert_eq!(dna_cells(&reopened, area), excel_cells_at(id, "2", area));
    // Undo takes back the refresh, then the name.
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    let c7 = dna_cells(&book, GridArea::cell(at(out, "C7")));
    assert_eq!(c7.get("C7").map(String::as_str), Some("s\tNorth"));
    // Not measured, refused with the owning bead: another item's name, and an empty label.
    for text in ["South", ""] {
        let mut book = open(BASE_RANGE);
        let revision = book.host().revision();
        let receipt = book.dispatch(SkinIntent::EnterCell {
            at: at(out, "C7"),
            text: text.into(),
        });
        assert!(!receipt.accepted(), "{text:?}");
        assert_eq!(book.host().revision(), revision);
    }
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the ww11 fixture set.
fn dc_8wp_16__a_shared_cache_keeps_the_pivot_whose_fields_survive_as_excel_does() {
    // ww11 shared-cache: one cache, LeftPivot (Region, Sum of Amount) and RightPivot (Product, Month, Sum of Units).
    // Source columns D (Amount) and A (Region) deleted, both refreshed: LeftPivot is the empty frame A3:C20 and
    // RightPivot keeps its fields and values at J3:L13, also after a save and a reopen.
    const BEFORE: &[u8] = include_bytes!("fixtures/pivot/ww11-shared-cache/before.xlsx");
    const CELLS: &str = include_str!("fixtures/pivot/ww11-shared-cache/cells.tsv");
    let want = |stage: &str| {
        let mut ranges = BTreeMap::new();
        let mut cells = BTreeMap::new();
        for line in CELLS.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            if f[0] != stage {
                continue;
            }
            let name = if f[1] == "left" {
                "LeftPivot"
            } else {
                "RightPivot"
            };
            ranges.insert(name.to_owned(), f[2].to_owned());
            if f[3] != "-" {
                let value = if f[4] == "n" {
                    format!(
                        "n\t{}",
                        f64::from_bits(u64::from_str_radix(f[5], 16).unwrap())
                    )
                } else {
                    format!("{}\t{}", f[4], f[5])
                };
                cells.insert(f[3].to_owned(), value);
            }
        }
        (ranges, cells)
    };
    let now = |book: &HostSession| {
        let state = book.host().model().definitions().pivots();
        let ranges: BTreeMap<String, String> = state
            .tables()
            .map(|t| (t.name.clone(), a1(t.area)))
            .collect();
        let pivots = sheet(book, "Pivots");
        let mut keys = Vec::new();
        for r in 1..=30 {
            for c in 1..=14 {
                keys.push(CellKey::new(pivots, r, c).unwrap());
            }
        }
        let page = project(
            book.host(),
            &ProjectionRequest {
                cells: keys.clone(),
            },
        )
        .unwrap();
        let mut cells = BTreeMap::new();
        for (key, cell) in keys.iter().zip(page.cells()) {
            let value = match cell.value() {
                ProjectedValue::Literal(v) => v.clone(),
                ProjectedValue::Calculated { value, .. } => value.clone(),
                _ => continue,
            };
            let text = match value.core_ref() {
                CoreRef::Number(n) => format!("n\t{n}"),
                CoreRef::Text(t) => format!("s\t{}", t.to_string_lossy()),
                CoreRef::Error(e) => format!("e\t{}", e.excel_spelling()),
                _ => continue,
            };
            cells.insert(format!("{}{}", letters(key.column()), key.row()), text);
        }
        (ranges, cells)
    };
    let mut book = open(BEFORE);
    assert_eq!(now(&book), want("shared-cache-before"));
    let source = sheet(&book, "Source");
    for column in [4, 1] {
        let receipt = book.dispatch(SkinIntent::EditAxis(
            AxisEdit::new(source, Axis::Columns, AxisChange::Delete, column, 1).unwrap(),
        ));
        assert!(receipt.accepted(), "{receipt:?}");
    }
    assert_eq!(now(&book), want("shared-cache-after-delete"));
    for name in ["LeftPivot", "RightPivot"] {
        let (sheet_id, part) = {
            let state = book.host().model().definitions().pivots();
            let table = state.tables().find(|t| t.name == name).unwrap();
            (table.area.sheet(), table.part.clone())
        };
        let receipt = book.dispatch(SkinIntent::Command(
            calc_host::WorkbookCommand::PivotRefresh {
                sheet: sheet_id,
                revision: book.host().revision().get(),
                part,
            },
        ));
        assert!(receipt.accepted(), "{name}: {receipt:?}");
    }
    assert_eq!(now(&book), want("shared-cache-after-refresh"));
    let mut saved = Vec::new();
    book.save(&SavePolicy::default(), &mut saved).unwrap();
    assert_eq!(now(&open(&saved)), want("reopened"));
}

/// Choose `shown` in the list of the PivotTable arrow at `cell`, for its first field.
fn choose(book: &mut HostSession, cell: &str, shown: &[&str]) {
    let at = at(sheet(book, "Out"), cell);
    let choices = calc_host::pivot_field_choices(book.host(), at, None).unwrap();
    let positions: Vec<usize> = choices.items.iter()
        .filter(|(_, text, _)| shown.contains(&text.as_str()))
        .map(|item| item.0)
        .collect();
    assert_eq!(positions.len(), shown.len(), "{choices:?}");
    let edits = calc_host::prepare_pivot_filter(book.host(), at, choices.field, &positions).unwrap().unwrap();
    commit(book, edits);
}

pub(super) fn commit(book: &mut HostSession, edits: Vec<calc_host::CellEdit>) {
    use calc_session_types as types;
    let entry = types::HistoryEntry {
        id: types::EntryId(1),
        at: types::Stamp {
            workbook: types::WorkbookId(1),
            model: types::Revision(book.host().revision().get()),
            view: types::Revision(0),
            calc: types::CalcGeneration(0),
        },
        label: "Filter".into(),
        origin: types::Origin::Automation,
        kind: types::ChangeKind::Model,
        targets: Vec::new(),
        cells_touched: 0,
        reversibility: types::Reversibility::Reversible,
        group: None,
        proposal_unit: None,
        unreviewed: false,
    };
    let receipt = book.dispatch_skin_edit(edits, entry);
    assert!(receipt.accepted(), "{receipt:?}");
}

/// The items of the arrow at `cell`, each with whether the table shows it.
fn listed(book: &HostSession, cell: &str) -> Vec<(String, bool)> {
    calc_host::pivot_field_choices(book.host(), at(sheet(book, "Out"), cell), None).unwrap().items.into_iter()
        .map(|(_, text, shown)| (text, shown))
        .collect()
}

fn arrows(book: &HostSession) -> Vec<(String, Vec<usize>)> {
    calc_host::pivot_arrows(book.host(), sheet(book, "Out")).into_iter()
        .map(|arrow| (a1(GridArea::cell(arrow.at)), arrow.fields))
        .collect()
}

pub(super) fn saved(book: &mut HostSession) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).unwrap();
    bytes
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_5m6h8_the_row_labels_arrow_hides_an_item_as_excel_does() {
    // Excel hides the item North when its label cell is deleted (out-del-cells-partial-up): the same table as with
    // North's tick cleared in the list.
    let id = "out-del-cells-partial-up";
    let want = excel(id);
    let mut book = open(BASE_RANGE);
    let area = GridArea::new(at(sheet(&book, "Out"), "A1"), at(sheet(&book, "Out"), "P40")).unwrap();
    let before = dna_cells(&book, area);
    assert_eq!(arrows(&book), [("C5".into(), vec![0]), ("D4".into(), vec![1])]);
    assert_eq!(listed(&book, "C5"), [("East".into(), true), ("North".into(), true), ("South".into(), true)]);
    choose(&mut book, "C5", &["East", "South"]);
    assert_eq!(pivot_now(&book), want.pivots[1]);
    assert_eq!(dna_cells(&book, area), excel_cells_at(id, "1", area));
    assert_eq!(listed(&book, "C5")[1], ("North".into(), false));
    refresh(&mut book).unwrap();
    assert_eq!(pivot_now(&book), want.pivots[2]);
    assert_eq!(dna_cells(&book, area), excel_cells_at(id, "2", area));
    let file = saved(&mut book);
    let (table, cache) = excel_saved_part(id).unwrap();
    let dna_cache = package_part(&file, "xl/pivotCache/pivotCacheDefinition1.xml");
    assert_eq!(saved_layout(&pivot_part(&file), &dna_cache), saved_layout(table, cache));
    let mut reopened = open(&file);
    assert_eq!(listed(&reopened, "C5")[1], ("North".into(), false));
    choose(&mut reopened, "C5", &["East", "North", "South"]);
    assert_eq!(dna_cells(&reopened, area), before);
    // Nothing ticked is refused, and the same choice changes nothing.
    let label = at(sheet(&reopened, "Out"), "C5");
    assert!(calc_host::prepare_pivot_filter(reopened.host(), label, 0, &[]).is_err());
    assert_eq!(calc_host::prepare_pivot_filter(reopened.host(), label, 0, &[0, 1, 2]).unwrap(), None);
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_2y7n7__an_arrow_sorts_its_field_by_label_or_by_a_value_field() {
    use calc_host::PivotSort::{self, Manual, Sorted};
    let mut book = open(BASE_RANGE);
    let out = sheet(&book, "Out");
    let label = at(out, "C5");
    let sort = |book: &mut HostSession, sort: PivotSort| {
        let edits = calc_host::prepare_pivot_sort(book.host(), label, 0, sort).unwrap().unwrap();
        commit(book, edits);
    };
    let names = |book: &HostSession| listed(book, "C5").into_iter().map(|(text, _)| text).collect::<Vec<_>>();
    let rows = |book: &HostSession| (6..=8).map(|row| {
        let area = GridArea::new(at(out, &format!("C{row}")), at(out, &format!("C{row}"))).unwrap();
        dna_cells(book, area).into_values().next().unwrap_or_default()
    }).collect::<Vec<_>>();
    let choices = calc_host::pivot_field_choices(book.host(), label, None).unwrap();
    assert_eq!((choices.sort, choices.measures.len(), choices.content), (Some(Manual), 1, calc_host::ColumnContent::Text));
    let before = rows(&book);
    assert!(before[0].contains("East") && before[2].contains("South"), "{before:?}");

    sort(&mut book, Sorted { descending: true, by: None });
    assert_eq!(names(&book), ["South", "North", "East"]);
    let down = rows(&book);
    assert!(down[0].contains("South") && down[2].contains("East"), "{down:?}");
    // The order is saved with the field, and a refresh keeps it.
    let file = saved(&mut book);
    assert!(pivot_part(&file).contains("sortType=\"descending\""));
    refresh(&mut book).unwrap();
    assert_eq!(rows(&book), down);
    let reopened = open(&file);
    assert_eq!(calc_host::pivot_field_choices(reopened.host(), label, None).unwrap().sort,
        Some(Sorted { descending: true, by: None }));

    // Manual keeps the items as they stand.
    sort(&mut book, Manual);
    assert_eq!(rows(&book), down);
    assert_eq!(calc_host::prepare_pivot_sort(book.host(), label, 0, Manual).unwrap(), None);

    // By the total of the value field, which the grand total column shows.
    sort(&mut book, Sorted { descending: false, by: Some(0) });
    let file = saved(&mut book);
    assert!(pivot_part(&file).contains("autoSortScope"));
    let mut reopened = open(&file);
    refresh(&mut reopened).unwrap();
    assert_eq!(rows(&reopened), rows(&book));
    let up = rows(&book);
    sort(&mut book, Sorted { descending: true, by: Some(0) });
    assert_eq!(rows(&book), up.into_iter().rev().collect::<Vec<_>>());
    assert!(calc_host::prepare_pivot_sort(book.host(), label, 0, Sorted { descending: true, by: Some(1) }).is_err());
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_5m6h8_a_report_filter_shows_one_item_or_several() {
    let mut book = open_clean();
    let out = sheet(&book, "Out");
    let part = book.host().model().definitions().pivots().tables().next().unwrap().part.clone();
    let revision = book.host().revision().get();
    let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::PivotSetLayout {
        sheet: out,
        revision,
        part,
        rows: vec![0],
        columns: vec![],
        pages: vec![1],
        values: None,
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    let filter = arrows(&book).into_iter().find(|arrow| arrow.1 == [1]).unwrap().0;
    let area = GridArea::new(at(out, "A1"), at(out, "P40")).unwrap();
    let total = |book: &HostSession| {
        let cells = dna_cells(book, area);
        let row = cells.iter().find(|(_, text)| text.contains("Grand Total")).unwrap().0.clone();
        cells[&row.replace('C', "D")].clone()
    };
    let shown = |book: &HostSession| dna_cells(book, area)[&filter].clone();
    assert!(shown(&book).contains("(All)"));
    // The amounts of each product in the source.
    let sums = |products: &[&str]| -> String {
        let source = sheet(&book, "Src");
        let cells = dna_cells(&book, GridArea::new(at(source, "B3"), at(source, "E14")).unwrap());
        let sum: f64 = (3..=14)
            .filter(|row| products.iter().any(|product| cells[&format!("C{row}")].contains(product)))
            .map(|row| cells[&format!("D{row}")].trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<f64>().unwrap())
            .sum();
        sum.to_string()
    };
    let (beta, alpha_and_beta) = (sums(&["Beta"]), sums(&["Alpha", "Beta"]));
    choose(&mut book, &filter, &["Beta"]);
    assert!(shown(&book).contains("Beta"));
    assert!(total(&book).ends_with(&beta), "{} {beta}", total(&book));
    let file = saved(&mut book);
    let mut reopened = open(&file);
    assert_eq!(listed(&reopened, &filter).into_iter().filter(|item| item.1).map(|item| item.0).collect::<Vec<_>>(), ["Beta"]);
    refresh(&mut reopened).unwrap();
    assert!(total(&reopened).ends_with(&beta));
    choose(&mut reopened, &filter, &["Alpha", "Beta"]);
    assert!(shown(&reopened).contains("(Multiple Items)"));
    assert!(total(&reopened).ends_with(&alpha_and_beta));
    let mut again = open(&saved(&mut reopened));
    assert!(pivot_part(&saved(&mut again)).contains("multipleItemSelectionAllowed=\"1\""));
    choose(&mut again, &filter, &["Alpha", "Beta", "Delta", "Gamma"]);
    assert!(shown(&again).contains("(All)"));
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_b4k8c_a_report_filters_cell_holds_a_numeric_item_as_a_number() {
    let mut book = open_clean();
    let out = sheet(&book, "Out");
    let part = book.host().model().definitions().pivots().tables().next().unwrap().part.clone();
    let revision = book.host().revision().get();
    let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::PivotSetLayout {
        sheet: out,
        revision,
        part,
        rows: vec![0],
        columns: vec![],
        pages: vec![3],
        values: None,
    }));
    assert!(receipt.accepted(), "{receipt:?}");
    let filter = arrows(&book).into_iter().find(|arrow| arrow.1 == [3]).unwrap().0;
    choose(&mut book, &filter, &["5"]);
    let held = book.host().model().cell(at(out, &filter)).cloned();
    assert!(matches!(held, Some(calc_doc_model::CellInput::Number(number)) if number.get() == 5.0), "{held:?}");
}

#[test]
/// Native-only: opens the Excel-saved workbook file of the fixture set.
fn dc_p1ef1_10__a_pivot_follows_its_table_to_another_name_and_into_a_range() {
    // Not compared with Excel yet: dc-p1ef1, table-names.ps1.
    let table = |book: &mut HostSession, change: calc_host::TableChange| {
        let revision = book.host().revision().get();
        let receipt = book.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Table { revision, change }));
        assert!(receipt.accepted(), "{receipt:?}");
    };
    let saved = |book: &mut HostSession| {
        let mut bytes = Vec::new();
        book.save(&calc_doc::SavePolicy::default(), &mut bytes).unwrap();
        open(&bytes)
    };
    let mut book = open(BASE_TABLE);
    let part = book.host().model().definitions().tables()[0].part.clone();
    table(&mut book, calc_host::TableChange::Rename { part: part.clone(), name: "Orders".into() });
    assert_eq!(pivot_now(&book), "m5@C4:H9@Orders");
    // The table gets a row under the new name, and the pivot reads it after a save too.
    for (address, text) in [("B15", "West"), ("C15", "Alpha"), ("D15", "500"), ("E15", "9")] {
        enter(&mut book, "Src", address, text);
    }
    for mut book in [saved(&mut book), book] {
        assert_eq!(pivot_now(&book), "m5@C4:H9@Orders");
        refresh(&mut book).unwrap();
        assert_eq!(pivot_now(&book), "m5@C4:H10@Orders");
        // As a range it keeps its data, up to the row it had.
        table(&mut book, calc_host::TableChange::Unlist { part: part.clone() });
        assert_eq!(pivot_now(&book), "m5@C4:H10@Src!R2C2:R15C5");
        for mut book in [saved(&mut book), book] {
            enter(&mut book, "Src", "B15", "Zeta");
            refresh(&mut book).unwrap();
            assert_eq!(pivot_now(&book), "m5@C4:H10@Src!R2C2:R15C5");
            assert!(dna_cells(&book, area_on(&pivot_now(&book), sheet(&book, "Out"))).iter().any(|cell| format!("{cell:?}").contains("Zeta")));
        }
    }
    let mut book = open(BASE_TABLE);
    table(&mut book, calc_host::TableChange::Unlist { part });
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(pivot_now(&book), "m5@C4:H9@TblSrc");
}
