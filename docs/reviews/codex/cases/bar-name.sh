#!/usr/bin/env bash
# Classic must not redirect a reference when Enter accepts the displayed formula.
source "$(dirname "$0")/shell-case.sh"
printf '#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >"$out/bar_name.rs"
cat >>"$out/bar_name.rs" <<'RS'
use calc_skin::{Change, Interest, ModelChange, NameChange, NameScope, Operation, Provenance,
    SelectionCause, WorkbookPort, grid::{Area, Key}, query::{Cells, Query}};
use dna_kit::{Focus, changes::{enter, submit}};

#[test]
fn bar_name() {
    let file = "Birds.xlsx";
    let mut results = Vec::new();
    for collision in [false, true] {
        for suffix in ["", "+0"] {
            let page = page::Page::open();
            let s = page.session;
            let open = |bytes| {
                s.open(file.into(), bytes);
                page.settle();
                page.port.run(Operation::CalculateFull).unwrap();
                page.settle();
            };
            open(calc_host::blank_package());
            let edit = |changes| {
                submit(s, "Bird counts", changes, || {}).unwrap();
                page.settle();
            };
            let tab = |name: &str| s.summary().unwrap().sheets.iter().find(|t| t.name == name).unwrap().sheet;
            let key = |r, c| { let t = tab("Sheet1"); Key(t.0, t.1, r, c) };
            edit(vec![enter(key(1, 1), "11"), enter(key(2, 1), "29")]);
            assert!(page.press("Shift+F11", Focus::Stage));
            let sheet = tab("Sheet2");
            if collision {
                edit(vec![Change::Model(ModelChange::RenameSheet { sheet, name: file.into() })]);
            }
            for (scope, row) in [(NameScope::Workbook, 1), (NameScope::Sheet(sheet), 2)] {
                let change = NameChange::Define {
                    name: "Robins".into(), formula: format!("=Sheet1!$A${row}"), comment: None,
                };
                edit(vec![Change::Model(ModelChange::Name { scope, change })]);
            }
            let b = key(1, 2);
            edit(vec![enter(b, "=Sheet1!Robins"), enter(key(1, 3), "=Sheet1!Robins")]);
            let read = || [2, 3].map(|col| {
                let at = key(1, col);
                let q = Cells { interest: Interest::Area(Area(at, at)) };
                let reply = page.port.ask(q.request(), page::BUDGET).unwrap();
                let cell = Cells::decode(reply).unwrap().body.cells.remove(0);
                assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
                (cell.input, cell.shown.value.display())
            });
            let before = read();
            assert_eq!(before[0], before[1]);
            assert_eq!(before[0].1, "11");
            s.select_cell(b);
            page.settle();
            s.begin_edit_on_formula_bar(b);
            page.settle();
            let shown = s.edit().unwrap().text;
            assert_eq!(shown, before[0].0);
            if !suffix.is_empty() {
                s.edit_text(format!("{shown}{suffix}"));
                page.settle();
            }
            assert!(page.press("Enter", Focus::Editor));
            let after = read();
            assert_eq!(after[1], before[1]);
            if after != before {
                assert!(page.press("Ctrl+z", Focus::Stage));
                assert_eq!(read(), before);
                assert!(page.press("Ctrl+y", Focus::Stage));
                assert_eq!(read(), after);
            }
            edit(vec![enter(key(2, 1), "47")]);
            let live = read();
            let mut bytes = Vec::new();
            page.host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
            open(bytes);
            assert_eq!(read(), live);
            assert_eq!(live[1], before[1]);
            println!("Same tab and file name: {collision}, suffix {suffix:?}, before {before:?}, Enter {after:?}, reopened {live:?}");
            results.push((after[0].1.clone(), live[0].1.clone()));
        }
    }
    assert_eq!(results, vec![(String::from("11"), String::from("11")); 4]);
}
RS
run_case bar_name bar_name
