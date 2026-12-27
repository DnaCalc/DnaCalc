//! Every dialog, every ribbon tab and the File page drawn as on a Windows screen: no text may miss a part of its letters.
#![cfg(not(target_arch = "wasm32"))]

use calc_skin::{Answer, Coverage, SourceRef, WorkbookProperties};
use calc_skin::grid::Area;
use dna_kit::dialog::{self, Target};
use dna_kit::dialogs::FAMILIES;

mod page;
use page::Page;

/// Native-only: opens each dialog over a real workbook session.
#[test]
fn no_dialog_cuts_its_text() {
    dna_forms::measure_as_windows().unwrap();
    let page = Page::open();
    let session = page.session;
    for (row, line) in [["Region", "Quantity", "Day"], ["Paarl", "12", "2026-12-27"], ["Glasgow", "7", "2026-12-28"]].iter().enumerate() {
        for (column, text) in line.iter().enumerate() {
            let at = page.at(row as u32 + 1, column as u32 + 1);
            session.select_cell(at);
            page.settle();
            session.begin_edit(at, Some((*text).into()));
            session.commit_edit();
            page.settle();
        }
    }
    let area = Area(page.at(1, 1), page.at(3, 3));
    let mut selection = session.selection().unwrap();
    selection.target = SourceRef::Cells { sheet: page.sheet, areas: vec![area] };
    selection.active = Some(area.0);
    session.select(selection);
    page.settle();

    let mut found = Vec::new();
    let mut looked = 0;
    for family in FAMILIES {
        // A dialog that needs a chart, a PivotTable or the like opens over the cells all the same: its own words show.
        if session.command(family.command).is_err() || dialog::state(session).is_none_or(|state| state.spec.id != family.id) {
            dialog::open_with_target(session, family, || Target::selection(session)).unwrap_or_else(|reason| panic!("{}: {reason}", family.id));
        }
        page.settle();
        dialog::poll(session);
        page.settle();
        let tabs: Vec<_> = dialog::state(session).unwrap().spec.tabs.iter().map(|tab| tab.id).collect();
        for tab in tabs {
            dialog::show(session, tab);
            let form = dialog::drawn(session).unwrap();
            let cut = dna_forms::cut_text(&form).unwrap_or_else(|reason| panic!("{}: {reason}", family.id));
            looked += 1;
            found.extend(cut.into_iter().map(|cut| format!("{} ({tab}): {cut}", family.id)));
        }
        dialog::close(session);
        page.settle();
    }
    assert!(looked > FAMILIES.len(), "{looked}");
    assert!(found.is_empty(), "{} texts:\n{}", found.len(), found.join("\n"));
}

/// Native-only: draws the ribbon over a real workbook session.
#[test]
fn no_ribbon_tab_cuts_its_text() {
    dna_forms::measure_as_windows().unwrap();
    let page = Page::open();
    let mut found = Vec::new();
    // A wide window, one in which groups give way, and one without room for three lines.
    for (width, low) in [(2_400.0, false), (1_100.0, false), (600.0, false), (1_100.0, true)] {
        let tabs = dna_kit::command_bar::ribbon_forms(page.session, "excel-365-win-en-us", width, low);
        assert!(tabs.len() > 8, "{}", tabs.len());
        for (tab, form) in tabs {
            let cut = dna_forms::cut_text(&form).unwrap_or_else(|reason| panic!("{tab}: {reason}"));
            found.extend(cut.into_iter().map(|cut| format!("{tab} in {width}: {cut}")));
        }
    }
    assert!(found.is_empty(), "{} texts:\n{}", found.len(), found.join("\n"));
}

/// Native-only: draws the File page over a real workbook session.
#[test]
fn the_file_page_does_not_cut_its_text() {
    dna_forms::measure_as_windows().unwrap();
    let page = Page::open();
    let text = |text: &str| Some(text.to_owned());
    let body = WorkbookProperties {
        title: text("Quarterly report, by region"), author: text("Peggy"), comments: text(&"Only for page (g). ".repeat(20)), ..WorkbookProperties::default()
    };
    let answer = Answer { stamp: page.session.stamp().unwrap(), coverage: Coverage::Complete, body };
    for (name, form) in dna_shell::workbook::file_page::forms(page.session, (150.0, 500.0), (420.0, 500.0), answer) {
        assert_eq!(dna_forms::cut_text(&form).unwrap(), [""; 0], "{name}");
    }
}
