//! Commands on a group of worksheets (dc-971p.74), against the real workbook service: each one is one edit on every
//! selected sheet, planned by that sheet's own cells, and one Undo takes it back.
#![cfg(not(target_arch = "wasm32"))]

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{Refusal, SourceRef, WorkbookPort};
use dna_kit::Focus;

mod page;
use page::{Page, format_of};

/// Three sheets, the first and the last grouped; the one between them must never change.
struct Group {
    page: Page,
    first: Sheet,
    between: Sheet,
    last: Sheet,
}

fn at(sheet: Sheet, row: u32, column: u32) -> Key {
    Key(sheet.0, sheet.1, row, column)
}

impl Group {
    /// `cells` are entered on every sheet; the last sheet's numbers are ten times the first's.
    fn with(cells: &[(u32, u32, &str, &str)]) -> Self {
        let page = Page::open();
        assert!(page.press("Shift+F11", Focus::Stage));
        assert!(page.press("Shift+F11", Focus::Stage));
        let sheets = page.session.summary().unwrap().sheets;
        let group = Self { first: sheets[0].sheet, between: sheets[1].sheet, last: page.sheet, page };
        for &(row, column, first, last) in cells {
            for (sheet, text) in [(group.first, first), (group.between, first), (group.last, last)] {
                group.page.session.select_cell(at(sheet, row, column));
                group.page.settle();
                group.page.session.begin_edit(at(sheet, row, column), Some(text.into()));
                group.page.session.commit_edit();
                group.page.settle();
            }
        }
        group.page.session.select_cell(at(group.first, 1, 1));
        group.page.settle();
        group.page.session.group_worksheets(vec![group.first, group.last]);
        group.page.settle();
        group
    }

    fn select(&self, from: (u32, u32), to: (u32, u32)) {
        let mut selection = self.page.session.selection().unwrap();
        let area = Area(at(self.first, from.0, from.1), at(self.first, to.0, to.1));
        selection.target = SourceRef::Cells { sheet: self.first, areas: vec![area] };
        selection.active = Some(area.0);
        self.page.session.select(selection);
        self.page.settle();
        assert_eq!(self.page.session.selection().unwrap().grouped, [self.first, self.last]);
    }

    fn shown(&self, row: u32, column: u32) -> [String; 3] {
        [self.first, self.between, self.last].map(|sheet| self.page.shown(at(sheet, row, column)))
    }

    /// Runs `command` as one edit of the group and hands its result to `check`; Undo, Redo and Undo follow.
    fn once(&self, command: &'static str, check: impl Fn()) {
        self.edit(command, || self.page.session.command(command).unwrap(), check);
    }

    fn edit(&self, name: &str, run: impl FnOnce(), check: impl Fn()) {
        let session = self.page.session;
        let cells = || (1..=8).flat_map(|row| (1..=5).map(move |column| (row, column)))
            .map(|(row, column)| self.shown(row, column)).collect::<Vec<_>>();
        let (before, model) = (cells(), session.stamp().unwrap().model.0);
        run();
        self.page.settle();
        assert_eq!(session.stamp().unwrap().model.0, model + 1, "{name}: {:?}, {}", session.last_refusal(), session.notice());
        assert_eq!(session.selection().unwrap().grouped, [self.first, self.last], "{name} keeps the group");
        check();
        assert!(self.page.press("Ctrl+z", Focus::Stage));
        self.page.settle();
        assert_eq!(cells(), before, "{name}: one Undo restores every sheet");
        assert!(self.page.press("Ctrl+y", Focus::Stage));
        self.page.settle();
        check();
        assert!(self.page.press("Ctrl+z", Focus::Stage));
        self.page.settle();
        session.group_worksheets(vec![self.first, self.last]);
        self.page.settle();
    }

    fn merged(&self) -> [usize; 3] {
        let sheets = [self.first, self.between, self.last];
        self.page.host.with_session(calc_skin::SelectionCause::Open, |book| {
            sheets.map(|sheet| book.host().merged_areas(sheet.id()).len())
        })
    }
}

fn same(text: &str, between: &str) -> [String; 3] {
    [text, between, text].map(str::to_owned)
}

fn each(first: &str, between: &str, last: &str) -> [String; 3] {
    [first, between, last].map(str::to_owned)
}

/// Native-only: runs the Classic shell with its in-process workbook service.
#[test]
fn rows_columns_and_cells_are_inserted_and_deleted_on_every_sheet_of_the_group() {
    let group = Group::with(&[(1, 1, "1", "10"), (2, 1, "2", "20"), (3, 1, "=A1+A2", "=A1+A2"), (1, 2, "b", "B")]);
    group.select((2, 1), (2, 1));
    group.once("classic.insert-rows", || {
        assert_eq!(group.shown(2, 1), each("", "2", ""));
        assert_eq!(group.shown(4, 1), each("3", "", "30"));
    });
    group.select((1, 1), (1, 1));
    group.once("classic.insert-columns", || {
        assert_eq!(group.shown(1, 2), each("1", "b", "10"));
        assert_eq!(group.shown(3, 2), each("3", "", "30"));
    });
    group.once("classic.delete-columns", || assert_eq!(group.shown(1, 1), each("b", "1", "B")));
    group.once("classic.delete-rows", || {
        assert_eq!(group.shown(1, 1), each("2", "1", "20"));
        assert_eq!(group.shown(2, 1), each("#REF!", "2", "#REF!"));
    });
}

/// Native-only: runs the Classic shell with its in-process workbook service.
#[test]
fn merge_fill_and_indent_follow_each_sheets_own_cells() {
    let group = Group::with(&[(1, 1, "1", "10"), (2, 1, "2", "20"), (1, 3, "title", "TITLE")]);
    group.select((1, 3), (1, 4));
    group.once("classic.merge-center", || {
        assert_eq!(group.merged(), [1, 0, 1]);
        for sheet in [group.first, group.last] {
            let title = Area(at(sheet, 1, 3), at(sheet, 1, 3));
            assert_eq!(format_of(&group.page, title).common.horizontal, Some(calc_skin::HorizontalAlignment::Center));
        }
    });
    group.select((1, 1), (4, 1));
    group.once("grid.fill-down", || assert_eq!(group.shown(4, 1), each("1", "", "10")));
    group.once("grid.increase-indent", || {
        for (sheet, indent) in [(group.first, 1), (group.between, 0), (group.last, 1)] {
            assert_eq!(format_of(&group.page, Area(at(sheet, 2, 1), at(sheet, 2, 1))).common.indent, Some(indent));
        }
    });
}

/// Native-only: runs the Classic shell with its in-process workbook service.
#[test]
fn paste_special_repeats_each_sheets_copy_and_a_cut_moves_each_sheets_cells() {
    let group = Group::with(&[
        (1, 1, "1", "10"), (2, 1, "=A1*2", "=A1*2"), (1, 3, "5", "50"), (2, 3, "7", "70"), (4, 1, "=A2", "=A2"),
    ]);
    group.select((1, 1), (2, 1));
    assert!(group.page.press("Ctrl+b", Focus::Stage));
    group.page.session.command("classic.copy-cells").unwrap();
    group.page.settle();
    group.select((1, 5), (1, 5));
    group.once("classic.paste-values", || {
        assert_eq!(group.shown(2, 5), each("2", "", "20"));
        assert_eq!(format_of(&group.page, Area(at(group.last, 1, 5), at(group.last, 1, 5))).common.bold, Some(false));
    });
    group.once("classic.paste-transpose", || {
        assert_eq!(group.shown(1, 5), each("1", "", "10"));
        assert_eq!(group.shown(2, 5), same("", ""));
    });
    group.once("classic.paste-formatting", || {
        for sheet in [group.first, group.last] {
            assert_eq!(format_of(&group.page, Area(at(sheet, 2, 5), at(sheet, 2, 5))).common.bold, Some(true));
        }
        assert_eq!(group.shown(1, 5), same("", ""));
    });
    group.once("classic.paste-link", || assert_eq!(group.shown(2, 5), each("2", "", "20")));

    group.select((1, 1), (2, 1));
    assert!(group.page.press("Ctrl+x", Focus::Stage));
    group.select((5, 2), (5, 2));
    group.edit("cut and paste", || { assert!(group.page.press("Ctrl+v", Focus::Stage)); }, || {
        assert_eq!(group.shown(1, 1), each("", "1", ""));
        assert_eq!(group.shown(6, 2), each("2", "", "20"));
        assert_eq!(group.shown(4, 1), each("2", "2", "20"), "the readers follow the moved cells");
    });

    group.select((1, 1), (1, 1));
    group.page.session.command("classic.format-painter").unwrap();
    group.page.settle();
    group.select((1, 3), (1, 3));
    group.once("classic.paint-formats", || {
        assert_eq!(group.shown(1, 3), each("5", "5", "50"));
        for sheet in [group.first, group.last] {
            assert_eq!(format_of(&group.page, Area(at(sheet, 1, 3), at(sheet, 1, 3))).common.bold, Some(true));
        }
    });

    // The same tabs have to be selected when the cut arrives.
    group.select((1, 1), (1, 1));
    assert!(group.page.press("Ctrl+x", Focus::Stage));
    group.page.session.group_worksheets(vec![group.first, group.between]);
    group.page.settle();
    let model = group.page.session.stamp().unwrap().model;
    assert!(group.page.press("Ctrl+v", Focus::Stage));
    group.page.settle();
    assert_eq!(group.page.session.stamp().unwrap().model, model);
}

/// Native-only: runs the Classic shell with its in-process workbook service.
#[test]
fn page_setup_changes_every_sheet_of_the_group_but_not_the_print_area() {
    use calc_skin::{ModelChange, PageOrientation, PageSettings, query::{self, Query}};
    let group = Group::with(&[(1, 1, "1", "10")]);
    let session = group.page.session;
    let target = || dna_kit::dialog::Target::selection(session).unwrap();
    let submit = |settings| session.submit(target().batch("Page Setup", ModelChange::PageSetup {
        sheet: group.first, settings: Box::new(settings),
    }));
    let landscape = || [group.first, group.between, group.last].map(|sheet| {
        let answer = group.page.port.ask(query::PageSetupOf { sheet }.request(), page::BUDGET).unwrap();
        query::PageSetupOf::decode(answer).unwrap().body.orientation == Some(PageOrientation::Landscape)
    });
    let turned = PageSettings { orientation: Some(PageOrientation::Landscape), ..Default::default() };
    group.edit("page setup", || { submit(turned.clone()); }, || assert_eq!(landscape(), [true, false, true]));
    assert_eq!(landscape(), [false; 3]);

    let model = session.stamp().unwrap().model;
    submit(PageSettings { print_area: Some("A1:B2".into()), ..turned });
    group.page.settle();
    assert_eq!(session.stamp().unwrap().model, model);
    assert!(matches!(session.last_refusal(), Some(Refusal::NotModelled { .. })));
}

/// Native-only: runs the Classic shell with its in-process workbook service.
#[test]
fn a_command_the_group_cannot_repeat_changes_no_sheet() {
    let group = Group::with(&[(1, 1, "1", "10")]);
    let model = group.page.session.stamp().unwrap().model;
    group.page.session.command("grid.toggle-filter").ok();
    group.page.settle();
    assert_eq!(group.page.session.stamp().unwrap().model, model);
    assert!(matches!(group.page.session.last_refusal(), Some(Refusal::NotModelled { .. } | Refusal::Excel { .. })));
}

/// Native-only: cells copied from worksheets side by side go to the selected ones of another workbook in their order, and
/// from others not at all (Excel 16.0.20729, 1 January 2027). A sheet's number is its workbook's own and changes when the
/// file is opened again, so it cannot say which tab is meant (sheet-prices of the reviewer's findings).
#[test]
fn a_group_pastes_in_order_into_another_workbook_whichever_was_reopened() {
    let tabs = |page: &Page| -> [Sheet; 3] {
        let sheets = page.session.summary().unwrap().sheets;
        assert_eq!(sheets.iter().map(|sheet| sheet.name.as_str()).collect::<Vec<_>>(), ["Sheet3", "Sheet2", "Sheet1"]);
        [0, 1, 2].map(|tab| sheets[tab].sheet)
    };
    let three_tabs = |page: &Page, column, texts: [&str; 3]| {
        assert!(page.press("Shift+F11", Focus::Stage));
        assert!(page.press("Shift+F11", Focus::Stage));
        for (sheet, text) in tabs(page).into_iter().zip(texts) {
            page.session.select_cell(at(sheet, 1, column));
            page.settle();
            page.session.begin_edit(at(sheet, 1, column), Some(text.into()));
            page.session.commit_edit();
            page.settle();
        }
    };
    // The workbook of `page` as a file, opened in `to`.
    let reopen = |page: &Page, to: &Page, name: &str| {
        let mut bytes = Vec::new();
        page.host.with_session(calc_skin::SelectionCause::Open, |book| {
            book.save_copy(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
        });
        to.session.open(name.into(), bytes);
        to.settle();
    };
    let group = |page: &Page, picked: [usize; 2], active: usize| {
        page.host.runtime().activate_workbook(page.host.shown_workbook().unwrap());
        page.settle();
        let sheets = tabs(page);
        // A cell of another worksheet is not taken while several are selected.
        page.session.group_worksheets(Vec::new());
        page.settle();
        page.session.select_cell(at(sheets[active], 1, 1));
        page.settle();
        page.session.group_worksheets(picked.map(|tab| sheets[tab]).to_vec());
        page.settle();
        assert_eq!(page.session.selection().unwrap().grouped, picked.map(|tab| sheets[tab]), "{:?}", page.session.last_refusal());
    };
    for (source_reopened, dest_reopened) in [(false, false), (true, false), (false, true), (true, true)] {
        for active in [0, 1] {
            for command in ["classic.paste-all", "classic.paste-values", "classic.paste-link"] {
                let case = format!("reopened {source_reopened} {dest_reopened}, tab {active}, {command}");
                let made = Page::open();
                three_tabs(&made, 1, ["17", "19", "29"]);
                let source = Page::open();
                if source_reopened {
                    reopen(&made, &source, "Prices.xlsx");
                } else {
                    three_tabs(&source, 1, ["17", "19", "29"]);
                }
                source.host.keep_to_own_window(&Default::default());
                let other = source.host.make_empty_beside().unwrap();
                let dest = Page::on(source.host.beside(other).unwrap(), dna_view_classic::install, Default::default());
                if dest_reopened {
                    let orders = Page::open();
                    three_tabs(&orders, 2, ["=A1*2", "=A1*3", "=A1*4"]);
                    reopen(&orders, &dest, "Orders.xlsx");
                } else {
                    three_tabs(&dest, 2, ["=A1*2", "=A1*3", "=A1*4"]);
                }
                let shown = |column| tabs(&dest).map(|sheet| dest.shown(at(sheet, 1, column)));
                group(&source, [0, 2], active * 2);
                assert!(source.press("Ctrl+c", Focus::Stage));
                source.settle();
                for picked in [[0, 2], [0, 1]] {
                    group(&dest, picked, picked[active]);
                    let model = dest.session.stamp().unwrap().model;
                    dest.session.command(command).unwrap();
                    dest.settle();
                    assert_eq!(dest.session.stamp().unwrap().model, model, "{case}");
                    assert_eq!(shown(1), ["", "", ""], "{case}");
                }

                group(&source, [0, 1], active);
                assert!(source.press("Ctrl+c", Focus::Stage));
                source.settle();
                group(&dest, [1, 2], active + 1);
                dest.session.command(command).unwrap();
                dest.settle();
                assert_eq!(shown(1), ["", "17", "19"], "{case}: {:?}", dest.session.last_refusal());
                assert_eq!(shown(2), ["0", "51", "76"], "{case}");
                assert!(dest.press("Ctrl+z", Focus::Stage));
                dest.settle();
                assert_eq!(shown(1), ["", "", ""], "{case}");
            }
        }
    }
}
