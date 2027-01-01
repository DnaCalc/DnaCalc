//! What a chart has to keep when its workbook changes and is saved: the cells it reads after cuts, inserted cells and new
//! names, its labels, its levels of names, and the parts of the file that nothing changed.
#![allow(non_snake_case)]

use super::round_trip::{package_with_part_from, package_with_parts_from, part_text};
use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{
    Axis, AxisChange, AxisEdit, ChartView, HostOptions, HostSession, MemorySource, NameEdit, OpenPolicy, SavePolicy, SheetChange,
    SkinIntent, WorkbookCommand,
};
use std::sync::Arc;

const CHARTS: &[u8] = include_bytes!("fixtures/dc_6yw/charts.xlsx");
const KINDS: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/drawing/chart-kinds.xlsx");
const PIVOT: &[u8] = include_bytes!("fixtures/pivot/m5-structure/base-range.xlsx");
const CHART: &str = "xl/charts/chart1.xml";
const BUBBLE: &str = "xl/charts/chart5.xml";
const MODERN: &str = "xl/charts/chartEx1.xml";
const SHEET: &str = "xl/worksheets/sheet1.xml";
const WORKBOOK: &str = "xl/workbook.xml";
const CATEGORIES: &str = "<c:cat>";

fn open(bytes: &[u8]) -> HostSession {
    let mut book =
        HostSession::open(Arc::new(MemorySource::new(bytes.to_vec())), &OpenPolicy::default(), HostOptions::default()).unwrap();
    act(&mut book, SkinIntent::Recalculate);
    book
}

fn act(book: &mut HostSession, intent: SkinIntent) {
    let receipt = book.dispatch(intent);
    assert!(receipt.accepted(), "{:?}", receipt.error);
}

/// `package` with the first `from` in `part` replaced by `to`.
fn with(package: &[u8], part: &str, from: &str, to: &str) -> Vec<u8> {
    package_with_part_from(package, part, |xml| {
        assert!(xml.contains(from), "{part} has no {from}: {xml}");
        xml.replacen(from, to, 1)
    })
}

/// `package` with `added` before the first series' categories.
fn with_in_series(package: &[u8], added: &str) -> Vec<u8> {
    with(package, CHART, CATEGORIES, &format!("{added}{CATEGORIES}"))
}

/// The file of the charts with `value` for the cell `cell` at `at`, under a built-in number format.
fn with_number(at: &str, cell: &str, format: u32, value: &str) -> Vec<u8> {
    let file = with(CHARTS, SHEET, at, &format!(r#"<c r="{cell}" s="1"><v>{value}</v>"#));
    package_with_part_from(&file, "xl/styles.xml", |xml| {
        xml.replacen("<cellXfs count=\"1\">", "<cellXfs count=\"2\">", 1).replacen(
            "</cellXfs>",
            &format!("<xf numFmtId=\"{format}\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/></cellXfs>"),
            1,
        )
    })
}

/// `xml` with every element from `start` to `end` replaced by `to`.
fn replaced(xml: &str, start: &str, end: &str, to: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(at) = rest.find(start) {
        out.push_str(&rest[..at]);
        out.push_str(to);
        rest = &rest[at + rest[at..].find(end).unwrap() + end.len()..];
    }
    out + rest
}

fn bars(formula: &str, cache: &str) -> String {
    format!(
        "<c:errBars><c:errDir val=\"y\"/><c:errBarType val=\"plus\"/><c:errValType val=\"cust\"/><c:plus><c:numRef><c:f>{formula}</c:f>{cache}</c:numRef></c:plus></c:errBars>"
    )
}

fn sheet(book: &HostSession) -> SheetId {
    book.host().sheets()[0].id()
}

fn at(book: &HostSession, row: u32, column: u32) -> CellKey {
    CellKey::new(sheet(book), row, column).unwrap()
}

fn enter(book: &mut HostSession, row: u32, column: u32, text: &str) {
    let at = at(book, row, column);
    act(book, SkinIntent::EnterCell { at, text: text.into() });
}

fn command(book: &mut HostSession, command: WorkbookCommand) {
    act(book, SkinIntent::Command(command));
}

fn revision(book: &HostSession) -> u64 {
    book.host().revision().get()
}

fn chart(book: &HostSession, part: &str) -> ChartView {
    let charts = book.host().charts(sheet(book)).0;
    charts.into_iter().find(|chart| chart.part.ends_with(part)).expect("the chart")
}

/// Every formula of the first chart of the first sheet, as the workbook has them now.
fn formulas(book: &HostSession) -> Vec<String> {
    let host = book.host();
    let mut chart = host.current_chart(sheet(book), &host.model().definitions().charts(sheet(book))[0]).into_owned();
    chart.formulas_mut().map(|formula| formula.clone()).collect()
}

fn insert_row(book: &mut HostSession, before: u32) {
    let sheet = sheet(book);
    act(book, SkinIntent::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, before, 1).unwrap()));
}

fn rename(book: &mut HostSession, index: usize, name: &str) {
    let sheet = Some(book.host().sheets()[index].id());
    command(book, WorkbookCommand::Sheet { sheet, change: SheetChange::Rename { name: name.into() } });
}

fn saved(book: &mut HostSession) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.save(&SavePolicy::default(), &mut bytes).expect("it saves");
    bytes
}

/// A saved part without the prefix that an element written anew declares once more.
fn plain_text(package: &[u8], part: &str) -> String {
    let text = part_text(package, part);
    ["c", "cx", "a"].into_iter().fold(text, |text, prefix| {
        let start = format!(" xmlns:{prefix}=\"");
        let mut parts = text.split(&start);
        let first = parts.next().unwrap().to_owned();
        parts.fold(first, |text, rest| text + &rest[rest.find('"').unwrap() + 1..])
    })
}

/// The text of the formulas in a saved part.
fn in_file(package: &[u8], part: &str) -> Vec<String> {
    part_text(package, part)
        .split("<c:f>")
        .skip(1)
        .map(|rest| rest.split("</c:f>").next().unwrap().to_owned())
        .collect()
}

/// A workbook with the numbers 10 and 20 in B2:B3 and a chart of them, made here; `opened` saves and opens it once more.
fn small(opened: bool) -> HostSession {
    let mut book = open(&calc_host::blank_package());
    for (row, column, text) in [(1, 1, "Month"), (1, 2, "North"), (2, 1, "Jan"), (3, 1, "Feb"), (2, 2, "10"), (3, 2, "20")] {
        enter(&mut book, row, column, text);
    }
    let area = GridArea::new(at(&book, 1, 1), at(&book, 3, 2)).unwrap();
    let revision = revision(&book);
    command(
        &mut book,
        WorkbookCommand::ChartCreate { revision, area, kind: "column".into(), rows: false, headers: true, categories: true },
    );
    if opened { open(&saved(&mut book)) } else { book }
}

const LINKED_LABEL: &str = r#"<c:dLbls><c:dLbl><c:idx val="0"/><c:tx><c:strRef><c:f>Data!$D$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>Total</c:v></c:pt></c:strCache></c:strRef></c:tx><c:spPr><a:solidFill><a:srgbClr val="ABCDEF"/></a:solidFill></c:spPr><c:dLblPos val="outEnd"/></c:dLbl><c:showVal val="0"/></c:dLbls>"#;

/// Finding 1: another place for a label is a change of its place alone.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_moved_data_label_keeps_its_cell_and_its_fill() {
    let mut book = open(&with_in_series(CHARTS, LINKED_LABEL));
    let sheet = sheet(&book);
    let mut labels = book.host().model().definitions().charts(sheet)[0].plots[0].series[0].labels.clone().unwrap();
    labels.points[0].1.position = Some("inEnd".into());
    let part = chart(&book, "chart1.xml").part;
    let revision = revision(&book);
    command(&mut book, WorkbookCommand::ChartSeriesLabels { sheet, revision, part, plot: 0, series: 0, labels: Some(labels) });
    let text = plain_text(&saved(&mut book), CHART);
    assert!(text.contains(&LINKED_LABEL.replace("outEnd", "inEnd")), "{text}");
}

/// Finding 2: a cut takes the chart along, one made here and one of the file.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_chart_follows_the_values_that_are_cut() {
    for opened in [false, true] {
        let mut book = small(opened);
        let from = GridArea::new(at(&book, 2, 2), at(&book, 3, 2)).unwrap();
        let to = GridArea::cell(at(&book, 2, 3));
        act(&mut book, SkinIntent::Copy { from, to, cut: true });
        let values = |book: &HostSession| chart(book, ".xml").plots[0].series[0].values.clone();
        assert_eq!(values(&book), [Some(10.), Some(20.)], "opened: {opened}");
        assert!(formulas(&book).contains(&"Sheet1!$C$2:$C$3".to_owned()), "{:?}", formulas(&book));
        let again = open(&saved(&mut book));
        assert_eq!(values(&again), [Some(10.), Some(20.)]);
        assert_eq!(formulas(&again), formulas(&book));
        act(&mut book, SkinIntent::Undo);
        assert!(formulas(&book).contains(&"Sheet1!$B$2:$B$3".to_owned()));
    }
}

/// Finding 3: Insert Cells moves what a chart made here reads, as it moves a SUM's range.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_chart_keeps_its_last_point_when_cells_are_inserted() {
    let mut book = small(false);
    let area = GridArea::cell(at(&book, 2, 2));
    command(&mut book, WorkbookCommand::ShiftCells { area, down: true, insert: true, from_after: false });
    assert_eq!(chart(&book, ".xml").plots[0].series[0].values, [Some(10.), Some(20.)]);
    let again = open(&saved(&mut book));
    assert_eq!(chart(&again, ".xml").plots[0].series[0].values, [Some(10.), Some(20.)]);
}

/// Finding 4: a source on a sheet the file did not have follows that sheet's rows before the first save too.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_source_on_a_new_sheet_follows_an_inserted_row() {
    let mut book = small(true);
    let first = sheet(&book);
    command(&mut book, WorkbookCommand::Sheet { sheet: None, change: SheetChange::Add { name: "Other".into() } });
    let other = book.host().sheets().iter().find(|sheet| sheet.name().text().to_string_lossy() == "Other").unwrap().id();
    let cell = |row: u32, column: u32| CellKey::new(other, row, column).unwrap();
    for (row, column, text) in [(1, 2, "East"), (2, 1, "Jan"), (3, 1, "Feb"), (2, 2, "22"), (3, 2, "33")] {
        act(&mut book, SkinIntent::EnterCell { at: cell(row, column), text: text.into() });
    }
    let (part, revision) = (chart(&book, ".xml").part, revision(&book));
    command(
        &mut book,
        WorkbookCommand::ChartSeries {
            sheet: first,
            part,
            revision,
            plot: 0,
            series: Some(0),
            name: Some("=Other!B1".into()),
            categories: Some("Other!A2:A3".into()),
            values: Some("Other!B2:B3".into()),
            remove: false,
        },
    );
    act(&mut book, SkinIntent::EditAxis(AxisEdit::new(other, Axis::Rows, AxisChange::Insert, 1, 1).unwrap()));
    let read = |book: &HostSession| {
        let series = chart(book, ".xml").plots[0].series[0].clone();
        (series.name, series.values)
    };
    let expected = ("East".to_owned(), vec![Some(22.), Some(33.)]);
    assert_eq!(read(&book), expected);
    assert_eq!(read(&open(&saved(&mut book))), expected);
}

/// Finding 5: the amounts of error bars follow with the values of their series: rows, and a new name of the sheet.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn error_amounts_follow_with_their_series() {
    let file = with_in_series(CHARTS, &bars("Data!$C$2:$C$7", ""));
    let amounts = |book: &HostSession| chart(book, "chart1.xml").plots[0].series[0].error_bars[0].plus.clone().unwrap().cache;
    let expected = amounts(&open(&file));
    assert_eq!(expected.iter().flatten().collect::<Vec<_>>(), ["8", "11", "14", "10", "19", "13"]);
    for (change, formula) in [("row", "Data!$C$3:$C$8"), ("name", "Fresh!$C$2:$C$7")] {
        let mut book = open(&file);
        if change == "row" { insert_row(&mut book, 1) } else { rename(&mut book, 0, "Fresh") }
        assert_eq!(amounts(&book), expected, "{change}");
        let bytes = saved(&mut book);
        assert!(part_text(&bytes, CHART).contains(&format!("<c:plus><c:numRef><c:f>{formula}</c:f>")), "{:?}", in_file(&bytes, CHART));
        assert_eq!(amounts(&open(&bytes)), expected);
    }
}

/// Finding 6: a label that shows a cell follows the new name of the sheet, and shows the cell's text of now.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_label_of_a_cell_follows_the_name_of_its_sheet() {
    let mut book = open(&with_in_series(CHARTS, LINKED_LABEL));
    enter(&mut book, 1, 4, "Now");
    rename(&mut book, 0, "Fresh");
    let bytes = saved(&mut book);
    assert_eq!(in_file(&bytes, CHART).iter().filter(|formula| *formula == "Fresh!$D$1").count(), 1);
    assert!(in_file(&bytes, CHART).iter().all(|formula| formula.starts_with("Fresh!")), "{:?}", in_file(&bytes, CHART));
    for book in [&book, &open(&bytes)] {
        let labels = chart(book, "chart1.xml").plots[0].series[0].labels.clone().unwrap();
        assert_eq!(labels.points[0].1.source.as_ref().unwrap().cache, [Some("Now".to_owned())]);
    }
}

/// Finding 7: the range of "Value From Cells" is in an extension, and moves with the rows as well.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn labels_from_cells_follow_an_inserted_row() {
    let file = with(
        CHARTS,
        CHART,
        "<c:extLst>",
        r#"<c:extLst><c:ext uri="{02D57815-91ED-43cb-92C2-25804820EDAC}" xmlns:c15="http://schemas.microsoft.com/office/drawing/2012/chart"><c15:datalabelsRange><c15:f>Data!$C$2:$C$7</c15:f><c15:dlblRangeCache><c:ptCount val="6"/><c:pt idx="0"><c:v>8</c:v></c:pt></c15:dlblRangeCache></c15:datalabelsRange></c:ext>"#,
    );
    let mut book = open(&file);
    insert_row(&mut book, 1);
    let text = plain_text(&saved(&mut book), CHART);
    assert!(text.contains("<c15:f>Data!$C$3:$C$8</c15:f>"), "{text}");
}

/// Finding 8: a PivotChart names its PivotTable with the sheet that it stands on.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_pivot_chart_follows_the_name_of_its_tables_sheet() {
    let bytes = with(
        PIVOT,
        "[Content_Types].xml",
        "</Types>",
        r#"<Override PartName="/xl/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/><Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/></Types>"#,
    );
    let bytes = with(
        &bytes,
        "xl/worksheets/_rels/sheet2.xml.rels",
        "</Relationships>",
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/></Relationships>"#,
    );
    let drawing = part_text(CHARTS, "xl/drawings/drawing1.xml");
    let end = "</xdr:twoCellAnchor>";
    let drawing = format!("{}{end}</xdr:wsDr>", drawing.split(end).next().unwrap());
    let source = "<c:pivotSource><c:name>[pivot.xlsx]Out!pvt_m5</c:name><c:fmtId val=\"0\"/></c:pivotSource>";
    let text = part_text(CHARTS, CHART).replacen("<c:chart>", &format!("{source}<c:chart>"), 1).replace("Data!", "Out!");
    let bytes = package_with_parts_from(
        &bytes,
        "xl/worksheets/sheet2.xml",
        |xml| xml.replace("</worksheet>", "<drawing r:id=\"rId2\"/></worksheet>"),
        &[
            ("xl/drawings/drawing1.xml", drawing.as_bytes()),
            ("xl/drawings/_rels/drawing1.xml.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart1.xml"/></Relationships>"#),
            (CHART, text.as_bytes()),
        ],
    );
    let mut book = open(&bytes);
    let index = book.host().sheets().iter().position(|sheet| sheet.name().text().to_string_lossy() == "Out").unwrap();
    rename(&mut book, index, "It's here");
    let text = plain_text(&saved(&mut book), CHART);
    assert!(text.contains("<c:name>[pivot.xlsx]It's here!pvt_m5</c:name>"), "{text}");
    assert!(text.contains("'It''s here'!$B$2:$B$7"), "{text}");
}

fn two_levels() -> Vec<u8> {
    let level = |names: [&str; 6]| {
        let points: String = names.iter().enumerate().map(|(at, name)| format!("<c:pt idx=\"{at}\"><c:v>{name}</c:v></c:pt>")).collect();
        format!("<c:lvl>{points}</c:lvl>")
    };
    let categories = format!(
        "<c:cat><c:multiLvlStrRef><c:f>Data!$A$2:$B$7</c:f><c:multiLvlStrCache><c:ptCount val=\"6\"/>{}{}</c:multiLvlStrCache></c:multiLvlStrRef></c:cat>",
        level(["12", "18", "9", "22", "15", "27"]),
        level(["Jan", "Feb", "Mar", "Apr", "May", "Jun"])
    );
    package_with_part_from(CHARTS, CHART, |xml| replaced(xml, CATEGORIES, "</c:cat>", &categories))
}

/// Finding 9: two levels of names are six points with two names each, before and after a save.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn levels_of_names_stay_levels() {
    let mut book = open(&two_levels());
    let read = |book: &HostSession| {
        let series = chart(book, "chart1.xml").plots[0].series[0].clone();
        assert_eq!((series.categories.len(), series.values.len()), (6, 6));
        series.outer_levels
    };
    let names = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"].map(|name| Some(name.to_owned()));
    assert_eq!(read(&book), [names.to_vec()]);
    rename(&mut book, 0, "Fresh");
    let bytes = saved(&mut book);
    let text = part_text(&bytes, CHART);
    assert!(text.contains("<c:multiLvlStrRef><c:f>Fresh!$A$2:$B$7</c:f>"), "{text}");
    assert_eq!(text.matches("<c:lvl>").count(), 4, "{text}");
    assert_eq!(read(&open(&bytes)), [names.to_vec()]);
}

/// Finding 10: a defined name that a chart reads for its bubbles can't change under it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_name_that_sizes_bubbles_is_not_renamed_under_them() {
    let bytes = with(KINDS, BUBBLE, "Kinds!$D$2:$D$6", "Sizes");
    let name = "<definedName name=\"Sizes\">Kinds!$D$2:$D$6</definedName>";
    let bytes = package_with_part_from(&bytes, WORKBOOK, |xml| {
        if xml.contains("</definedNames>") {
            xml.replacen("</definedNames>", &format!("{name}</definedNames>"), 1)
        } else {
            xml.replacen("</sheets>", &format!("</sheets><definedNames>{name}</definedNames>"), 1)
        }
    });
    let mut book = open(&bytes);
    let scope = calc_doc_model::NameScope::Workbook;
    let node = book.host().model().definitions().name_table().lookup(scope, "Sizes").unwrap();
    let edit = NameEdit {
        id: Some(node.id()),
        version: Some(node.binding_version()),
        name: "Radii".into(),
        scope,
        formula: Some("Kinds!$D$2:$D$6".into()),
    };
    assert!(!book.dispatch(SkinIntent::Command(WorkbookCommand::Name(edit))).accepted());
    enter(&mut book, 2, 4, "99");
    assert_eq!(chart(&book, "chart5.xml").plots[0].series[0].sizes[0], Some(99.));
}

/// Finding 11: a hidden row elsewhere changes neither a blank cell nor the last of a long column of values.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_hidden_row_leaves_the_other_points_as_they_are() {
    let mut book = open(&with(CHARTS, CHART, "Data!$B$2:$B$7", "Data!$B$2:$B$32769"));
    enter(&mut book, 32769, 2, "777");
    let ends = |book: &HostSession| {
        let values = chart(book, "chart1.xml").plots[0].series[0].values.clone();
        (values.len(), values[values.len() - 2], values[values.len() - 1])
    };
    let expected = (32768, None, Some(777.));
    assert_eq!(ends(&book), expected);
    let sheet = sheet(&book);
    let hidden = calc_doc_model::AxisFormat::default().with_hidden(true);
    let edit = calc_host::AxisFormatEdit::new(sheet, Axis::Rows, 40000, hidden).unwrap();
    act(&mut book, SkinIntent::Edit { edits: vec![calc_host::CellEdit::AxisFormat(edit)] });
    assert_eq!(ends(&book), expected);
}

/// Finding 12: a chart that shows saved values of a book that isn't open says so, for sizes and error amounts too.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn saved_sizes_and_error_amounts_are_marked_as_saved() {
    let book = open(&with(KINDS, BUBBLE, "Kinds!$D$2:$D$6", "[1]Else!$D$2:$D$6"));
    assert!(chart(&book, "chart5.xml").plots[0].series[0].cached);
    let points: String = (0..6).map(|at| format!("<c:pt idx=\"{at}\"><c:v>19</c:v></c:pt>")).collect();
    let cache = format!("<c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"6\"/>{points}</c:numCache>");
    let book = open(&with_in_series(CHARTS, &bars("[1]Else!$C$2:$C$7", &cache)));
    assert!(chart(&book, "chart1.xml").plots[0].series[0].cached);
    assert!(!chart(&open(CHARTS), "chart1.xml").plots[0].series[0].cached);
}

/// Finding 13: the largest number a series can have.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_series_with_the_largest_index_is_shown() {
    let file = package_with_part_from(CHARTS, CHART, |xml| {
        replaced(&xml.replacen("<c:idx val=\"0\"/>", "<c:idx val=\"4294967295\"/>", 1), "<c:tx>", "</c:tx>", "")
    });
    assert_eq!(chart(&open(&file), "chart1.xml").plots[0].series[0].name, "Series4294967296");
}

/// Finding 14: a series of numbers in the chart itself has as many places as it states.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_literal_series_keeps_its_empty_places() {
    let literal = "<c:val><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val=\"6\"/><c:pt idx=\"0\"><c:v>7</c:v></c:pt></c:numLit></c:val>";
    let mut book = open(&package_with_part_from(CHARTS, CHART, |xml| replaced(xml, "<c:val>", "</c:val>", literal)));
    let expected = [Some(7.), None, None, None, None, None];
    assert_eq!(chart(&book, "chart1.xml").plots[0].series[0].values, expected);
    assert_eq!(chart(&open(&saved(&mut book)), "chart1.xml").plots[0].series[0].values, expected);
}

/// Finding 15: another place for the legend of a newer chart kind keeps what else the legend has.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_moved_legend_of_a_newer_chart_keeps_its_look() {
    let legend = r#"<cx:legend pos="t" align="ctr" overlay="1"><cx:spPr><a:solidFill><a:srgbClr val="ABCDEF"/></a:solidFill></cx:spPr><cx:extLst><cx:ext uri="urn:test"/></cx:extLst></cx:legend>"#;
    let mut book = open(&with(KINDS, MODERN, r#"<cx:legend pos="t" align="ctr" overlay="0"/>"#, legend));
    let (sheet, part, revision) = (sheet(&book), chart(&book, "chartEx1.xml").part, revision(&book));
    command(&mut book, WorkbookCommand::ChartLegend { sheet, revision, part, position: "b".into() });
    let text = plain_text(&saved(&mut book), MODERN);
    assert!(text.contains(&legend.replace("pos=\"t\"", "pos=\"b\"")), "{text}");
}

const AREA: &str = r#"<c:spPr><a:solidFill><a:srgbClr val="AABBCC"/></a:solidFill><a:ln w="19050" cap="rnd"><a:solidFill><a:srgbClr val="112233"/></a:solidFill><a:prstDash val="dash"/><a:round/><a:extLst><a:ext uri="urn:test"/></a:extLst></a:ln></c:spPr>"#;

/// Findings 16 and 17: another line color keeps the line's shape, and a cleared fill is gone at once.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_chart_area_changes_only_what_was_asked() {
    let file = with(CHARTS, CHART, "<c:printSettings>", &format!("{AREA}<c:printSettings>"));
    let mut book = open(&file);
    let (sheet, part) = (sheet(&book), chart(&book, "chart1.xml").part);
    let mut border = book.host().model().definitions().charts(sheet)[0].area_border.clone();
    border.color = Some("654321".into());
    let revision = revision(&book);
    command(&mut book, WorkbookCommand::ChartAreaBorder { sheet, part: part.clone(), revision, plot_area: false, border });
    let text = plain_text(&saved(&mut book), CHART);
    assert!(text.contains(&AREA.replace("112233", "654321")), "{text}");

    let mut book = open(&file);
    assert_eq!(chart(&book, "chart1.xml").area_paint.fill.as_deref(), Some("AABBCC"));
    let revision = self::revision(&book);
    command(&mut book, WorkbookCommand::ChartAreaStyle { sheet, part, revision, plot_area: false, fill: None });
    assert_eq!(chart(&book, "chart1.xml").area_paint.fill, None);
    assert_eq!(chart(&open(&saved(&mut book)), "chart1.xml").area_paint.fill, None);
}

/// A tick stands where the scale puts it, however small it is beside the step; zero alone is freed of what the sums leave.
#[test]
fn a_tick_keeps_what_is_small_beside_the_step() {
    let ticks = |minimum: &str, maximum: &str, unit: &str| {
        let axis = calc_doc_model::ChartAxis {
            minimum: Some(minimum.into()), maximum: Some(maximum.into()), major_unit: Some(unit.into()), ..Default::default()
        };
        calc_host::chart::chart_scale(0., 1., Some(&axis)).unwrap().ticks()
    };
    assert_eq!(ticks("0.01", "90000000.01", "30000000"), [0.01, 30000000.01, 60000000.01, 90000000.01]);
    assert_eq!(ticks("0.01", "90000000.01", "5000000")[0], 0.01);
    assert_eq!(ticks("-0.01", "90000000", "30000000")[0], -0.01);
    let up = ticks("-90000000.01", "-0.01", "30000000");
    assert!(up.len() == 4 && (up[3] + 0.01).abs() < 1e-6, "{up:?}");
    let across = ticks("-30000000.01", "30000000", "30000000");
    assert!((across[1] + 0.01).abs() < 1e-6, "{across:?}");
    // These miss zero by the last bits alone.
    assert_eq!(ticks("-0.6", "0.6", "0.2")[3], 0.);
    assert_eq!(ticks("-0.7", "0.7", "0.1")[7], 0.);
    assert_eq!(ticks("-1.1", "1.1", "0.1")[11], 0.);
}

/// Finding 18: a title that shows a cell shows its text of now, in both chart formats.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_linked_title_shows_its_cell() {
    let linked = r#"<c:strRef><c:f>Data!$B$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>North</c:v></c:pt></c:strCache></c:strRef>"#;
    let file = package_with_part_from(CHARTS, CHART, |xml| {
        let (start, end) = (xml.find("<c:rich>").unwrap(), xml.find("</c:rich>").unwrap() + "</c:rich>".len());
        format!("{}{linked}{}", &xml[..start], &xml[end..])
    });
    let modern = with(KINDS, MODERN, "<cx:v>Waterfall</cx:v>", "<cx:f>Kinds!$F$1</cx:f><cx:v>Change</cx:v>");
    for (file, part, column) in [(file, "chart1.xml", 2), (modern, "chartEx1.xml", 6)] {
        let mut book = open(&file);
        enter(&mut book, 1, column, "New");
        assert_eq!(chart(&book, part).title.as_deref(), Some("New"));
        assert_eq!(chart(&open(&saved(&mut book)), part).title.as_deref(), Some("New"));
    }
}

/// A series named by several cells shows all their texts, as `Series.Name` gives them, also after saving.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_series_named_by_several_cells_shows_them_all() {
    let file = with(CHARTS, CHART, "<c:f>Data!$B$1</c:f>", "<c:f>Data!$A$1:$B$1</c:f>");
    let mut book = open(&file);
    enter(&mut book, 1, 1, "Sales");
    enter(&mut book, 1, 2, "West");
    let shown = |book: &HostSession| chart(book, "chart1.xml").plots[0].series[0].name.clone();
    assert_eq!(shown(&book), "Sales West");
    assert_eq!(shown(&open(&saved(&mut book))), "Sales West");
}

/// The label of a point that states no number format has that of the series' labels, as `DataLabel.NumberFormat` says.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_points_label_has_the_format_of_the_series() {
    let label = |own: &str| format!("<c:dLbls><c:dLbl><c:idx val=\"0\"/>{own}<c:showVal val=\"1\"/></c:dLbl><c:numFmt formatCode=\"0.0&quot; kg&quot;\" sourceLinked=\"0\"/><c:showVal val=\"1\"/></c:dLbls>");
    for (own, ending) in [("", ".0 kg"), ("<c:numFmt formatCode=\"0&quot; t&quot;\" sourceLinked=\"0\"/>", " t")] {
        let book = open(&with_in_series(CHARTS, &label(own)));
        let texts = chart(&book, "chart1.xml").plots[0].series[0].formatted_values.clone();
        assert!(texts[0].as_deref().is_some_and(|text| text.ends_with(ending)), "{texts:?}");
        assert!(texts[1].as_deref().is_some_and(|text| text.ends_with(".0 kg")), "{texts:?}");
    }
}

/// Finding 21: a series named by a date shows it as its cell does.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_series_named_by_a_date_shows_the_date() {
    let file = with_number(r#"<c r="B1" t="s"><v>1</v>"#, "B1", 14, "45000");
    assert_eq!(chart(&open(&file), "chart1.xml").plots[0].series[0].name, "3/15/2023");
}

/// Finding 22: every area of a union is a cell the chart reads.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_chart_reads_every_area_of_a_union() {
    let book = open(&with(CHARTS, CHART, "Data!$B$2:$B$7", "(Data!$B$2:$B$3,Data!$B$6:$B$7)"));
    let reads = book.host().chart_reads(sheet(&book), &book.host().model().definitions().charts(sheet(&book))[0].name).unwrap();
    for row in [2, 3, 6, 7] {
        assert!(reads.iter().any(|area| area.contains(at(&book, row, 2))), "row {row} of {reads:?}");
    }
}

/// A point's own color stays with its cell when another row is hidden, and its number in the file counts the points that
/// show (Excel 16.0.20625, 25 December 2026).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_painted_point_keeps_its_color_when_another_row_is_hidden() {
    let look = r#"<c:invertIfNegative val="0"/><c:bubble3D val="0"/><c:spPr><a:solidFill><a:srgbClr val="F00BAD"/></a:solidFill></c:spPr></c:dPt>"#;
    let label = r#"<c:showVal val="1"/><c:showCatName val="1"/></c:dLbl>"#;
    let file = with_in_series(
        CHARTS,
        &format!(r#"<c:dPt><c:idx val="2"/>{look}<c:dLbls><c:dLbl><c:idx val="2"/>{label}<c:showVal val="0"/></c:dLbls>"#),
    );
    let mut book = open(&file);
    let painted = |book: &HostSession| {
        let series = chart(book, "chart1.xml").plots[0].series[0].clone();
        let labels = series.labels.map(|labels| labels.points).unwrap_or_default();
        assert_eq!(series.points.iter().map(|(at, _)| *at).collect::<Vec<_>>(), labels.iter().map(|(at, _)| *at as usize).collect::<Vec<_>>());
        series.points.first().map(|(at, paint)| (series.values[*at], paint.fill.clone().unwrap()))
    };
    let march = Some((Some(9.), "F00BAD".to_owned()));
    assert_eq!(painted(&book), march);
    let hide = |book: &mut HostSession, row: u32, hidden: bool| {
        let format = calc_doc_model::AxisFormat::default().with_hidden(hidden);
        let edit = calc_host::AxisFormatEdit::new(sheet(book), Axis::Rows, row, format).unwrap();
        act(book, SkinIntent::Edit { edits: vec![calc_host::CellEdit::AxisFormat(edit)] });
    };
    hide(&mut book, 3, true);
    assert_eq!(painted(&book), march);
    let bytes = saved(&mut book);
    let text = part_text(&bytes, CHART);
    assert!(text.contains(&format!(r#"<c:dPt><c:idx val="1"/>{look}"#)), "{text}");
    assert!(text.contains(&format!(r#"<c:dLbl><c:idx val="1"/>{label}"#)), "{text}");
    assert_eq!(painted(&open(&bytes)), march);
    // The point itself is hidden: no other point takes its color, and it comes back with it.
    hide(&mut book, 4, true);
    assert_eq!(painted(&book), None);
    assert!(!part_text(&saved(&mut book), CHART).contains("F00BAD"));
    hide(&mut book, 4, false);
    hide(&mut book, 3, false);
    assert_eq!(painted(&book), march);
    assert!(part_text(&saved(&mut book), CHART).contains(&format!(r#"<c:dPt><c:idx val="2"/>{look}"#)));
    act(&mut book, SkinIntent::Undo);
    assert_eq!(painted(&book), march);
}

/// What a chart leaves out: labels show the parts that they don't name, and an automatic date axis whose cells have no
/// date format counts names (Excel 16.0.20625, 25 December 2026).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_chart_reads_what_its_file_leaves_out() {
    let labels = |stated: &str| {
        let book = open(&with_in_series(CHARTS, &format!("<c:dLbls>{stated}</c:dLbls>")));
        let labels = chart(&book, "chart1.xml").plots[0].series[0].labels.clone().unwrap();
        [labels.value, labels.category, labels.series]
    };
    assert_eq!(labels(r#"<c:showVal val="0"/>"#), [false, true, true]);
    assert_eq!(labels(r#"<c:showVal val="1"/><c:showCatName val="0"/><c:showSerName val="0"/>"#), [true, false, false]);

    let dates = package_with_part_from(CHARTS, CHART, |xml| xml.replace("c:catAx>", "c:dateAx>"));
    let kind = |bytes: &[u8]| chart(&open(bytes), "chart1.xml").axes.iter().find(|axis| axis.kind != "valAx").unwrap().kind.clone();
    assert_eq!(kind(&dates), "catAx");
    assert_eq!(kind(&with(&dates, CHART, r#"<c:auto val="1"/>"#, r#"<c:auto val="0"/>"#)), "dateAx");
}

/// A line treats #N/A as an empty cell where the chart says so, and otherwise goes straight past it (Excel 16.0.20625,
/// 25 December 2026).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_line_treats_na_as_an_empty_cell() {
    let points = |shown: &str, setting: &str, entry: &str| {
        let bytes = package_with_part_from(CHARTS, CHART, |xml| {
            let line = replaced(&xml.replace("c:barChart>", "c:lineChart>"), "<c:dispBlanksAs", "/>", "");
            let options = format!(
                r#"<c:dispBlanksAs val="{shown}"/><c:extLst><c:ext uri="{{56B9EC1D-385E-4148-901F-78D8002777C0}}" xmlns:c16r3="http://schemas.microsoft.com/office/drawing/2017/03/chart"><c16r3:dataDisplayOptions16><c16r3:dispNaAsBlank val="{setting}"/></c16r3:dataDisplayOptions16></c:ext></c:extLst></c:chart>"#
            );
            replaced(&line, "<c:extLst", "</c:extLst>", "").replace("</c:chart>", &options)
        });
        let mut book = open(&bytes);
        enter(&mut book, 3, 2, entry);
        let view = chart(&book, "chart1.xml");
        let series = &view.plots[0].series[0];
        (series.values.clone(), series.passed.clone())
    };
    assert_eq!(points("zero", "1", "=NA()").0[1], Some(0.));
    assert_eq!(points("gap", "1", "=NA()").0[1], None);
    for shown in ["zero", "gap", "span"] {
        assert_eq!(points(shown, "1", "=NA()"), points(shown, "1", ""));
        // With the setting off a line goes past #N/A, and an empty cell is as before.
        let past = points(shown, "0", "=NA()");
        assert_eq!((past.0[1], &past.1[..]), (None, &[1][..]));
        assert_eq!(points(shown, "0", ""), points(shown, "1", ""));
    }
}

/// The saved points of a chart are those that show, numbered anew, with the values of now, as Excel 16.0.20625 writes them
/// (25 December 2026). A chart whose cells did not change stays as it was, byte for byte.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_saved_chart_holds_the_points_that_show() {
    let mut book = open(CHARTS);
    let points = |bytes: &[u8]| {
        let text = part_text(bytes, CHART);
        ["c:cat>", "c:val>"].map(|name| {
            let held = text.split(name).nth(1).unwrap();
            let count = held.split("<c:ptCount val=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
            let points = held.split("<c:pt idx=\"").skip(1).map(|point| {
                let value = point.split("<c:v>").nth(1).unwrap().split('<').next().unwrap();
                format!("{}={value}", point.split('"').next().unwrap())
            });
            format!("{count}: {}", points.collect::<Vec<_>>().join(" "))
        })
    };
    let first = points(CHARTS);
    enter(&mut book, 20, 20, "1");
    assert_eq!(part_text(&saved(&mut book), CHART), part_text(CHARTS, CHART));
    let hide = |book: &mut HostSession, hidden: bool| {
        let format = calc_doc_model::AxisFormat::default().with_hidden(hidden);
        let edit = calc_host::AxisFormatEdit::new(sheet(book), Axis::Rows, 3, format).unwrap();
        act(book, SkinIntent::Edit { edits: vec![calc_host::CellEdit::AxisFormat(edit)] });
    };
    hide(&mut book, true);
    assert_eq!(points(&saved(&mut book)), ["5: 0=Jan 1=Mar 2=Apr 3=May 4=Jun", "5: 0=12 1=9 2=22 3=15 4=27"]);
    hide(&mut book, false);
    assert_eq!(points(&saved(&mut book)), first);
    enter(&mut book, 3, 2, "=NA()");
    enter(&mut book, 4, 2, "=40+2");
    insert_row(&mut book, 2);
    assert_eq!(points(&saved(&mut book)), ["6: 0=Jan 1=Feb 2=Mar 3=Apr 4=May 5=Jun", "6: 0=12 1=#N/A 2=42 3=22 4=15 5=27"]);
}

/// Among a chart's values a text and an error count as zero and TRUE as one; among its names a number is the text that its
/// cell shows. So Excel 16.0.20625 draws them and saves them (25 December 2026).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_chart_counts_text_among_its_values() {
    let mut book = open(&with_number(r#"<c r="A3" t="s"><v>5</v>"#, "A3", 10, "1.5"));
    for (row, text) in [(2, "some text"), (3, "=\"\""), (4, "TRUE"), (5, "=1/0"), (6, "")] {
        enter(&mut book, row, 2, text);
    }
    let bytes = saved(&mut book);
    for book in [&book, &open(&bytes)] {
        let series = chart(book, "chart1.xml").plots[0].series[0].clone();
        assert_eq!(series.values, [Some(0.), Some(0.), Some(1.), Some(0.), None, Some(27.)]);
        assert_eq!(calc_host::chart::text_of(series.categories[1].as_ref().unwrap()), "150.00%");
    }
    let text = part_text(&bytes, CHART);
    let points = r#"<c:pt idx="0"><c:v>0</c:v></c:pt><c:pt idx="1"><c:v>0</c:v></c:pt><c:pt idx="2"><c:v>1</c:v></c:pt><c:pt idx="3"><c:v>0</c:v></c:pt><c:pt idx="5"><c:v>27</c:v></c:pt>"#;
    assert!(text.contains(points), "{text}");
    assert!(text.contains(r#"<c:pt idx="1"><c:v>150.00%</c:v></c:pt>"#), "{text}");
}

/// Some versions of Excel write the numbers of axes as negative; such a chart is drawn, edited and saved like any other.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__axes_with_negative_numbers_belong_to_their_plot() {
    let negative = |xml: &str| xml.replace("\"1264925584\"", "\"-87386032\"").replace("\"1264926064\"", "\"-87395280\"");
    let mut book = open(&package_with_part_from(CHARTS, CHART, negative));
    let view = chart(&book, CHART);
    assert!(calc_host::chart::axes_associated(&view), "{:?}", view.plots[0].axis_ids);
    let axis = view.axes.iter().find(|axis| axis.kind == "valAx").unwrap().id;
    let (sheet, revision) = (sheet(&book), revision(&book));
    command(&mut book, WorkbookCommand::ChartAxis {
        sheet, revision, part: view.part, axis, minimum: None, maximum: Some("100".into()), major_unit: None, reversed: false,
    });
    let bytes = saved(&mut book);
    let text = plain_text(&bytes, CHART);
    assert!(text.contains("<c:axId val=\"-87395280\"/>") && text.contains("<c:max val=\"100\"/>") && !text.contains("42075"), "{text}");
    let again = chart(&open(&bytes), CHART);
    assert_eq!(again.axes.iter().find(|held| held.id == axis).unwrap().maximum.as_deref(), Some("100"));
}

/// Each paragraph and each break of a title is a line of its own.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zjsg_6__the_lines_of_a_title_stay_apart() {
    let more = "<a:t>Column</a:t></a:r><a:br/><a:r><a:t>by region</a:t></a:r></a:p><a:p><a:r><a:t>in units</a:t></a:r>";
    let book = open(&with(CHARTS, CHART, "<a:t>Column</a:t></a:r>", more));
    assert_eq!(chart(&book, CHART).title.as_deref(), Some("Column\nby region\nin units"));
}
