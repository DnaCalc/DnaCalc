#!/usr/bin/env bash
# Classic's Formula Bar and workbook, from the checkout under test.
source "$(dirname "$0")/shell-case.sh"
printf '#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >"$out/selected_name.rs"
cat >>"$out/selected_name.rs" <<'RS'
use calc_skin::{Change, Evidence, Interest, ModelChange, NameChange, NameScope, Operation, Provenance, SourceRef, WorkbookPort, grid::Area, query::{Cells, ExpressionTree, Query}};
use dna_kit::{Focus, KeyInput, changes::{enter, submit}};
use std::{cell::Cell, rc::Rc};

#[test]
fn selected_name() {
    let mut changed = Vec::new();
    // Brackets mark the selection, never part of the entry. A parameter
    // can be refused. An independent expression should evaluate normally.
    for (marked, expected, independent) in [
        ("=LET(birds,29,LAMBDA(birds,LET(nests,[birds],nests))(11))", "11", false),
        ("=LET(birds,29,LAMBDA(birds,[LET(nests,birds,nests)])(11))", "11", false),
        ("=LET(birds,29,LAMBDA(birds,LET(nests,7,[nests]))(11))", "7", true),
        ("=LAMBDA(birds,LET(nests,birds,[nests]))(11)", "11", false),
        ("=LET(birds,29,LAMBDA(birds,LET(nests,birds,[nests]))(11))", "11", false),
        ("=LET(birds,29,SUM(MAP({11;13},LAMBDA(birds,LET(nests,birds,[nests])))))", "24", false),
        ("=LET(été,11,[été])", "11", true),
        ("=LET(été,11,[ÉTÉ])", "11", true),
        ("=LET(été,29,LAMBDA(été,LET(nests,ÉTÉ,[nests]))(11))", "11", false),
    ] {
        let page = page::Page::open();
        let s = page.session;
        let [a, b] = [1, 2].map(|col| page.at(1, col));
        let (prefix, rest) = marked.split_once('[').unwrap();
        let (part, suffix) = rest.split_once(']').unwrap();
        let formula = format!("{prefix}{part}{suffix}");
        // Enter shows local names as declared. F9 must also work on the text
        // just typed, before Enter changes ÉTÉ to été (same UTF-16 length).
        let shown = |text: &str| text.replace("ÉTÉ", "été");
        if part == "été" || part == "ÉTÉ" {
            let change = NameChange::Define { name: "été".into(), formula: "=47".into(), comment: None };
            submit(s, "Summer", vec![Change::Model(ModelChange::Name { scope: NameScope::Workbook, change })], || {}).unwrap();
            page.settle();
        }
        submit(s, "Birds", vec![enter(a, &formula), enter(b, &formula)], || {}).unwrap();
        page.settle();
        let read = || [a, b].map(|at| {
            let query = Cells { interest: Interest::Area(Area(at, at)) };
            let reply = page.port.ask(query.request(), page::BUDGET).unwrap();
            let cell = Cells::decode(reply).unwrap().body.cells.remove(0);
            assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
            (cell.input, cell.shown.value.display())
        });
        let before = read();
        assert_eq!(before[0], (shown(&formula), expected.to_owned()));
        assert_eq!(before[1], before[0]);
        s.select_cell(a);
        page.settle();
        let open = || {
            s.begin_edit_on_formula_bar(a);
            page.settle();
            assert_eq!(s.edit().unwrap().text, before[0].0);
            if formula != before[0].0 {
                s.edit_text(formula.clone());
                page.settle();
            }
            assert_eq!(s.edit().unwrap().text, formula);
        };
        let press = |key: &str, ctrl, bounds| {
            let input = KeyInput { key: key.into(), ctrl, alt: false, meta: false, alt_graph: false, shift: false, composing: false };
            let placed = Rc::new(Cell::new(None));
            let dest = placed.clone();
            assert!(s.key_from_editor(&input, None, bounds, move |pos| dest.set(Some(pos))));
            page.settle();
            placed.get()
        };
        let start = prefix.encode_utf16().count();
        let selection = (start, start + part.encode_utf16().count());
        // Compare that exact occurrence with the workbook's evaluation of
        // the whole formula. MAP has two calls, so no single value suffices.
        if !formula.contains("MAP(") {
            let reply = page.port.ask(ExpressionTree { at: a }.request(), page::BUDGET).unwrap();
            let Evidence::Derived { body, .. } = ExpressionTree::decode(reply).unwrap().body else { panic!("no trace") };
            let step = body.steps.iter().find(|step| (step.start, step.start + step.len) == selection).unwrap();
            assert_eq!(step.text, shown(part));
            assert_eq!(step.value.split_whitespace().next(), Some(expected));
        }
        open();
        let Some(replaced) = press("F9", false, selection) else {
            assert!(!independent && s.last_refusal().is_some(), "{}", s.notice());
            assert_eq!(s.edit().unwrap().text, formula);
            println!("{marked}: {}", s.notice());
            assert!(page.press("Escape", Focus::Editor));
            assert_eq!(read(), before);
            continue;
        };
        let draft = s.edit().unwrap().text;
        assert_eq!(press("z", true, replaced), Some(selection));
        assert_eq!(s.edit().unwrap().text, formula);
        assert_eq!(press("F9", false, selection), Some(replaced));
        assert!(page.press("Escape", Focus::Editor));
        assert_eq!(read(), before);
        open();
        assert_eq!(press("F9", false, selection), Some(replaced));
        assert!(page.press("Enter", Focus::Editor));
        let after = read();
        assert_eq!(after[0].0, shown(&draft));
        assert_eq!(after[1], before[1]);
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert_eq!(read(), before);
        assert!(page.press("Ctrl+y", Focus::Stage));
        assert_eq!(read(), after);
        let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
            let mut bytes = Vec::new();
            book.save_copy(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        s.open("Birds.xlsx".into(), bytes);
        page.settle();
        page.port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
        page.settle();
        assert_eq!(read(), after);
        println!("{marked}: {expected} -> {:?}", after[0]);
        if after[0].1 != expected || (independent && draft != format!("{prefix}{expected}{suffix}")) {
            changed.push(marked);
        }
    }
    assert!(changed.is_empty(), "F9 substituted a different value: {changed:?}");
}
RS
run_case selected_name selected_name
