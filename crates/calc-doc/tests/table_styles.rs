//! dc-s9mzo: the built-in table styles, a workbook's own, and how the parts of a style lie over each other.

#![allow(non_snake_case)]

mod cdoc_m1_1_support;

use calc_doc::look::LookColor;
use calc_doc::table_style::{TableDress, TableRow, TableShape, built_in_table_styles};
use calc_doc_model::{Border, BorderEdge, StyleTable, TableStyle};
use cdoc_m1_1_support::{RawEntry, build_zip, d1::*};

/// A theme with a colour of its own in each place: lt1 and dk1 lead as the scheme orders them.
fn theme() -> Vec<String> {
    ["000000", "FFFFFF", "44546A", "E7E6E6", "4472C4", "ED7D31", "A5A5A5", "FFC000", "5B9BD5", "70AD47", "0563C1", "954F72"]
        .map(str::to_owned).to_vec()
}

fn style(name: &str) -> TableStyle {
    TableStyle { name: Some(name.into()), row_stripes: true, ..Default::default() }
}

const SHAPE: TableShape = TableShape { header: true, data_rows: 3, totals: true, columns: 3 };

fn line(edge: &Option<BorderEdge>) -> Option<&str> {
    edge.as_ref()?.style.as_deref()
}

fn lines(border: &Option<Border>) -> [Option<&str>; 4] {
    border.as_ref().map_or([None; 4], |border| [line(&border.left), line(&border.right), line(&border.top), line(&border.bottom)])
}

fn rgb(color: &Option<LookColor>) -> Option<String> {
    match color.as_ref()? {
        LookColor::Rgb(rgb) => Some(rgb.trim_start_matches('#').to_ascii_uppercase()),
        LookColor::Indexed(index) => Some(format!("index {index}")),
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_s9mzo__every_built_in_style_dresses_a_table() {
    let names: Vec<_> = built_in_table_styles().collect();
    let expected: Vec<_> = [("Light", 21), ("Medium", 28), ("Dark", 11)].into_iter()
        .flat_map(|(kind, count)| (1..=count).map(move |number| format!("TableStyle{kind}{number}"))).collect();
    assert_eq!(names, expected);
    for name in names {
        let dress = TableDress::new(&style(name), &StyleTable::default(), &theme()).expect(name);
        // Dark 8 to 11 fill their header without bold text.
        let header = dress.look(SHAPE, TableRow::Header, 0);
        assert!(header.bold == Some(true) || header.fill.is_some() && name.starts_with("TableStyleDark"), "{name}");
        let (one, two) = (dress.look(SHAPE, TableRow::Data(0), 1), dress.look(SHAPE, TableRow::Data(1), 1));
        assert!(one != two || lines(&one.border)[2].is_some(), "{name} has row stripes");
    }
    for name in ["", "TableStyleMedium29", "None"] {
        assert!(TableDress::new(&style(name), &StyleTable::default(), &theme()).is_none(), "{name}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_s9mzo__the_parts_of_a_style_lie_over_each_other() {
    let dress = |style: &TableStyle| TableDress::new(style, &StyleTable::default(), &theme()).unwrap();
    let medium = dress(&style("TableStyleMedium2"));
    let header = medium.look(SHAPE, TableRow::Header, 1);
    assert_eq!((rgb(&header.fill).as_deref(), rgb(&header.font_color).as_deref()), (Some("4472C4"), Some("FFFFFF")));
    // The first, third, … data rows are striped.
    assert!(medium.look(SHAPE, TableRow::Data(0), 1).fill.is_some());
    assert!(medium.look(SHAPE, TableRow::Data(1), 1).fill.is_none());
    assert_eq!(medium.look(SHAPE, TableRow::Data(1), 1).bold, None);
    // Lines between rows, none between columns, and an outline.
    assert_eq!(lines(&medium.look(SHAPE, TableRow::Data(1), 0).border), [Some("thin"), None, Some("thin"), Some("thin")]);
    assert_eq!(lines(&medium.look(SHAPE, TableRow::Data(1), 2).border), [None, Some("thin"), Some("thin"), Some("thin")]);
    // The double line of the total row wins over the thin one between rows, in both cells it is shared by.
    assert_eq!(lines(&medium.look(SHAPE, TableRow::Totals, 1).border)[2], Some("double"));
    assert_eq!(lines(&medium.look(SHAPE, TableRow::Data(2), 1).border)[3], Some("double"));
    // The switches.
    let mut columns = TableStyle { row_stripes: false, column_stripes: true, first_column: true, ..style("TableStyleMedium2") };
    let look = dress(&columns);
    assert!(look.look(SHAPE, TableRow::Data(1), 0).fill.is_some());
    assert!(look.look(SHAPE, TableRow::Data(1), 1).fill.is_none());
    assert_eq!(look.look(SHAPE, TableRow::Data(1), 0).bold, Some(true));
    assert_eq!(look.look(SHAPE, TableRow::Data(1), 2).bold, None);
    // The header is laid over the first column, and the first column over the stripes.
    columns.name = Some("TableStyleMedium8".into());
    let look = dress(&columns);
    assert_eq!(rgb(&look.look(SHAPE, TableRow::Data(1), 0).fill).as_deref(), Some("000000"));
    assert_eq!(lines(&look.look(SHAPE, TableRow::Header, 0).border)[3], Some("thick"));
    // Without a header row, the first data row is the top of the table.
    let bare = TableShape { header: false, totals: false, ..SHAPE };
    assert_eq!(lines(&dress(&style("TableStyleLight1")).look(bare, TableRow::Data(0), 1).border), [None, None, Some("thin"), None]);
    assert_eq!(lines(&dress(&style("TableStyleLight1")).look(bare, TableRow::Data(2), 1).border), [None, None, None, Some("thin")]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_s9mzo__a_workbooks_own_style_is_read_and_drawn() {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let types = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    let package = "http://schemas.openxmlformats.org/package/2006";
    let parts = [
        ("[Content_Types].xml", format!(r#"<Types xmlns="{package}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{types}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{types}.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="{types}.styles+xml"/></Types>"#)),
        ("_rels/.rels", format!(r#"<Relationships xmlns="{package}/relationships"><Relationship Id="rId1" Type="{rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#)),
        ("xl/workbook.xml", format!(r#"<workbook xmlns="{main}" xmlns:r="{rel}"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#)),
        ("xl/_rels/workbook.xml.rels", format!(r#"<Relationships xmlns="{package}/relationships"><Relationship Id="rId1" Type="{rel}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{rel}/styles" Target="styles.xml"/></Relationships>"#)),
        ("xl/worksheets/sheet1.xml", format!(r#"<worksheet xmlns="{main}"><sheetData/></worksheet>"#)),
        ("xl/styles.xml", format!(r#"<styleSheet xmlns="{main}"><fonts count="1"><font/></fonts><fills count="1"><fill/></fills><borders count="1"><border/></borders><cellXfs count="1"><xf fontId="0"/></cellXfs><dxfs count="2"><dxf><fill><patternFill><bgColor rgb="FF112233"/></patternFill></fill></dxf><dxf><border><left style="thick"><color rgb="FFAA0000"/></left><vertical style="hair"><color rgb="FF00BB00"/></vertical></border></dxf></dxfs><tableStyles count="2" defaultTableStyle="Ours"><tableStyle name="Pivots" table="0" count="1"><tableStyleElement type="wholeTable" dxfId="0"/></tableStyle><tableStyle name="Ours" pivot="0" count="3"><tableStyleElement type="wholeTable" dxfId="1"/><tableStyleElement type="firstRowStripe" size="2" dxfId="0"/><tableStyleElement type="pageFieldLabels" dxfId="0"/></tableStyle></tableStyles></styleSheet>"#)),
    ];
    let entries: Vec<RawEntry> = parts.iter().map(|(name, text)| RawEntry::stored(name, text.as_bytes())).collect();
    let loaded = load(&build_zip(&entries));
    let styles = loaded.styles();
    let own = &styles.table_styles.as_ref().unwrap().custom;
    assert_eq!(own.iter().map(|style| (style.name.as_str(), style.table, style.pivot)).collect::<Vec<_>>(),
        [("Pivots", false, true), ("Ours", true, false)]);
    let theme = theme();
    let dress = TableDress::new(&style("ours"), styles, &theme).unwrap();
    // Two rows in the first stripe, one in the second.
    let filled = |row| dress.look(TableShape { data_rows: 5, ..SHAPE }, TableRow::Data(row), 1).fill.is_some();
    assert_eq!([0, 1, 2, 3, 4].map(filled), [true, true, false, true, true]);
    let look = dress.look(SHAPE, TableRow::Data(0), 0);
    assert_eq!(rgb(&look.fill).as_deref(), Some("112233"));
    assert_eq!(lines(&look.border), [Some("thick"), Some("hair"), None, None]);
    // The colour of the inner line stays with it, and not with the side read before it.
    let border = look.border.unwrap();
    assert_eq!(border.left.unwrap().color.unwrap().rgb.as_deref(), Some("FFAA0000"));
    assert_eq!(border.right.unwrap().color.unwrap().rgb.as_deref(), Some("FF00BB00"));
    // `table="0"` says only that the style is not offered for tables: one that has it is dressed (Excel 16.0.20729,
    // "The header's color" in calc-host-vba's fixtures/table-styles/excel.tsv).
    assert!(TableDress::new(&style("Pivots"), styles, &theme).is_some());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_s9mzo__a_built_in_cell_style_joins_a_workbook_once() {
    use calc_doc::cell_styles::{built_in_cell_styles, use_cell_style};
    assert_eq!(built_in_cell_styles().len(), 49);
    let mut table = StyleTable::default();
    let normal = use_cell_style(&mut table, "Normal").unwrap();
    assert_eq!((table.cell_styles[normal].xf_id, table.cell_style_formats.len()), (0, 1));
    let good = use_cell_style(&mut table, "Good").unwrap();
    assert_eq!(use_cell_style(&mut table, "good"), Some(good));
    let format = &table.cell_style_formats[table.cell_styles[good].xf_id as usize];
    assert!(format.apply_font && format.apply_fill && !format.apply_number_format && !format.apply_border);
    let percent = use_cell_style(&mut table, "Percent").unwrap();
    let format = &table.cell_style_formats[table.cell_styles[percent].xf_id as usize];
    assert_eq!((format.number_format_id, format.apply_number_format, format.apply_fill), (Some(9), true, false));
    assert_eq!(table.cell_styles.len(), 3);
    assert_eq!(use_cell_style(&mut table, "No Such Style"), None);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_s9mzo__the_built_in_cell_styles_are_as_excel_16_writes_them() {
    use calc_doc::cell_styles::use_cell_style;
    let loaded = load(include_bytes!("fixtures/dc_4j0e/FormsWorkbook.xlsm"));
    let excel = loaded.styles();
    let mut table = StyleTable::clone(excel);
    table.cell_styles.retain(|style| style.builtin_id == Some(0));
    let mut compared = 0;
    for theirs in excel.cell_styles.iter().filter(|style| style.builtin_id != Some(0)) {
        let index = use_cell_style(&mut table, &theirs.name).unwrap();
        let ours = &table.cell_style_formats[table.cell_styles[index].xf_id as usize];
        let wanted = &excel.cell_style_formats[theirs.xf_id as usize];
        let sets = |format: &calc_doc_model::CellFormat| [
            format.apply_number_format, format.apply_font, format.apply_fill,
            format.apply_border, format.apply_alignment, format.apply_protection,
        ];
        assert_eq!(sets(ours), sets(wanted), "{}", theirs.name);
        let font = |id: Option<u32>| {
            let mut font = table.fonts[id.unwrap_or(0) as usize].clone();
            // The host states the name of the theme's heading font.
            if font.scheme.as_deref() == Some("major") { font.name = None; }
            font
        };
        let fill = |id: Option<u32>| table.fills[id.unwrap_or(0) as usize].fg_color.clone();
        // A side without a line is written as an empty element.
        let border = |id: Option<u32>| {
            let border = &table.borders[id.unwrap_or(0) as usize];
            [&border.left, &border.right, &border.top, &border.bottom].map(|edge| edge.clone().filter(|edge| edge.style.is_some()))
        };
        assert_eq!(font(ours.font_id), font(wanted.font_id), "{}", theirs.name);
        assert_eq!(fill(ours.fill_id), fill(wanted.fill_id), "{}", theirs.name);
        assert_eq!(border(ours.border_id), border(wanted.border_id), "{}", theirs.name);
        compared += 1;
    }
    assert_eq!(compared, 41);
}
