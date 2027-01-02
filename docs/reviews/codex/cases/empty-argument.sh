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

case ${2:-unchanged_arguments} in
    unchanged_arguments) run_case arguments unchanged_arguments; exit ;;
    previewed_argument) ;;
    *) echo 'Expected unchanged_arguments or previewed_argument' >&2; exit 2 ;;
esac
# Use the dialog's own conversion from the workbook reply to the note beside the box.
sed -n '/^fn noted(/,/^}/p' apps/dna-kit/src/dialogs/function_arguments.rs >>"$out/arguments.rs"
cat >>"$out/arguments.rs" <<'RS'
use calc_skin::{Change, ModelChange, NameChange, NameScope, Operation, Provenance, SourceRef, query::EvaluateDraftPart};
use dna_kit::{changes::{enter, submit}, dialog::Value};
use std::collections::BTreeMap;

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
                        let values = BTreeMap::from([(text.to_owned(), Ok(answer.unwrap().body.literal))]);
                        let note = noted(text, text, &values).unwrap();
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
RS
run_case arguments previewed_argument
