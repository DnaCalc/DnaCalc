//! Replay Readings.tla. Check each reference separately, including in copies
//! saved while a calculation is unfinished. A sum alone misses reversed data.
use super::super::{blank, edits};
use super::*;
use calc_skin::{
    Change, ChartChoice, ModelChange, NameChange, NameScope, Origin, SelectionCause, SparklineKind,
    ViewId, WritePolicy,
    grid::{Area, Key},
};
use std::collections::BTreeMap;

#[test]
fn moved() {
    let dump = std::fs::read_to_string(std::env::var("READINGS_DUMP").unwrap()).unwrap();
    let mut plans = BTreeMap::new();
    for state in dump.trim().split("\n\n") {
        let field = |k| {
            let key = format!("/\\ {k} = ");
            state
                .lines()
                .find_map(|l| l.strip_prefix(&key))
                .unwrap()
                .replace(['<', '>', '"', ' '], "")
        };
        let seq = |k| {
            field(k)
                .split(',')
                .map(|n| n.parse::<u32>().unwrap())
                .collect::<Vec<_>>()
        };
        let orders = plans.entry(seq("route")).or_insert_with(BTreeMap::new);
        let expected = (seq("data"), seq("uses"));
        assert_eq!(
            orders
                .entry(field("path").replace(',', ""))
                .or_insert_with(|| expected.clone()),
            &expected
        );
    }
    assert_eq!(plans.values().map(BTreeMap::len).sum::<usize>(), 352);
    let (base, s) = blank();
    let port = base.connect(
        Origin::User {
            view: ViewId("classic".into()),
        },
        WritePolicy::Commit,
    );
    let mut edit = edits(&base, &port);
    let at = |r, c| Key(s.0, s.1, r, c);
    let put = |r, c, text: &str| {
        Change::Model(ModelChange::Enter {
            at: at(r, c),
            text: text.into(),
            over: false,
        })
    };
    edit(vec![put(2, 2, "11"), put(3, 2, "29"), put(4, 2, "47")]).unwrap();
    edit(vec![Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define {
            name: "SiteCounts".into(),
            formula: "=Sheet1!$B$2:$B$4".into(),
            comment: None,
        },
    })])
    .unwrap();
    let mut formulas = vec![
        put(1, 10, "=B2+2*B3+3*B4"),
        put(
            2,
            10,
            "=INDEX(SiteCounts,1)+2*INDEX(SiteCounts,2)+3*INDEX(SiteCounts,3)",
        ),
    ];
    formulas.extend((1..=17).map(|r| put(r, 11, &format!("=J1*{r}+J2"))));
    edit(formulas).unwrap();
    let data = Area(at(2, 2), at(4, 2));
    edit(vec![Change::Model(ModelChange::InsertChart {
        selected: data,
        chart: ChartChoice::Column,
        shown: Area(at(20, 2), at(45, 16)),
        by_rows: Some(false),
    })])
    .unwrap();
    edit(vec![Change::Model(ModelChange::InsertSparklines {
        data,
        cells: Area(at(6, 10), at(6, 10)),
        kind: SparklineKind::Line,
    })])
    .unwrap();
    let save = |book: &mut HostSession| {
        let mut bytes = Vec::new();
        book.save_copy(&Default::default(), &mut bytes).unwrap();
        bytes
    };
    let bytes = base.with_session(SelectionCause::Open, save);
    let mut wrong = [0usize; 4];
    let (mut trials, mut states, mut cancelled, mut busy, mut workers) = (0, 0, 0, 0, 0);
    for (route, orders) in plans {
        for path in orders.keys().filter(|p| p.len() == 5) {
            for cancel in [false, true] {
                let mut b = session(bytes.clone(), 4, true);
                let sheet = b.host().sheets()[0].id();
                let k = |r, c| CellKey::new(sheet, r, c).unwrap();
                let col = |i: usize| GridArea::new(k(2, 2 * route[i]), k(4, 2 * route[i])).unwrap();
                let mut check = |book: &mut HostSession, p: &str| {
                    settle(book);
                    let (data, uses) = &orders[p];
                    let points = |i: usize| {
                        let start = 3 * (uses[i] as usize - 1);
                        data[start..start + 3]
                            .iter()
                            .map(|&n| (n > 0).then_some(n as f64))
                            .collect::<Vec<_>>()
                    };
                    let weight = |i| {
                        points(i)
                            .iter()
                            .enumerate()
                            .map(|(j, v)| (j + 1) as f64 * v.unwrap())
                            .sum::<f64>()
                    };
                    let direct = calculated(book, k(1, 10));
                    let named = calculated(book, k(2, 10));
                    for r in 1..=17 {
                        assert_eq!(calculated(book, k(r, 11)), direct * r as f64 + named);
                    }
                    let charts = book.host().charts(sheet).0;
                    let chart = &charts[0].plots[0].series[0];
                    assert!(!chart.cached);
                    let lines = book.host().sparklines(sheet);
                    let line = &lines[0].1[0];
                    assert_eq!(line.cell, k(6, 10));
                    let errors = [
                        direct != weight(0),
                        named != weight(1),
                        chart.values != points(2),
                        line.values != points(3),
                    ];
                    if errors.contains(&true) && wrong == [0; 4] {
                        println!(
                            "First mismatch: {route:?} after {p}: {direct} {named}, chart {:?}, line {:?}, expected {data:?} via {uses:?}",
                            chart.values, line.values
                        );
                    }
                    for (n, error) in wrong.iter_mut().zip(errors) {
                        *n += usize::from(error);
                    }
                    states += 1;
                };
                send(&mut b, SkinIntent::Rebuild);
                check(&mut b, "");
                b.set_calculation_budget(WorkBudget::evaluations(1));
                for (i, op) in path.bytes().enumerate() {
                    let p = &path[..=i];
                    let m = path[..i].matches('M').count();
                    let command = match op {
                        b'M' => SkinIntent::Copy {
                            from: col(m),
                            to: col(m + 1),
                            cut: true,
                        },
                        b'E' => SkinIntent::EnterCell {
                            at: k(3, 2 * route[m]),
                            text: "53".into(),
                        },
                        b'R' => SkinIntent::EnterEntries {
                            entries: (2..=4)
                                .zip(["47", "29", "11"])
                                .map(|(r, v)| (GridArea::cell(k(r, 2 * route[m - 1])), v.into()))
                                .collect(),
                            form: FormulaForm::Legacy,
                            regional: false,
                        },
                        b'S' => {
                            busy += usize::from(b.has_pending_calculation());
                            let mut copy = session(save(&mut b), 1, true);
                            send(&mut copy, SkinIntent::Rebuild);
                            check(&mut copy, p);
                            continue;
                        }
                        _ => unreachable!(),
                    };
                    send(&mut b, command);
                    if b.has_pending_calculation() && path[i + 1..].bytes().any(|a| a != b'S') {
                        if cancel {
                            b.cancel_calculation();
                            assert_eq!(b.advance_calculation(), HostProgress::Cancelled);
                            cancelled += 1;
                        }
                    } else {
                        check(&mut b, p);
                    }
                }
                let mut copy = session(save(&mut b), 1, true);
                send(&mut copy, SkinIntent::Rebuild);
                check(&mut copy, path);
                b.set_calculation_budget(WorkBudget::UNLIMITED);
                workers += observed(&mut b).iter().filter(|c| c.column() == 11).count();
                check(&mut b, path);
                trials += 1;
            }
        }
    }
    println!(
        "{trials} trials, {states} states, {busy} busy saves, {cancelled} cancellations, {workers} worker readings; mismatches [direct, name, chart, sparkline]: {wrong:?}"
    );
    assert_eq!(trials, 240);
    assert!(busy > 0 && cancelled > 0 && workers > 0);
    assert_eq!(wrong, [0; 4]);
}
