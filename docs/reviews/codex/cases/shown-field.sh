#!/usr/bin/env bash
# Enter the text Classic supplies when editing the formula. No pointing or paste.
source "$(dirname "$0")/shell-case.sh"
printf '#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >"$out/shown_field.rs"
cat >>"$out/shown_field.rs" <<'RS'
use calc_skin::{Change, Interest, ModelChange, Operation, Provenance, SelectionCause,
    WorkbookPort, grid::Area, query::{Cells, Query}};
use dna_kit::{Focus, changes::{enter, submit}};

#[test]
fn shown_field() {
    let mut errors = Vec::new();
    for heading in ["Count ", "Count\u{a0}", "\u{a0}Count"] {
        for initial in ["11", "29"] {
            let p = page::Page::open();
            let s = p.session;
            let k = |r, c| p.at(r, c);
            let edit = |changes| {
                submit(s, "Bird counts", changes, || {}).unwrap();
                p.settle();
            };
            edit(vec![enter(k(1,1), "Count"), enter(k(1,2), "Finch"),
                      enter(k(2,1), "11"), enter(k(2,2), initial)]);
            edit(vec![Change::Model(ModelChange::CreateTable {
                selected: Area(k(1,1), k(2,2)), headers: true, style: None, name: Some("Birds".into()),
            })]);
            let at = k(2,4);
            edit(vec![enter(at, "=Birds[@Finch]"), enter(k(2,5), "=INDIRECT(MID(H2,2,255))"),
                      enter(k(2,6), "=B2"), enter(k(2,7), "=SUM(Birds[Finch])"),
                      enter(k(2,8), "=FORMULATEXT(D2)")]);
            let read = |expected: &str| {
                let q = Cells { interest: Interest::Area(Area(k(2,1), k(2,8))) };
                let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
                let cell = |c| cells.iter().find(|x| x.at == k(2,c)).unwrap();
                for c in 4..=8 { assert!(matches!(cell(c).shown.provenance, Provenance::Calculated { .. })); }
                for c in [2,6,7] { assert_eq!(cell(c).shown.value.display(), expected); }
                assert_eq!(cell(1).shown.value.display(), "11");
                assert_eq!(cell(4).input, cell(8).shown.value.display());
                (cell(4).input.clone(), cell(4).shown.value.display(), cell(5).shown.value.display())
            };
            let original = read(initial);
            assert_eq!(original.1, initial);
            assert_eq!(original.2, initial);
            edit(vec![enter(k(1,2), heading)]);
            let before = read(initial);
            assert_eq!(before.1, initial);
            s.select_cell(at);
            p.settle();
            s.begin_edit_on_formula_bar(at);
            p.settle();
            assert_eq!(s.edit().unwrap().text, before.0);
            assert!(p.press("Enter", Focus::Editor));
            let after = read(initial);
            if after != before {
                assert!(p.press("Ctrl+z", Focus::Stage));
                assert_eq!(read(initial), before);
                assert!(p.press("Ctrl+y", Focus::Stage));
                assert_eq!(read(initial), after);
            }
            edit(vec![enter(k(1,2), "Finch")]);
            let restored = read(initial);
            let bytes = p.host.with_session(SelectionCause::Open, |b| {
                let mut bytes = Vec::new();
                b.save_copy(&Default::default(), &mut bytes).unwrap();
                bytes
            });
            s.open("Birds.xlsx".into(), bytes);
            p.settle();
            assert_eq!(read(initial), restored);
            edit(vec![enter(k(2,2), "47")]);
            p.port.run(Operation::CalculateFull).unwrap();
            p.settle();
            let last = read("47");
            println!("{heading:?} {initial}: (D2 text, D2, E2) before {before:?}, Enter {after:?}, reopened {restored:?}, edit {last:?}");
            if before.2 != initial || after.1 != initial || last.1 != "47" || last.2 != "47" {
                errors.push((heading, initial));
            }
        }
    }
    assert!(errors.is_empty(), "The displayed formula no longer reads the second field: {errors:?}");
}
RS
run_case shown_field shown_field
