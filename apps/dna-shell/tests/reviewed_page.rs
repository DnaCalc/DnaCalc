//! What the reviewer of docs/reviews/codex found in the formula bar and in Function Arguments on 2 January 2027, with the
//! reviewer's own cases: selected-name.md and previewed-argument.md.
#![cfg(not(target_arch = "wasm32"))]

use calc_skin::{
    Change, Evidence, Interest, ModelChange, NameChange, NameScope, Operation, Provenance, SourceRef, WorkbookPort, grid::Area,
    query::{Cells, EvaluateDraftPart, ExpressionTree, Query},
};
use dna_kit::{Focus, KeyInput, changes::{enter, submit}, dialog, dialog::Value};
use std::{cell::Cell, rc::Rc};

#[allow(dead_code)]
mod page;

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
    ] {
        let page = page::Page::open();
        let s = page.session;
        let [a, b] = [1, 2].map(|col| page.at(1, col));
        let (prefix, rest) = marked.split_once('[').unwrap();
        let (part, suffix) = rest.split_once(']').unwrap();
        let formula = format!("{prefix}{part}{suffix}");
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
        assert_eq!(before[0], (formula.clone(), expected.to_owned()));
        assert_eq!(before[1], before[0]);
        s.select_cell(a);
        page.settle();
        let open = || {
            s.begin_edit_on_formula_bar(a);
            page.settle();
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
            assert_eq!(step.text, part);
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
        if independent { assert_eq!(draft, format!("{prefix}7{suffix}")); }
        assert_eq!(press("z", true, replaced), Some(selection));
        assert_eq!(s.edit().unwrap().text, formula);
        assert_eq!(press("F9", false, selection), Some(replaced));
        assert!(page.press("Escape", Focus::Editor));
        assert_eq!(read(), before);
        open();
        assert_eq!(press("F9", false, selection), Some(replaced));
        assert!(page.press("Enter", Focus::Editor));
        let after = read();
        assert_eq!(after[0].0, draft);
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
        if after[0].1 != expected { changed.push(marked); }
    }
    assert!(changed.is_empty(), "F9 substituted a different value: {changed:?}");
}

#[test]
fn previewed_argument() {
    let mut differences = Vec::new();
    for parts in [["A1-1", "A1-2"], ["A1+1", "A1+2"], ["Birds", "A1"]] {
        // 0: accept without a preview; 1 or 2: let the previews arrive after that box.
        for wait in 0..=2 {
            let page = page::Page::open();
            let session = page.session;
            let [a, b, c] = [1, 2, 3].map(|col| page.at(1, col));
            let apply = |changes| {
                submit(session, "Birds", changes, || {}).unwrap();
                page.settle();
            };
            let read = || [b, c].map(|at| {
                let request = Cells { interest: Interest::Area(Area(at, at)) };
                let reply = page.port.ask(request.request(), page::BUDGET).unwrap();
                let cell = Cells::decode(reply).unwrap().body.cells.remove(0);
                assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
                (cell.input, cell.shown.value.display())
            });
            apply(vec![enter(a, "=MissingBird")]);
            if parts[0] == "Birds" {
                let change = NameChange::Define { name: "Birds".into(), formula: "=Sheet1!$A$1".into(), comment: None };
                apply(vec![Change::Model(ModelChange::Name { scope: NameScope::Workbook, change })]);
            }
            let control = format!("=COUNT({})", parts.join(","));
            apply(vec![enter(b, "=COUNT(0,0)"), enter(c, &control)]);
            let before = read();
            session.select_cell(b);
            page.settle();
            assert!(page.press("Shift+F3", Focus::Stage));
            dialog::poll(session);
            page.settle();
            assert_eq!(dialog::open(session), Some("function-arguments"));
            for (i, part) in parts.iter().enumerate() {
                let field = ["function-arguments.0", "function-arguments.1"][i];
                dialog::change(session, field, Value::Text(part.to_string()));
                if wait != i + 1 { continue; }
                // The native page has no browser timer. Deliver the actual answers at this boundary.
                for (j, &text) in parts[..wait].iter().enumerate() {
                    let value = ["function-arguments.0.value", "function-arguments.1.value"][j];
                    let q = EvaluateDraftPart { at: b, formula: format!("={text}"), start: 1, len: text.encode_utf16().count(), calls: true };
                    session.ask_once(q, move |answer| {
                        let note = format!("= {}", answer.unwrap().body.literal);
                        dialog::change(session, value, Value::Text(note));
                    });
                    page.settle();
                    assert_eq!(dialog::state(session).unwrap().text(value), "= #NAME?");
                }
            }
            dialog::accept(session).unwrap();
            page.settle();
            let after = read();
            assert_eq!(after.each_ref().map(|cell| cell.1.as_str()), ["0", "0"]);
            assert!(page.press("Ctrl+z", Focus::Stage));
            assert_eq!(read(), before);
            assert!(page.press("Ctrl+y", Focus::Stage));
            assert_eq!(read(), after);
            apply(vec![enter(a, "29")]);
            let corrected = read();
            let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
                let mut bytes = Vec::new();
                book.save_copy(&Default::default(), &mut bytes).unwrap();
                bytes
            });
            session.open("Birds.xlsx".into(), bytes);
            page.settle();
            page.port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
            page.settle();
            let [edited, direct] = read();
            assert_eq!([&edited, &direct], corrected.each_ref());
            assert_eq!(direct, (control, "2".into()));
            println!("Preview after box {wait}: {edited:?} versus {direct:?}");
            if edited != direct { differences.push((wait, edited, direct)); }
        }
    }
    assert!(differences.is_empty(), "Preview changed the formula: {differences:?}");
}

/// Beside it: a word that the workbook doesn't know still gets its quotes, and one that it knows doesn't, in any case.
#[test]
fn a_word_gets_quotes_unless_the_workbook_knows_it() {
    for (word, entered) in [("north", "\"north\""), ("north-west", "\"north-west\""), ("birds", "birds"), ("birds-north", "birds-north"), ("A1-north", "A1-north")] {
        let page = page::Page::open();
        let session = page.session;
        let change = NameChange::Define { name: "Birds".into(), formula: "=Sheet1!$C$1".into(), comment: None };
        submit(session, "Birds", vec![Change::Model(ModelChange::Name { scope: NameScope::Workbook, change })], || {}).unwrap();
        page.settle();
        let at = page.at(1, 2);
        submit(session, "Birds", vec![enter(at, "=COUNT(0,0)")], || {}).unwrap();
        page.settle();
        session.select_cell(at);
        page.settle();
        assert!(page.press("Shift+F3", Focus::Stage));
        dialog::poll(session);
        page.settle();
        dialog::change(session, "function-arguments.0", Value::Text(word.into()));
        dialog::change(session, "function-arguments.0.value", Value::Text("= #NAME?".into()));
        dialog::accept(session).unwrap();
        page.settle();
        let reply = page.port.ask(Cells { interest: Interest::Area(Area(at, at)) }.request(), page::BUDGET).unwrap();
        let input = Cells::decode(reply).unwrap().body.cells.remove(0).input;
        assert_eq!(input.to_lowercase(), format!("=count({entered},0)").to_lowercase(), "{word}");
    }
}
