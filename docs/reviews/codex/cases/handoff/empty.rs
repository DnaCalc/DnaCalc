//! Empty.tla: separate a deliberately held table result from an incorrect current one.
use super::*;
use calc_host::{Axis, AxisChange, AxisEdit};
use calc_skin::{
    Change, ModelChange, Origin, SelectionCause, ViewId, WritePolicy,
    grid::{Area, Key},
};
use std::collections::BTreeMap;

#[test]
fn refill() {
    let dump = std::fs::read_to_string(std::env::var("EMPTY_TABLE").unwrap()).unwrap();
    let mut plans = BTreeMap::new();
    for state in dump.trim().split("\n\n") {
        let field = |name: &str| {
            let prefix = format!("/\\ {name} = ");
            state.lines().find_map(|l| l.strip_prefix(&prefix)).unwrap()
        };
        let path = field("path").replace(['<', '>', '"', ',', ' '], "");
        let stored = field("stored")
            .trim_matches(['<', '>'])
            .split_once(", ")
            .unwrap();
        let expected = (
            (
                field("rows").parse::<u32>().unwrap(),
                field("offset").parse::<u32>().unwrap(),
            ),
            (
                stored.0.parse::<u32>().unwrap(),
                stored.1.parse::<u32>().unwrap(),
            ),
            field("status") == "\"held\"",
        );
        assert_eq!(*plans.entry(path).or_insert(expected), expected);
    }
    assert_eq!(plans.len(), 171);

    let (host, s) = super::super::blank();
    let port = host.connect(
        Origin::User {
            view: ViewId("classic".into()),
        },
        WritePolicy::Commit,
    );
    let mut edit = super::super::edits(&host, &port);
    let at = |r, c| Key(s.0, s.1, r, c);
    let put = |r, c, text: &str| {
        Change::Model(ModelChange::Enter {
            at: at(r, c),
            text: text.into(),
            over: false,
        })
    };
    edit(vec![
        put(1, 1, "Site"),
        put(1, 2, "Birds"),
        put(1, 3, "7"),
        put(2, 1, "Lake"),
        put(2, 2, "11"),
        put(3, 1, "Marsh"),
        put(3, 2, "14"),
        put(4, 1, "Grove"),
        put(4, 2, "17"),
    ])
    .unwrap();
    edit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(at(1, 1), at(4, 2)),
        headers: true,
        style: None,
        name: Some("Visits".into()),
    })])
    .unwrap();
    let mut formulas = vec![
        put(1, 4, "=SUM(Visits[Birds])"),
        put(1, 5, "=COUNT(Visits[Birds])"),
        put(1, 6, "=D1+101*E1+C1"),
        put(1, 7, "=SUM(Visits[Birds])+101*COUNT(Visits[Birds])+C1"),
    ];
    for i in 1..=17 {
        formulas.push(put(1, 7 + i, &format!("=$F$1*{i}+$G$1")));
    }
    edit(formulas).unwrap();
    let save = |b: &mut HostSession| {
        let mut bytes = Vec::new();
        b.save_copy(&Default::default(), &mut bytes).unwrap();
        bytes
    };
    let seed = host.with_session(SelectionCause::Open, save);
    let (mut trials, mut active, mut cancelled, mut workers) = (0, 0, 0, 0);
    for path in plans.keys().filter(|p| p.len() == 5) {
        for cancel in [false, true] {
            let mut b = session(seed.clone(), 4, true);
            let sheet = b.host().sheets()[0].id();
            let key = |r, c| CellKey::new(sheet, r, c).unwrap();
            let check = |book: &mut HostSession, prefix: &str, rebuilt: bool| {
                settle(book);
                let (authored, stored, held) = plans[prefix];
                let (rows, offset) = if rebuilt || held { authored } else { stored };
                let (sum, count) = match rows {
                    0 => (0, 0),
                    1 => (42, 3),
                    2 => (47, 1),
                    _ => unreachable!(),
                };
                let score = sum + 101 * count + offset;
                let mut want = vec![sum, count, score, score];
                want.extend((2..=18).map(|i| score * i));
                let cells = (4..=24).map(|c| key(1, c)).collect();
                let page = project(book.host(), &ProjectionRequest { cells }).unwrap();
                assert_eq!(page.cells().len(), want.len());
                for (cell, n) in page.cells().iter().zip(want) {
                    assert!(
                        matches!(cell.value(), ProjectedValue::Calculated { value, calculation, .. }
                        if !calculation.held_by_circular_rule() && value.as_number() == Some(n.into())),
                        "{path} after {prefix}: {cell:?} expected {n}"
                    );
                }
            };
            send(&mut b, SkinIntent::Rebuild);
            check(&mut b, "", true);
            b.set_calculation_budget(WorkBudget::evaluations(1));
            for (i, action) in path.bytes().enumerate() {
                let prefix = &path[..=i];
                if action == b'S' {
                    let mut copy = session(save(&mut b), 1, true);
                    send(&mut copy, SkinIntent::Rebuild);
                    check(&mut copy, prefix, true);
                    continue;
                }
                if action == b'D' && b.has_pending_calculation() {
                    active += 1;
                }
                send(
                    &mut b,
                    match action {
                        b'D' => SkinIntent::EditAxis(
                            AxisEdit::new(sheet, Axis::Rows, AxisChange::Delete, 2, 3).unwrap(),
                        ),
                        b'R' => SkinIntent::EnterCell {
                            at: key(2, 2),
                            text: "47".into(),
                        },
                        b'X' => SkinIntent::EnterCell {
                            at: key(1, 3),
                            text: "17".into(),
                        },
                        b'F' => SkinIntent::Recalculate,
                        _ => unreachable!(),
                    },
                );
                // Do not count the deliberately held result after Delete as a calculation.
                if b.has_pending_calculation() && path[i + 1..].bytes().any(|a| a != b'S') {
                    if cancel && i % 2 == 0 {
                        b.cancel_calculation();
                        assert_eq!(b.advance_calculation(), HostProgress::Cancelled);
                        cancelled += 1;
                    }
                } else if !plans[prefix].2 {
                    check(&mut b, prefix, false);
                }
            }
            check(&mut b, path, false);
            let mut copy = session(save(&mut b), 1, true);
            send(&mut copy, SkinIntent::Rebuild);
            check(&mut copy, path, true);
            b.set_calculation_budget(WorkBudget::UNLIMITED);
            let readers = observed(&mut b).iter().filter(|c| c.column() >= 8).count();
            assert!(readers > 0, "no worker evaluated a dependent: {path}");
            workers += readers;
            check(&mut b, path, false);
            trials += 1;
        }
    }
    println!(
        "{trials} trials, {active} busy deletions, {cancelled} cancellations, {workers} dependent worker evaluations"
    );
    assert_eq!(trials, 120);
    assert!(active > 0 && cancelled > 0);
}
