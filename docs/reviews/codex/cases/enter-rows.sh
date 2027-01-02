#!/usr/bin/env bash
# Run in the checkout under test, using Classic's editor and workbook service.
source "$(dirname "$0")/shell-case.sh"
printf '#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >"$out/enter_rows.rs"
cat >>"$out/enter_rows.rs" <<'RS'
use calc_skin::{Interest, Operation, Provenance, SelectionCause, SourceRef, WorkbookPort,
    grid::Area, query::{Cells, Query}};
use dna_kit::{Focus, changes::{enter, submit}};

#[test]
fn enter_rows() {
    let mut wrong = Vec::new();
    for equal in [false, true] {
        for mode in ["empty", "plus zero", "same"] {
            let p = page::Page::open();
            let s = p.session;
            let [a1, a2, b1, b2, c1, c2, total] = [(1,1), (2,1), (1,2), (2,2), (1,3), (2,3), (1,4)]
                .map(|(r,c)| p.at(r,c));
            let formula = "=A1+@B:B";
            let mut data = vec![enter(a1, "11"), enter(a2, if equal { "11" } else { "29" }),
                enter(b1, "3"), enter(b2, "7"), enter(total, "=SUM(C1:C2)")];
            if mode != "empty" { data.push(enter(c2, formula)); }
            submit(s, "Bird counts", data, || {}).unwrap();
            p.settle();
            let read = || {
                let q = Cells { interest: Interest::Area(Area(c1, p.at(2, 4))) };
                let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
                [c1, c2, total].map(|at| {
                    let Some(cell) = cells.iter().find(|c| c.at == at) else { return (String::new(), None) };
                    if cell.input.is_empty() { return (String::new(), None) }
                    assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
                    (cell.input.clone(), Some(cell.shown.value.display().parse::<u32>().unwrap()))
                })
            };
            let before = read();
            assert_eq!(before[0].1, None);
            assert_eq!(before[1].1, (mode != "empty").then_some(18));
            let press = |key| { assert!(p.press(key, Focus::Stage)); p.settle(); };
            s.select_cell(c1);
            p.settle();
            press("Shift+ArrowDown");
            assert_eq!(s.active(), Some(c1));
            assert_eq!(s.selection().unwrap().target, SourceRef::Cells { sheet: p.sheet, areas: vec![Area(c1, c2)] });
            let revision = s.stamp().unwrap().model.0;
            press("=");
            let suffix = if mode == "plus zero" { "+0" } else { "" };
            s.edit_text(format!("{formula}{suffix}"));
            assert!(p.press("Ctrl+Enter", Focus::Editor));
            p.settle();
            assert_eq!(s.stamp().unwrap().model.0, revision + 1);
            let after = read();
            press("Ctrl+z");
            assert_eq!(read(), before);
            press("Ctrl+y");
            assert_eq!(read(), after);
            let reopen = || {
                let bytes = p.host.with_session(SelectionCause::Open, |book| {
                    let mut bytes = vec![];
                    book.save_copy(&Default::default(), &mut bytes).unwrap();
                    bytes
                });
                s.open("Birds.xlsx".into(), bytes);
                p.settle();
                p.port.run(Operation::CalculateFull).unwrap();
                p.settle();
            };
            reopen();
            assert_eq!(read(), after);
            submit(s, "Update second count", vec![enter(a2, "47")], || {}).unwrap();
            p.settle();
            let changed = read();
            reopen();
            assert_eq!(read(), changed);
            let expected = if equal { 18 } else { 36 };
            let second = format!("=A2+@B:B{suffix}");
            println!("{mode}, equal inputs {equal}: {after:?} then {changed:?}");
            if after[1].0 != second || after.each_ref().map(|c| c.1) != [14, expected, 14 + expected].map(Some)
                || changed[1].0 != second || changed.each_ref().map(|c| c.1) != [14, 54, 68].map(Some) {
                wrong.push((mode, equal));
            }
        }
    }
    assert!(wrong.is_empty(), "Ctrl+Enter did not relocate A1 to A2: {wrong:?}");
}
RS
run_case enter_rows enter_rows
