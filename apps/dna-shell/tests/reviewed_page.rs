//! What the reviewer of docs/reviews/codex found in the formula bar and in Function Arguments on 2 January 2027, with the
//! reviewer's own cases: selected-name.md, previewed-argument.md, applied-name.md, name-box.md, pasted-name.md, bar-name.md, filter-heading.md, enter-rows.md
//! and point-column.md.
#![cfg(not(target_arch = "wasm32"))]

use calc_skin::{
    Change, Evidence, Interest, ModelChange, NameChange, NameScope, Operation, Provenance, SelectionCause, SourceRef, WorkbookPort, grid::{Area, Key},
    query::{Cells, EvaluateDraftPart, ExpressionTree, Query},
};
use dna_kit::{Focus, KeyInput, changes::{enter, submit}, dialog::{self, Value}, dialogs::define_name::enter_name_box};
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
        if part == "été" || part == "ÉTÉ" {
            let change = NameChange::Define { name: "été".into(), formula: "=47".into(), comment: None };
            submit(s, "Summer", vec![Change::Model(ModelChange::Name { scope: NameScope::Workbook, change })], || {}).unwrap();
            page.settle();
        }
        submit(s, "Birds", vec![enter(a, &formula), enter(b, &formula)], || {}).unwrap();
        page.settle();
        // The formula shows a local name as it is declared. The typed spelling is tested in calc-formula-kernel's parts.rs.
        let [prefix, part, suffix, formula] = [prefix, part, suffix, &formula].map(|text| text.replace("ÉTÉ", "été"));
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
        if after[0].1 != expected || (independent && draft != format!("{prefix}{expected}{suffix}")) {
            changed.push(marked);
        }
    }
    assert!(changed.is_empty(), "F9 substituted a different value: {changed:?}");
}

#[test]
fn previewed_argument() {
    let mut differences = Vec::new();
    for (name, parts) in [
        (None, &["A1-1", "A1-2"][..]),
        (None, &["A1+1", "A1+2"]),
        (Some("Birds"), &["Birds", "A1"]),
        (Some("Straße"), &["Straße"]),
        (Some("Straße"), &["STRASSE"]),
    ] {
        // 0: accept without a preview. Otherwise deliver the replies after that box.
        for wait in 0..=parts.len() {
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
            if let Some(name) = name {
                let change = NameChange::Define { name: name.into(), formula: "=Sheet1!$A$1".into(), comment: None };
                apply(vec![Change::Model(ModelChange::Name { scope: NameScope::Workbook, change })]);
            }
            let control = format!("=COUNT({})", parts.join(","));
            let initial = format!("=COUNT({})", vec!["0"; parts.len()].join(","));
            apply(vec![enter(b, &initial), enter(c, &control)]);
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
            assert_eq!(direct, (control, parts.len().to_string()));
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

fn define(page: &page::Page, scope: NameScope, name: &str, formula: &str) {
    let change = NameChange::Define { name: name.into(), formula: formula.into(), comment: None };
    submit(page.session, "Define Name", vec![Change::Model(ModelChange::Name { scope, change })], || {}).unwrap();
    page.settle();
}

fn exercise(page: &page::Page, formulas: [&str; 4], initial: [&str; 4]) -> [[(String, String); 4]; 2] {
    let session = page.session;
    let cells = [2, 3, 4, 5].map(|col| page.at(1, col));
    let edit = |changes| {
        submit(session, "Bird counts", changes, || {}).unwrap();
        page.settle();
    };
    edit(vec![enter(page.at(1, 1), "11"), enter(page.at(2, 1), "7")]);
    edit(cells.into_iter().zip(formulas).map(|(at, f)| enter(at, f)).collect());
    let read = || cells.map(|at| {
        let request = Cells { interest: Interest::Area(Area(at, at)) };
        let reply = page.port.ask(request.request(), page::BUDGET).unwrap();
        let cell = Cells::decode(reply).unwrap().body.cells.remove(0);
        assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
        (cell.input, cell.shown.value.display())
    });
    let before = read();
    assert_eq!(before.each_ref().map(|pair| pair.1.as_str()), initial);
    // A single selected cell applies the command to the worksheet.
    session.select_cell(cells[0]);
    page.settle();
    session.command("classic.apply-names").unwrap();
    page.settle();
    dialog::poll(session);
    page.settle();
    assert_eq!(dialog::open(session), Some("apply-names"));
    dialog::accept(session).unwrap();
    page.settle();
    let after = read();
    assert!(page.press("Ctrl+z", Focus::Stage));
    assert_eq!(read(), before);
    assert!(page.press("Ctrl+y", Focus::Stage));
    assert_eq!(read(), after);
    edit(vec![enter(page.at(1, 1), "47")]);
    let edited = read();
    let file = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
        let mut bytes = Vec::new();
        book.save_copy(&Default::default(), &mut bytes).unwrap();
        bytes
    });
    session.open("Birds.xlsx".into(), file);
    page.settle();
    page.port.run(Operation::CalculateFull).unwrap();
    page.settle();
    let reopened = read();
    println!("Before: {before:?}\nAfter: {after:?}\nA1 = 47: {edited:?}\nReopened: {reopened:?}");
    assert_eq!(reopened, edited);
    [after, reopened]
}

#[test]
fn applied_name() {
    let page = page::Page::open();
    define(&page, NameScope::Workbook, "Birds", "=Sheet1!$A$1");
    let initial = ["11", "40", "40", "40"];
    let states = exercise(&page, ["=A1", "=LET(Birds,29,A1+Birds)", "=LAMBDA(Birds,A1+Birds)(29)", "=LET(Nests,29,A1+Nests)"], initial);
    assert_eq!(states[0][0].0, "=Birds");
    assert_eq!(states[0][3].0, "=LET(Nests,29,Birds+Nests)");
    assert_eq!(states.each_ref().map(|row| row.each_ref().map(|p| p.1.as_str())), [initial, ["47", "76", "76", "76"]]);
}

#[test]
fn applied_sheet_name() {
    for global in ["Æther", "Aether"] {
        let page = page::Page::open();
        define(&page, NameScope::Workbook, global, "=Sheet1!$A$1");
        define(&page, NameScope::Sheet(page.sheet), "Æther", "=29");
        define(&page, NameScope::Workbook, "Nests", "=Sheet1!$A$2");
        let initial = ["11", "7", "18", "29"];
        let states = exercise(&page, ["=A1", "=A2", "=A1+A2", "=Æther"], initial);
        assert_eq!(states[0][1].0, "=Nests");
        assert_eq!(states.each_ref().map(|row| row.each_ref().map(|p| p.1.as_str())), [initial, ["47", "7", "54", "29"]]);
    }
}

#[test]
fn name_box() {
    for typed in ["Æther", "Aether"] {
        let page = page::Page::open();
        let session = page.session;
        let edit = |changes| {
            submit(session, "Bird counts", changes, || {}).unwrap();
            page.settle();
        };
        let a1 = page.at(1, 1);
        let a2 = page.at(2, 1);
        edit(vec![enter(a1, "11"), enter(a2, "29")]);
        let change = NameChange::Define {
            name: "Æther".into(), formula: "=Sheet1!$A$2".into(), comment: None,
        };
        edit(vec![Change::Model(ModelChange::Name { scope: NameScope::Sheet(page.sheet), change })]);
        edit(vec![enter(page.at(1, 2), "=Aether")]);
        assert!(page.press("Shift+F11", Focus::Stage));
        // Sheet order and internal sheet identifiers can change on reopening.
        let at = |name: &str, col| {
            let tabs = session.summary().unwrap().sheets;
            let tab = tabs.iter().find(|tab| tab.name == name).unwrap().sheet;
            Key(tab.0, tab.1, 1, col)
        };
        edit(vec![enter(at("Sheet2", 1), "=IFERROR(Aether,0)")]);
        let read = || [at("Sheet1", 2), at("Sheet2", 1)].map(|key| {
            let query = Cells { interest: Interest::Area(Area(key, key)) };
            let reply = page.port.ask(query.request(), page::BUDGET).unwrap();
            let cell = Cells::decode(reply).unwrap().body.cells.remove(0);
            assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
            cell.shown.value.display()
        });
        session.select_cell(a1);
        page.settle();
        let before = read();
        assert_eq!(before, ["29", "0"]);
        let revision = session.stamp().unwrap().model;
        enter_name_box(session, typed.into());
        page.settle();
        let active = session.active();
        let changed = session.stamp().unwrap().model != revision;
        let after = read();
        if changed {
            assert!(page.press("Ctrl+z", Focus::Stage));
            assert_eq!(read(), before);
            assert!(page.press("Ctrl+y", Focus::Stage));
            assert_eq!(read(), after);
        }
        let file = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
            let mut bytes = Vec::new();
            book.save_copy(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        session.open("Birds.xlsx".into(), file);
        page.settle();
        page.port.run(Operation::CalculateFull).unwrap();
        page.settle();
        let reopened = read();
        println!("{typed}: active {active:?}, changed {changed}, before {before:?}, after {after:?}, reopened {reopened:?}");
        assert_eq!(reopened, after);
        assert_eq!((active, changed, reopened), (Some(a2), false, before));
    }
}

#[test]
fn pasted_name() {
    for global in ["ÉTÉ", "été"] {
        let page = page::Page::open();
        let session = page.session;
        let edit = |changes| {
            submit(session, "Bird counts", changes, || {}).unwrap();
            page.settle();
        };
        edit(vec![enter(page.at(1, 1), "11"), enter(page.at(2, 1), "29"),
            enter(page.at(2, 4), "=A1+A2"), enter(page.at(1, 2), "=SUM(D1:D2)")]);
        for (scope, name, formula) in [(NameScope::Workbook, global, "=Sheet1!$A$1"),
            (NameScope::Sheet(page.sheet), "ÉTÉ", "=Sheet1!$A$2")] {
            let change = NameChange::Define { name: name.into(), formula: formula.into(), comment: None };
            edit(vec![Change::Model(ModelChange::Name { scope, change })]);
        }
        let open = |focus| {
            assert!(page.press("F3", focus));
            dialog::poll(session);
            page.settle();
            assert_eq!(dialog::open(session), Some("paste-name"));
            assert!(dialog::is_ready(session));
            dialog::state(session).unwrap().list_choices("paste-name.name").iter()
                .map(|c| c.value.clone()).collect::<Vec<_>>()
        };
        let number = |at| {
            let request = Cells { interest: Interest::Area(Area(at, at)) };
            let reply = page.port.ask(request.request(), page::BUDGET).unwrap();
            let cell = Cells::decode(reply).unwrap().body.cells.remove(0);
            assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
            cell.shown.value.display()
        };
        let read = || [page.shown(page.at(1, 4)), page.shown(page.at(1, 5)),
            page.shown(page.at(2, 4)), page.shown(page.at(2, 5)), number(page.at(1, 2))];
        let before = read();
        assert_eq!(before, ["", "", "40", "", "40"]);
        session.select_cell(page.at(1, 4));
        page.settle();
        let choices = open(Focus::Stage);
        dialog::press(session, "paste-name.list");
        page.settle();
        assert_eq!(dialog::open(session), None);
        let pasted = read();
        assert!(page.press("Ctrl+z", Focus::Stage));
        assert_eq!(read(), before);
        assert!(page.press("Ctrl+y", Focus::Stage));
        assert_eq!(read(), pasted);
        for (i, name) in choices.iter().enumerate() {
            let at = page.at(i as u32 + 1, 3);
            session.select_cell(at);
            page.settle();
            assert!(page.press("F2", Focus::Stage));
            session.edit_text("=".into());
            assert_eq!(open(Focus::Editor), choices);
            dialog::change(session, "paste-name.name", Value::Choice(Some(name.clone())));
            dialog::accept(session).unwrap();
            page.settle();
            assert_eq!(session.edit().unwrap().text, format!("={name}"));
            assert!(page.press("Enter", Focus::Editor));
            assert_eq!(number(at), "29");
        }
        edit(vec![enter(page.at(1, 1), "47")]);
        let edited = read();
        let bytes = page.host.with_session(calc_skin::SelectionCause::Open, |book| {
            let mut bytes = Vec::new();
            book.save_copy(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        session.open("Birds.xlsx".into(), bytes);
        page.settle();
        page.port.run(Operation::CalculateFull).unwrap();
        page.settle();
        let reopened = read();
        assert_eq!(reopened, edited);
        for i in 0..choices.len() {
            assert_eq!(number(page.at(i as u32 + 1, 3)), "29");
        }
        println!("Workbook {global}: {choices:?} each read 29. D1:E2 and B1: {pasted:?}, reopened {reopened:?}");
        assert_eq!(reopened, ["ÉTÉ", "=Sheet1!$A$2", "76", "", "76"]);
    }
}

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

#[test]
fn filter_heading() {
    let mut differences = Vec::new();
    for prior_sort in [false, true] {
        let mut control = None;
        for whole in [false, true] {
            let p = page::Page::open();
            let s = p.session;
            let at = |r, c| p.at(r, c);
            let a1 = at(1, 1);
            let one = Area(a1, a1);
            let last = if prior_sort { 4 } else { 3 };
            let area = Area(a1, at(last, 2));
            let edit = |changes| {
                submit(s, "Bird sightings", changes, || {}).unwrap();
                p.settle();
            };
            let mut data = vec![enter(a1, "Site"), enter(at(1, 2), "Count"),
                enter(at(1, 4), &format!("=SUBTOTAL(109,B2:B{last})")),
                enter(at(1, 5), &format!("=SUM(B2:B{last})"))];
            let visible = if prior_sort {
                data.extend([enter(at(2, 1), "Woods"), enter(at(2, 2), "29"),
                    enter(at(3, 1), "Pond"), enter(at(3, 2), "53"),
                    enter(at(4, 1), "Vale"), enter(at(4, 2), "11"), enter(at(1, 6), "=B2+0")]);
                vec!["Woods".into(), "Vale".into()]
            } else {
                data.extend([enter(at(2, 1), "Ash"), enter(at(2, 2), "11"),
                    enter(at(3, 1), "Bay"), enter(at(3, 2), "29")]);
                vec!["Ash".into()]
            };
            edit(data);
            edit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: area })]);
            edit(vec![Change::Model(ModelChange::SetColumnFilter {
                at: a1, values: visible, blank: false, clear: false,
            })]);
            let read = || {
                let q = Cells { interest: Interest::Area(Area(a1, at(last, 6))) };
                let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
                let cell = |r, c| cells.iter().find(|x| x.at == at(r, c)).unwrap();
                let rows: Vec<_> = (1..=last).map(|r| [1, 2].map(|c| cell(r, c).input.clone())).collect();
                let values: Vec<_> = (4..=if prior_sort { 6 } else { 5 }).map(|c| {
                    let shown = &cell(1, c).shown;
                    assert!(matches!(shown.provenance, Provenance::Calculated { .. }));
                    shown.value.display()
                }).collect();
                (rows, values)
            };
            let run = |selected: Area, command| {
                let mut selection = s.selection().unwrap();
                selection.target = SourceRef::Cells { sheet: p.sheet, areas: vec![selected] };
                selection.active = Some(a1);
                s.select(selection);
                p.settle();
                assert!(matches!(s.worksheet_geometry(), dna_kit::Live::Ready(g)
                    if g.body.auto_filter_areas.contains(&area)));
                s.command(command).unwrap();
                p.settle();
            };
            if prior_sort { run(one, "classic.sort-descending"); }
            let before = read();
            run(if whole { area } else { one }, "classic.sort-ascending");
            let after = read();
            if after != before {
                assert!(p.press("Ctrl+z", Focus::Stage));
                assert_eq!(read(), before);
                assert!(p.press("Ctrl+y", Focus::Stage));
                assert_eq!(read(), after);
            }
            let file = p.host.with_session(SelectionCause::Open, |book| {
                let mut bytes = Vec::new();
                book.save_copy(&Default::default(), &mut bytes).unwrap();
                bytes
            });
            s.open("Birds.xlsx".into(), file);
            p.settle();
            p.port.run(Operation::CalculateFull).unwrap();
            p.settle();
            assert_eq!(read(), after);
            run(one, "grid.reapply-filter");
            let reapplied = read();
            println!("prior sort {prior_sort}, whole {whole}: {before:?} -> {after:?} -> {reapplied:?}");
            if !whole {
                assert_eq!(after.0[0], ["Site", "Count"]);
                if prior_sort {
                    assert_eq!(before.1, ["40", "93", "29"]);
                    assert_eq!(after.1, ["40", "93", "11"]);
                } else {
                    assert_eq!(after, before);
                    assert_eq!(after.1, ["11", "40"]);
                }
                assert_eq!(reapplied, after);
                control = Some(after);
            } else {
                let expected = control.as_ref().unwrap();
                if &after != expected { differences.push("Sort A to Z moved the heading or records"); }
                if reapplied != after { differences.push("Reapply changed the order without an edit"); }
            }
        }
    }
    assert!(differences.is_empty(), "{differences:?}");
}

/// The review's enter-rows.md.
#[test]
fn control_enter_relocates_what_the_cell_shows() {
    use calc_skin::{Interest, Operation, Provenance, SelectionCause, SourceRef, WorkbookPort,
        grid::Area, query::{Cells, Query}};
    use dna_kit::{Focus, changes::{enter, submit}};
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

/// The review's point-column.md.
#[test]
fn pointing_keeps_the_spaces_of_a_heading() {
    use calc_skin::{Change, Interest, InventoryItem, InventoryKind, ModelChange, Operation, Provenance,
        SelectionCause, WorkbookPort, grid::Area, query::{Cells, Inventory, Query}};
    use dna_formula_ui::{editor::pointed_table_reference, formula_field::{FormulaAssist, PointedCellReference}};
    use dna_kit::changes::{enter, submit};
    use leptos::prelude::*;
    let _ = any_spawner::Executor::init_futures_executor();
    let mut differences = Vec::new();
    for (heading, names) in [("Other", true), ("Count ", false), ("Count ", true), (" Count", true)] {
        let p = page::Page::open();
        let s = p.session;
        let k = |r, c| p.at(r, c);
        let edit = |changes| {
            submit(s, "Survey", changes, || {}).unwrap();
            p.settle();
        };
        edit(vec![enter(k(1,1), "Count"), enter(k(1,2), heading), enter(k(1,3), "Seen"),
                  enter(k(2,1), "11"), enter(k(2,2), "11")]);
        edit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(k(1,1), k(2,3)), headers: true, style: None, name: Some("Birds".into()),
        })]);
        let q = Inventory { kinds: vec![InventoryKind::Tables, InventoryKind::NamedRanges] };
        let tables: Vec<_> = Inventory::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap()
            .body.into_iter().filter_map(|item| match item { InventoryItem::Table(t) => Some(t), _ => None }).collect();
        assert_eq!(tables[0].columns, ["Count", heading, "Seen"]);
        let control = format!("=SUM(Birds[[{heading}]])");
        edit(vec![enter(k(1,6), control)]);

        let at = k(2,3);
        s.select_cell(at);
        p.settle();
        s.begin_edit(at, Some("=".into()));
        let text = RwSignal::new(String::new());
        let editor = FormulaAssist::new(text);
        editor.enable_worksheet_pointing_while(|| (2,3), Signal::derive(|| true), Signal::derive(|| true),
            move || s.start_pointing_from_draft());
        if names {
            editor.set_pointing_cell_range(move |(r,c,y,x), _| {
                let area = Area(calc_skin::grid::Key(at.0,at.1,r,c), calc_skin::grid::Key(at.0,at.1,y,x));
                pointed_table_reference(at, area, &tables).map(PointedCellReference::Table)
            });
        }
        editor.place("=".into(), 1);
        assert!(editor.point_arrow("ArrowLeft", false));
        assert_eq!(editor.pointed_cells(), Some((2,2,2,2)));
        let draft = text.get_untracked();
        s.edit_completed_text(draft.clone());
        s.commit_edit();
        p.settle();
        let read = |a: &str, b: &str| {
            let q = Cells { interest: Interest::Area(Area(k(1,1), k(2,6))) };
            let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
            let cell = |r,c| cells.iter().find(|x| x.at == k(r,c)).unwrap();
            assert_eq!(cell(2,1).shown.value.display(), a);
            assert_eq!(cell(2,2).shown.value.display(), b);
            for c in [cell(2,3), cell(1,6)] {
                assert!(matches!(c.shown.provenance, Provenance::Calculated { .. }));
            }
            assert_eq!(cell(1,6).shown.value.display(), b);
            cell(2,3).shown.value.display().to_string()
        };
        assert_eq!(read("11", "11"), "11");
        edit(vec![enter(k(2,1), "29")]);
        let changed = read("29", "11");
        p.port.run(Operation::Undo).unwrap();
        p.settle();
        assert_eq!(read("11", "11"), "11");
        p.port.run(Operation::Redo).unwrap();
        p.settle();
        assert_eq!(read("29", "11"), changed);
        edit(vec![enter(k(2,2), "47")]);
        let last = read("29", "47");
        let bytes = p.host.with_session(SelectionCause::Open, |book| {
            let mut v = Vec::new();
            book.save_copy(&Default::default(), &mut v).unwrap();
            v
        });
        s.open("Birds.xlsx".into(), bytes);
        p.settle();
        p.port.run(Operation::CalculateFull).unwrap();
        p.settle();
        assert_eq!(read("29", "47"), last);
        println!("Heading {heading:?}, B2 via {draft}: A2 edit gives {changed}, B2 edit and reopen give {last}");
        if changed != "11" || last != "47" { differences.push((heading, names, changed, last)); }
    }
    assert!(differences.is_empty(), "Pointed at B2 but C2 followed another cell: {differences:?}");
}
