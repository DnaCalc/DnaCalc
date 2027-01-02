#!/usr/bin/env bash
# Classic's Point editor, the table inventory and the worksheet service. No DOM required.
source "$(dirname "$0")/shell-case.sh"
printf '#[path = "%s/page/mod.rs"] mod page;\n' "$tests" >"$out/point_column.rs"
cat >>"$out/point_column.rs" <<'RS'
use calc_skin::{Change, Interest, InventoryItem, InventoryKind, ModelChange, Operation, Provenance,
    SelectionCause, WorkbookPort, grid::Area, query::{Cells, Inventory, Query}};
use dna_formula_ui::{editor::pointed_table_reference, formula_field::{FormulaAssist, PointedCellReference}};
use dna_kit::changes::{enter, submit};
use leptos::prelude::*;

#[test]
fn point_column() {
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
RS
run_case point_column point_column
