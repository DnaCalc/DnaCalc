//! The built-in PivotTable styles, against what Excel gave every cell of PivotTables of many layouts (dc-j9amg).

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use super::pivot_filters::open;
use calc_doc::look::resolve_color;
use calc_doc::pivot_style::{PivotDress, PivotStyleLook, built_in_pivot_styles};
use calc_doc_model::{BorderEdge, CustomTableStyle, StyleColor, TableStyleElement, TableStyles};
use calc_host::value::CellKey;
use calc_host::{PivotDesign, SkinIntent};
use std::collections::BTreeMap;

const LAYOUTS: &[u8] = include_bytes!("fixtures/pivot/styles/pivot-styles.xlsx");
const CELLS: &[u8] = include_bytes!("fixtures/pivot/styles/cells.tsv");
const COLORS: &[u8] = include_bytes!("fixtures/pivot/styles/colors.tsv");

fn color(color: &StyleColor, theme: &[String]) -> String {
    match resolve_color(color, theme) {
        Some(calc_doc::look::LookColor::Rgb(text)) => text.trim_start_matches('#').to_uppercase(),
        other => panic!("{color:?}: {other:?}"),
    }
}

fn edge(edge: &Option<BorderEdge>, theme: &[String]) -> String {
    edge.as_ref().map_or("-".into(), |edge| {
        format!("{} {}", edge.style.as_deref().unwrap(), color(edge.color.as_ref().unwrap(), theme))
    })
}

/// A look in the words of cells.tsv.
fn told(look: &PivotStyleLook, theme: &[String]) -> String {
    [
        look.fill.as_ref().map_or("-".into(), |fill| color(fill, theme)),
        if look.bold == Some(true) { "bold" } else { "-" }.into(),
        look.font_color.as_ref().map_or("000000".into(), |ink| color(ink, theme)),
        edge(&look.borders[0], theme),
        edge(&look.borders[1], theme),
        edge(&look.borders[2], theme),
        edge(&look.borders[3], theme),
    ].join("\t")
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9amg__every_cell_of_every_layout_looks_as_in_excel() {
    let book = open(LAYOUTS);
    let host = book.host();
    // One PivotTable to a worksheet, in the order of the cases.
    let tables: Vec<_> = host.sheets().iter()
        .filter_map(|sheet| host.model().definitions().pivots().sheet(sheet.id())?.tables.first()).collect();
    let mut looks = BTreeMap::new();
    let mut layouts: Vec<&str> = Vec::new();
    let mut wrong = Vec::new();
    let mut count = 0;
    for line in std::str::from_utf8(CELLS).unwrap().lines().filter(|line| !line.starts_with('#')) {
        if let Some((number, look)) = line.strip_prefix("look\t").and_then(|line| line.split_once('\t')) {
            looks.insert(number, look);
            continue;
        }
        let mut parts = line.split('\t');
        let (layout, style) = (parts.next().unwrap(), parts.next().unwrap());
        if layouts.last() != Some(&layout) {
            layouts.push(layout);
        }
        let mut table = tables[layouts.len() - 1].clone();
        // Excel saved the last style of the six.
        assert_eq!(table.style.as_ref().unwrap().attributes["name"], "PivotStyleDark5");
        table.style.as_mut().unwrap().attributes.insert("name".into(), style.into());
        let dress = PivotDress::new(&table, host.styles()).unwrap();
        for row in parts {
            let mut numbers = row.split(' ');
            let mut place = || numbers.next().unwrap().parse::<u32>().unwrap();
            let (row, first) = (place(), place());
            for (at, excel) in numbers.enumerate() {
                let at = CellKey::new(table.area.first().sheet(), row, first + at as u32).unwrap();
                let look_at = |row, column| dress.look(CellKey::new(at.sheet(), row, column).ok()?, host.theme_colours());
                // Beside the report filters the style gives nothing, and Excel tells the line of the cell next to it.
                let look = look_at(at.row(), at.column()).unwrap_or_else(|| {
                    let line = |row, column, side: usize| look_at(row, column).and_then(|look| look.borders[side].clone());
                    PivotStyleLook {
                        borders: [
                            line(at.row(), at.column() - 1, 3), line(at.row() - 1, at.column(), 2),
                            line(at.row() + 1, at.column(), 1), line(at.row(), at.column() + 1, 0),
                        ],
                        ..Default::default()
                    }
                });
                let look = told(&look, host.theme_colours());
                count += 1;
                if look != looks[excel] {
                    wrong.push(format!("{layout} {style} {}:{}: Excel {}, DNA Calc {look}", at.row(), at.column(), looks[excel]));
                }
            }
        }
    }
    assert_eq!((layouts.len(), count), (tables.len(), 7224));
    assert!(wrong.is_empty(), "{} of {count}:\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
}

/// Every color the 84 styles use, in the Office theme.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9amg__the_shades_of_the_styles_are_excels() {
    let book = open(LAYOUTS);
    let mut count = 0;
    for line in std::str::from_utf8(COLORS).unwrap().lines().filter(|line| !line.starts_with('#')) {
        let (shade, excel) = line.split_once('\t').unwrap();
        let (theme, tint) = shade.split_once(':').unwrap_or((shade, "0"));
        let shade = StyleColor { theme: Some(theme.into()), tint: Some(tint.into()), ..Default::default() };
        assert_eq!(color(&shade, book.host().theme_colours()), excel, "{line}");
        count += 1;
    }
    assert_eq!(count, 46);
    let names: Vec<_> = built_in_pivot_styles().collect();
    assert_eq!((names.len(), names[0], names[83]), (84, "PivotStyleLight1", "PivotStyleDark28"));
}

/// A PivotTable keeps its colors when its grand totals go, and a workbook's own style is drawn too.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9amg__colors_follow_the_layout_and_the_workbooks_own_styles() {
    let mut book = open(LAYOUTS);
    let table = book.host().model().definitions().pivots().tables().next().unwrap().clone();
    let corner = table.area.first();
    let before = book.host().pivot_style_look(corner).unwrap();
    assert!(before.fill.is_some());
    let edits = calc_host::prepare_pivot_design(book.host(), corner, &PivotDesign::GrandTotals { rows: false, columns: false }).unwrap();
    assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
    let after = book.host().model().definitions().pivots().tables().next().unwrap().area;
    assert!(after.last().row() < table.area.last().row() && after.last().column() < table.area.last().column());
    assert_eq!(book.host().pivot_style_look(corner), Some(before));
    // What was the grand total's row has no look, and the last item's row none of the grand total's.
    assert_eq!(book.host().pivot_style_look(table.area.last()), None);
    assert_ne!(book.host().pivot_style_look(after.last()).unwrap().bold, Some(true));

    let mut styles = calc_doc_model::StyleTable::clone(book.host().styles());
    let format = styles.differential_formats.len() as u32;
    let ink = StyleColor { rgb: Some("FF123456".into()), ..Default::default() };
    styles.differential_formats.push(calc_doc_model::DifferentialFormat {
        font: Some(calc_doc_model::Font { italic: true, color: Some(ink.clone()), ..Default::default() }),
        ..Default::default()
    });
    styles.table_styles.get_or_insert_with(|| TableStyles {
        count: None, default_table_style: None, default_pivot_style: None, custom: Vec::new(),
    }).custom.push(CustomTableStyle {
        name: "Ours".into(), table: false, pivot: true,
        elements: vec![TableStyleElement { region: "secondRowStripe".into(), size: 1, format: Some(format) }],
    });
    let mut table = table;
    let shown = &mut table.style.as_mut().unwrap().attributes;
    shown.insert("name".into(), "ours".into());
    shown.insert("showRowStripes".into(), "1".into());
    let dress = PivotDress::new(&table, &styles).unwrap();
    let column = corner.column();
    let inks: Vec<_> = (corner.row()..=table.area.last().row())
        .map(|row| dress.look(CellKey::new(corner.sheet(), row, column).unwrap(), &[]).unwrap())
        .map(|look| (look.italic, look.font_color)).collect();
    let plain = (None, None);
    assert_eq!(inks, [plain.clone(), plain.clone(), plain.clone(), (Some(true), Some(ink)), plain]);
}
