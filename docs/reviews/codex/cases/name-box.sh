#!/usr/bin/env bash
# Enter a name that Sheet1 already uses. Navigation must leave Sheet2 alone.
source "$(dirname "$0")/shell-case.sh"
printf '#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >"$out/name_box.rs"
cat >>"$out/name_box.rs" <<'RS'
use calc_skin::{Change, Interest, ModelChange, NameChange, NameScope, Operation, Provenance, WorkbookPort,
    grid::{Area, Key}, query::{Cells, Query}};
use dna_kit::{Focus, changes::{enter, submit}, dialogs::define_name::enter_name_box};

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
RS
run_case name_box name_box
