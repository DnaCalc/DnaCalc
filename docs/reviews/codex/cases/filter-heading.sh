#!/usr/bin/env bash
# Change only the selection used for Sort A to Z in Classic.
source "$(dirname "$0")/shell-case.sh"
printf '#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >"$out/filter_heading.rs"
cat >>"$out/filter_heading.rs" <<'RS'
use calc_skin::{Change, Interest, ModelChange, Operation, Provenance, SelectionCause,
    SourceRef, WorkbookPort, grid::Area, query::{Cells, Query}};
use dna_kit::{Focus, changes::{enter, submit}};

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
RS
run_case filter_heading filter_heading
