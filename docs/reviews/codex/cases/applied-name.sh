#!/usr/bin/env bash
# Choose Apply Names in Classic and check what still reads A1 after the rewrite.
source "$(dirname "$0")/shell-case.sh"
printf '#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >"$out/applied_name.rs"
cat >>"$out/applied_name.rs" <<'RS'
use calc_skin::{Change, Interest, ModelChange, NameChange, NameScope, Operation, Provenance, WorkbookPort,
    grid::Area, query::{Cells, Query}};
use dna_kit::{Focus, changes::{enter, submit}, dialog};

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
RS
case ${2:-applied_name} in
    applied_name|applied_sheet_name) run_case applied_name "${2:-applied_name}" ;;
    *) echo 'Choose applied_name or applied_sheet_name' >&2; exit 2 ;;
esac
