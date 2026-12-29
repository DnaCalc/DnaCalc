#!/usr/bin/env bash
# From the checkout under test. The same page, dialog and workbook as the shell tests.
source "$(dirname "$0")/shell-case.sh"
printf '#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >"$out/arguments.rs"
cat >>"$out/arguments.rs" <<'RS'
use calc_skin::{Interest, WorkbookPort, grid::Area, query::{Cells, Query}};
use dna_kit::{Focus, dialog};

#[test]
fn unchanged_arguments() {
    let mut changed = Vec::new();
    for formula in ["=IF(FALSE,1,0)", "=IF(TRUE,,19)", "=IF(FALSE,1,)", "=AVERAGE(2,)", "=VLOOKUP(2,{1,12;3,8},2,)"] {
        let page = page::Page::open();
        let session = page.session;
        let a1 = page.at(1, 1);
        for (row, text) in [(1, formula), (2, "=IF(ISNUMBER(A1),175,0)"), (3, "=FORMULATEXT(A1)")] {
            let at = page.at(row, 1);
            session.select_cell(at);
            page.settle();
            session.begin_edit(at, Some(text.into()));
            session.commit_edit();
            page.settle();
        }
        let read = || {
            let pair = [1, 2].map(|row| {
                let at = page.at(row, 1);
                let request = Cells { interest: Interest::Area(Area(at, at)) };
                let reply = page.port.ask(request.request(), page::BUDGET).unwrap();
                Cells::decode(reply).unwrap().body.cells[0].shown.value.clone()
            });
            (pair, page.shown(page.at(3, 1)))
        };
        let before = read();
        assert_eq!(before.1, formula);
        session.select_cell(a1);
        page.settle();
        for accept in [false, true] {
            assert!(page.press("Shift+F3", Focus::Stage));
            dialog::poll(session);
            page.settle();
            assert_eq!(dialog::open(session), Some("function-arguments"));
            if accept {
                dialog::accept(session).unwrap();
            } else {
                dialog::close(session);
            }
            page.settle();
            if !accept { assert_eq!(read(), before); }
        }
        let after = read();
        println!("{formula}: {:?} -> {:?}, {}", before.0.each_ref().map(|v| v.display()), after.0.each_ref().map(|v| v.display()), after.1);
        if after != before {
            changed.push(formula);
            assert!(page.press("Ctrl+z", Focus::Stage));
            assert_eq!(read(), before);
            assert!(page.press("Ctrl+y", Focus::Stage));
            assert_eq!(read(), after);
            let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
                let mut bytes = Vec::new();
                book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
                bytes
            });
            session.open("Amounts.xlsx".into(), bytes);
            page.settle();
            assert_eq!(read(), after);
        }
    }
    assert!(changed.is_empty(), "changed with no edit: {changed:?}");
}
RS
run_case arguments unchanged_arguments
