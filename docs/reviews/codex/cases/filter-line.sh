#!/usr/bin/env bash
# Run from the checkout being tested. Use Classic's actual selection and Fill Right.
source "$(dirname "$0")/shell-case.sh"
sed "s@^mod page;@#[path = \"$tests/page/mod.rs\"] mod page;@" "$tests/system_clipboard.rs" >"$out/filter_line.rs"
cat >>"$out/filter_line.rs" <<'RS'

#[test]
fn review_filter_line() {
    use calc_skin::{Change, Interest, ModelChange, Provenance, SelectionCause, SparklineKind,
        WorkbookPort, query::{Cells, Query}};

    let mut differences = vec![];
    for source in [false, true] {
        for separate in [true, false] {
            let p = Page::open();
            let k = |r, c| p.at(r, c);
            let change = |op| {
                dna_kit::changes::submit(p.session, "Bird survey", vec![Change::Model(op)], || {}).unwrap();
                p.settle();
            };
            let press = |key| {
                assert!(p.press(key, Focus::Stage));
                p.settle();
                assert!(p.session.last_refusal().is_none(), "{key}: {:?}", p.session.last_refusal());
            };
            for (row, values) in [(1, ["Site", "Before", "After"]), (2, ["Lake", "11", "11"]),
                (3, ["Hill", "22", "22"]), (4, ["Lake", "13", "13"])] {
                for (i, v) in values.into_iter().enumerate() { enter(&p, row, 1 + i as u32, v); }
            }
            enter(&p, 1, 4, "=SUM(C2:C4)");
            for c in [5, 6, 7, 8, 10, 11, 12] {
                enter(&p, 9, c, if c == 8 || c == 12 { "47" } else { "29" });
            }
            let insert = |c, first| change(ModelChange::InsertSparklines {
                data: Area(k(9, first), k(9, first + 2)), cells: Area(k(3, c), k(3, c)), kind: SparklineKind::Line,
            });
            if source { insert(2, 5); }
            insert(3, 10);
            change(ModelChange::ToggleAutoFilter { selected: Area(k(1, 1), k(4, 3)) });
            let filter = |clear| change(ModelChange::SetColumnFilter {
                at: k(1, 1), values: if clear { vec![] } else { vec!["Lake".into()] }, blank: false, clear,
            });
            filter(false);
            let read = |hidden| {
                p.host.read_session(|s| {
                    let geometry = s.host().sheet_geometry(k(3, 3).cell().unwrap().sheet()).unwrap();
                    assert_eq!([2, 3, 4].map(|r| geometry.row_hidden(r)), [false, hidden, false]);
                }).unwrap();
                let q = Cells { interest: Interest::Area(Area(k(1, 1), k(4, 4))) };
                let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
                let at = |r, c| cells.iter().find(|x| x.at == k(r, c)).unwrap();
                for c in [2, 3] {
                    assert_eq!([2, 3, 4].map(|r| at(r, c).shown.value.display().to_string()), ["11", "22", "13"]);
                }
                assert!(matches!(at(1, 4).shown.provenance, Provenance::Calculated { .. }));
                assert_eq!(at(1, 4).shown.value.display(), "46");
                at(3, 3).mark.as_ref().and_then(|m| m.sparkline.as_ref()).map(|s| s.values.clone())
            };
            let reopen = || {
                let mut file = vec![];
                p.host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut file).unwrap());
                p.session.open("Birds.xlsx".into(), file);
                p.settle();
            };
            let before = read(true);
            assert_eq!(before, Some(vec![Some(29.), Some(29.), Some(47.)]));
            if separate {
                for r in [2, 4] {
                    select(&p, (r, 2), (r, 3));
                    press("Ctrl+r");
                }
            } else {
                select(&p, (2, 2), (2, 2));
                press("Shift+ArrowRight");
                press("Shift+ArrowDown");
                assert_eq!(selected(&p), [Area(k(2, 2), k(4, 3))]);
                let revision = p.session.stamp().unwrap().model;
                press("Ctrl+r");
                if revision != p.session.stamp().unwrap().model {
                    let after = read(true);
                    press("Ctrl+z");
                    assert_eq!(read(true), before);
                    press("Ctrl+y");
                    assert_eq!(read(true), after);
                }
            }
            let after = read(true);
            reopen();
            assert_eq!(read(true), after);
            filter(true);
            assert_eq!(read(false), after);
            enter(&p, 9, 12, "11");
            let final_line = read(false);
            reopen();
            assert_eq!(read(false), final_line);
            println!("B3 line: {source}, separate: {separate}. C3: {after:?}, after L9 changes: {final_line:?}");
            if after != before || final_line != Some(vec![Some(29.), Some(29.), Some(11.)]) {
                differences.push((source, separate));
            }
        }
    }
    assert!(differences.is_empty(), "Fill Right changed the skipped chart: {differences:?}");
}
RS
run_case filter_line review_filter_line
