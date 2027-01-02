#!/usr/bin/env bash
# Compare each F3 choice with the definition that Paste List writes for it.
source "$(dirname "$0")/shell-case.sh"
printf '#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >"$out/pasted_name.rs"
cat >>"$out/pasted_name.rs" <<'RS'
use calc_skin::{Change, Interest, ModelChange, NameChange, NameScope, Operation, Provenance, WorkbookPort,
    grid::Area, query::{Cells, Query}};
use dna_kit::{Focus, changes::{enter, submit}, dialog::{self, Value}};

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
RS
run_case pasted_name pasted_name
