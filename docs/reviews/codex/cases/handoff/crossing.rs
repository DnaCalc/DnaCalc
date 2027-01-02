//! Replay Crossing.tla's edit orders. A fresh single-thread calculation must
//! give the answers for the saved edits, even when the original was cancelled.
use super::*;
use calc_host::{CellEdit, NameScope};
use std::collections::BTreeMap;

#[test]
fn exchange() {
    let dump = std::fs::read_to_string(std::env::var("CROSSING_DUMP").unwrap()).unwrap();
    let mut plans = BTreeMap::new();
    for state in dump.trim().split("\n\n") {
        let field = |name: &str| {
            let prefix = format!("/\\ {name} = ");
            state.lines().find_map(|l| l.strip_prefix(&prefix)).unwrap()
        };
        if field("pending") != "FALSE" {
            continue;
        }
        let orders = plans
            .entry(field("start") == "TRUE")
            .or_insert_with(BTreeMap::new);
        let path = field("path").replace(['<', '>', '"', ',', ' '], "");
        let values = field("answers").replace(['<', '>'], "");
        let counts: Vec<u32> = values.split(", ").map(|v| v.parse().unwrap()).collect();
        assert_eq!(counts.len(), 5);
        assert_eq!(
            orders.entry(path).or_insert_with(|| counts.clone()),
            &counts
        );
    }
    let (mut trials, mut cancelled, mut workers) = (0, 0, 0);
    for (start, orders) in plans {
        let mut seed = session(blank_package(), 1, true);
        let sheet = seed.host().sheets()[0].id();
        let key = |r, c| CellKey::new(sheet, r, c).unwrap();
        let name = |i| CellEdit::SetName {
            scope: NameScope::Workbook,
            name: format!("Key_{i}").into(),
            formula: Some(
                if i == 2 {
                    "=Sheet1!$D$4"
                } else {
                    "=Sheet1!$B$2"
                }
                .into(),
            ),
        };
        send(
            &mut seed,
            SkinIntent::Edit {
                edits: vec![name(1), name(2)],
            },
        );
        settle(&mut seed);
        let entry = |r, c, text: &str| (GridArea::cell(key(r, c)), text.into());
        let mut entries = vec![
            entry(1, 4, if start { "1" } else { "2" }),
            entry(2, 4, "11"),
            entry(3, 4, "11"),
            entry(4, 4, "29"),
            entry(2, 1, "=SEQUENCE(1,3-D1,D2,18)"),
            entry(1, 2, "=SEQUENCE(D1,1,D3,18)"),
            entry(1, 6, "=B2"),
            entry(2, 6, "=Key_1"),
            entry(3, 6, "=SUM(G1#)"),
        ];
        let lookup = |i: &str| {
            format!("IFERROR(INDIRECT(\"Key_\"&IF($D$1=1,IF({i}<=3,{i},1),IF({i}<=3,4-{i},3))),29)")
        };
        entries.push(entry(
            1,
            7,
            &format!("=MAP(SEQUENCE(5),LAMBDA(idx,{}))", lookup("idx")),
        ));
        for r in 1..=5 {
            entries.push(entry(r, 8, &format!("={}", lookup("ROW()"))));
        }
        send(
            &mut seed,
            SkinIntent::EnterEntries {
                entries,
                form: FormulaForm::Dynamic,
                regional: false,
            },
        );
        settle(&mut seed);
        let entries = (1..=33).map(|i| entry(i, 9, &format!("=F3+{i}"))).collect();
        send(
            &mut seed,
            SkinIntent::EnterEntries {
                entries,
                form: FormulaForm::Legacy,
                regional: false,
            },
        );
        settle(&mut seed);
        let save = |b: &mut HostSession| {
            let mut bytes = Vec::new();
            b.save_copy(&Default::default(), &mut bytes).unwrap();
            bytes
        };
        let bytes = save(&mut seed);
        for path in orders.keys().filter(|p| p.len() == 5) {
            let across = |p: &str| start ^ (p.matches('S').count() == 1);
            let check = |b: &mut HostSession, p: &str| {
                settle(b);
                let expected = &orders[p];
                let owner = if across(p) { key(2, 1) } else { key(1, 2) };
                assert_eq!(
                    b.host().spill_owner(key(2, 2)),
                    Some(owner),
                    "{start} {path} {p}"
                );
                let site = expected[if across(p) { 0 } else { 2 }];
                let total: u32 = expected.iter().sum();
                let mut want = vec![
                    (key(2, 2), site),
                    (key(1, 6), site),
                    (key(2, 6), site),
                    (key(3, 6), total),
                ];
                for col in [7, 8] {
                    want.extend((1..=5).zip(expected).map(|(i, &n)| (key(i, col), n)));
                }
                want.extend((1..=33).map(|i| (key(i, 9), total + i)));
                let cells = want.iter().map(|&(at, _)| at).collect();
                let page = project(b.host(), &ProjectionRequest { cells }).unwrap();
                assert_eq!(page.cells().len(), want.len());
                for (cell, (at, n)) in page.cells().iter().zip(want) {
                    assert_eq!(cell.at(), at);
                    assert!(
                        matches!(cell.value(), ProjectedValue::Calculated { value, calculation, .. }
                        if !calculation.held_by_circular_rule() && value.as_number() == Some(n.into())),
                        "{start} {path} {p} {cell:?} expected {n}"
                    );
                }
            };
            let mut b = session(bytes.clone(), 4, true);
            send(&mut b, SkinIntent::Rebuild);
            check(&mut b, "");
            b.set_calculation_budget(WorkBudget::evaluations(1));
            for (i, command) in path.bytes().enumerate() {
                let p = &path[..=i];
                let change = |r, text: &str| SkinIntent::EnterCell {
                    at: key(r, 4),
                    text: text.into(),
                };
                send(
                    &mut b,
                    match command {
                        b'S' => change(1, if across(p) { "1" } else { "2" }),
                        b'H' => change(2, "29"),
                        b'V' => change(3, "43"),
                        b'N' => SkinIntent::Edit {
                            edits: vec![name(3)],
                        },
                        _ => unreachable!(),
                    },
                );
                if i < 4 && b.has_pending_calculation() {
                    b.cancel_calculation();
                    assert_eq!(b.advance_calculation(), HostProgress::Cancelled);
                    cancelled += 1;
                } else {
                    check(&mut b, p);
                }
                let mut fresh = session(save(&mut b), 1, true);
                send(&mut fresh, SkinIntent::Rebuild);
                check(&mut fresh, p);
            }
            send(&mut b, SkinIntent::Undo);
            check(&mut b, &path[..4]);
            send(&mut b, SkinIntent::Redo);
            check(&mut b, path);
            b.set_calculation_budget(WorkBudget::UNLIMITED);
            let readers = observed(&mut b)
                .into_iter()
                .filter(|cell| cell.column() == 9)
                .count();
            assert!(readers > 0, "no dependent ran on a worker: {start} {path}");
            workers += readers;
            check(&mut b, path);
            trials += 1;
        }
    }
    println!("{trials} orders, {cancelled} cancellations, {workers} dependent worker evaluations");
    assert_eq!(trials, 120);
    assert!(cancelled > 0);
}
