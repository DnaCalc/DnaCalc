//! Keep the count at 29 while changing whether and how a formula supplies it.
//! SameCount.tla supplies the edit orders and the six expected audit readings.
use super::*;
use calc_host::{Axis, AxisChange, AxisEdit, CellEdit, NameScope};
use std::collections::BTreeMap;

#[test]
fn facts() {
    let dump = std::fs::read_to_string(std::env::var("SAME_COUNT").unwrap()).unwrap();
    let mut plans = BTreeMap::new();
    for state in dump.trim().split("\n\n") {
        let field = |name: &str| {
            let prefix = format!("/\\ {name} = ");
            state.lines().find_map(|l| l.strip_prefix(&prefix)).unwrap()
        };
        if field("pending") != "FALSE" {
            continue;
        }
        let path = field("path").replace(['<', '>', '"', ',', ' '], "");
        let first = field("first").parse::<u32>().unwrap();
        let facts = field("facts").replace(['<', '>'], "");
        let values: Vec<u32> = facts.split(", ").map(|n| n.parse().unwrap()).collect();
        assert_eq!(values.len(), 6);
        let expected = (first, values);
        assert_eq!(
            plans.entry(path).or_insert_with(|| expected.clone()),
            &expected
        );
    }

    let mut seed = session(blank_package(), 1, true);
    let sheet = seed.host().sheets()[0].id();
    let key = |r, c| CellKey::new(sheet, r, c).unwrap();
    let range = "$A$10:$A$15";
    send(
        &mut seed,
        SkinIntent::Edit {
            edits: vec![CellEdit::SetName {
                scope: NameScope::Workbook,
                name: "Sites".into(),
                formula: Some(format!("=Sheet1!{range}").into()),
            }],
        },
    );
    settle(&mut seed);
    let enter = |r, c, text: &str| (GridArea::cell(key(r, c)), text.into());
    let audit = |q: &str| {
        format!(
            "SUM({q})+100*ISFORMULA({q})+10*ISBLANK({q})+IFNA(SWITCH(FORMULATEXT({q}),\"=29\",1,\"=11+18\",2,\"=12+17\",3,4),0)"
        )
    };
    let mut entries = vec![
        enter(1, 1, "3"),
        enter(10, 1, "29"),
        enter(11, 1, "=29"),
        enter(12, 1, "=11+18"),
        enter(13, 1, "=SEQUENCE($A$1,1,29,0)"),
        enter(1, 7, "=F1+2*F2+3*F3"),
    ];
    for i in 1..=6 {
        entries.push(enter(i, 2, &format!("={}", audit(&format!("A{}", i + 9)))));
    }
    for (col, src) in [(3, range), (5, "Sites")] {
        entries.push(enter(
            1,
            col,
            &format!("=BYROW({src},LAMBDA(line,{}))", audit("line")),
        ));
        let read = audit(&format!("INDEX({src},idx,1)"));
        entries.push(enter(
            1,
            col + 1,
            &format!("=MAP(SEQUENCE(6),LAMBDA(idx,{read}))"),
        ));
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
    let entries = (1..=33).map(|i| enter(8, i, &format!("=G1+{i}"))).collect();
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
    let (mut trials, mut cancelled, mut workers) = (0, 0, 0);
    for path in plans.keys().filter(|p| p.len() == 6) {
        let check = |b: &mut HostSession, p: &str| {
            settle(b);
            let (first, v) = &plans[p];
            let weight = v[0] + 2 * v[1] + 3 * v[2];
            let mut want = vec![(key(1, 7), weight)];
            for c in 2..=6 {
                want.extend((1..=6).zip(v).map(|(r, &n)| (key(r, c), n)));
            }
            want.extend((1..=33).map(|i| (key(8, i), weight + i)));
            let cells = want.iter().map(|&(at, _)| at).collect();
            let page = project(b.host(), &ProjectionRequest { cells }).unwrap();
            assert_eq!(page.cells().len(), want.len());
            for (cell, (at, n)) in page.cells().iter().zip(want) {
                assert_eq!(cell.at(), at);
                assert!(
                    matches!(cell.value(), ProjectedValue::Calculated { value, calculation, .. }
                    if !calculation.held_by_circular_rule() && value.as_number() == Some(n.into())),
                    "{path} after {p}: {cell:?} expected {n}"
                );
            }
            for row in [first + 4, first + 5] {
                assert_eq!(
                    b.host().spill_owner(key(row, 1)),
                    (v[4] == 29).then_some(key(first + 3, 1))
                );
            }
        };
        let mut b = session(bytes.clone(), 4, true);
        send(&mut b, SkinIntent::Rebuild);
        check(&mut b, "");
        b.set_calculation_budget(WorkBudget::evaluations(1));
        for (i, action) in path.bytes().enumerate() {
            let p = &path[..=i];
            let (first, values) = &plans[p];
            let put = |row, text: &str| SkinIntent::EnterCell {
                at: key(row, 1),
                text: text.into(),
            };
            send(
                &mut b,
                match action {
                    b'I' => SkinIntent::EditAxis(
                        AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, 9, 1).unwrap(),
                    ),
                    b'L' => put(*first, "=29"),
                    b'R' => put(first + 1, "29"),
                    b'T' => put(first + 2, "=12+17"),
                    b'S' => put(1, if values[4] == 10 { "1" } else { "3" }),
                    _ => unreachable!(),
                },
            );
            if i < 5 && b.has_pending_calculation() {
                if i % 2 == 0 {
                    b.cancel_calculation();
                    assert_eq!(b.advance_calculation(), HostProgress::Cancelled);
                    cancelled += 1;
                }
            } else {
                check(&mut b, p);
            }
            let mut fresh = session(save(&mut b), 1, true);
            send(&mut fresh, SkinIntent::Rebuild);
            check(&mut fresh, p);
        }
        send(&mut b, SkinIntent::Undo);
        check(&mut b, &path[..5]);
        send(&mut b, SkinIntent::Redo);
        check(&mut b, path);
        b.set_calculation_budget(WorkBudget::UNLIMITED);
        let readers = observed(&mut b)
            .into_iter()
            .filter(|c| c.row() == 8)
            .count();
        assert!(readers > 0, "no dependent ran on a worker: {path}");
        workers += readers;
        check(&mut b, path);
        trials += 1;
    }
    println!("{trials} orders, {cancelled} cancellations, {workers} dependent worker evaluations");
    assert_eq!(trials, 360);
    assert!(cancelled > 0);
}
