//! The custom views of a file that Excel 16.0.20729 saved (27 December 2026), without its printers' settings.
mod cdoc_m1_1_support;

use cdoc_m1_1_support::d1::load;

#[test]
fn the_views_that_excel_kept_are_read() {
    let book = load(include_bytes!("fixtures/custom_views/excel.xlsx"));
    let sheets: Vec<_> = book.sheets().iter().map(|sheet| sheet.id()).collect();
    let views = book.custom_views().unwrap();
    let kept: Vec<_> = views.iter().map(|view| (view.name.as_str(), view.print, view.rows_and_columns, view.active)).collect();
    assert_eq!(kept, [
        ("Print only", true, false, Some(sheets[1])),
        ("Rows only", false, true, Some(sheets[1])),
        ("Dressed", true, true, Some(sheets[1])),
        ("Plain", true, true, Some(sheets[0])),
    ]);
    let look = |view: usize, sheet: usize| &views[view].sheets[&sheets[sheet]];
    assert!(views.iter().all(|view| view.sheets.len() == 3));
    let dressed = look(2, 1);
    assert_eq!((dressed.attributes["scale"].as_str(), dressed.attributes["topLeftCell"].as_str()), ("80", "B4"));
    assert_eq!(dressed.selections[0]["activeCell"], "B7");
    assert!(dressed.filter.is_some() && look(1, 1).filter.is_some());
    assert!(look(0, 1).filter.is_none() && look(3, 1).filter.is_none());
    assert_eq!(views[2].name_stem(), "Z_52569FDC_772E_4FF0_A3BC_CBD864E05BEA_.wvu.");
}
