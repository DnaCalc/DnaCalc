//! Replay Obstruction.tla and OneVisit.tla. A saved copy must open and give the same answers
//! as completing that prefix of the edits, even when the next edit cancels work.
use super::*;
use calc_host::{CellEdit, value::WorksheetErrorCode};
use std::collections::BTreeMap;

fn save(book: &mut HostSession) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.save_copy(&Default::default(), &mut bytes).unwrap();
    bytes
}

fn field<'a>(state: &'a str, name: &str) -> &'a str {
    let prefix = format!("/\\ {name} = ");
    state.lines().find_map(|l| l.strip_prefix(&prefix)).unwrap()
}

fn numbers(state: &str, name: &str) -> Vec<u32> {
    field(state, name)
        .trim_matches(['<', '>'])
        .split(", ")
        .map(|v| v.parse().unwrap())
        .collect()
}

// All ways of finishing a prefix must give the same answer for that setup.
fn predictions<'a, K: Ord>(
    dump: &'a str,
    answer: &str,
    setup: impl Fn(&'a str) -> K,
) -> BTreeMap<K, BTreeMap<String, Vec<u32>>> {
    let mut plans = BTreeMap::new();
    for state in dump.trim().split("\n\n") {
        if field(state, "pending") == "TRUE" {
            continue;
        }
        let path = field(state, "path").replace(['<', '>', '"', ',', ' '], "");
        let result = numbers(state, answer);
        let orders = plans.entry(setup(state)).or_insert_with(BTreeMap::new);
        assert_eq!(
            orders.entry(path).or_insert_with(|| result.clone()),
            &result
        );
    }
    plans
}

#[test]
fn toggle() {
    let dump = std::fs::read_to_string(std::env::var("OBSTRUCTION_DUMP").unwrap()).unwrap();
    let plans = predictions(&dump, "result", |s| field(s, "start") == "TRUE");
    let (mut trials, mut cancelled, mut workers, mut busy, mut refused) = (0, 0, 0, 0, 0);
    for (start, orders) in plans {
        let mut seed = session(blank_package(), 1, true);
        let sheet = seed.host().sheets()[0].id();
        let k = |r, c| CellKey::new(sheet, r, c).unwrap();
        let enter = |r, c, text: &str| SkinIntent::EnterCell {
            at: k(r, c),
            text: text.into(),
        };
        let mut entries = Vec::new();
        let mut put = |r, c, v: &str| entries.push((GridArea::cell(k(r, c)), v.into()));
        put(1, 4, "11");
        put(2, 4, "13");
        if start {
            put(3, 2, "=D2");
        }
        put(1, 5, "=B3");
        put(2, 5, "=IFERROR(SUM(B1#),999)");
        put(3, 5, "=B3+E2");
        for r in 1..=17 {
            put(r, 6, &format!("=$E$3+{r}*$E$1"));
        }
        send(
            &mut seed,
            SkinIntent::EnterEntries {
                entries,
                form: FormulaForm::Legacy,
                regional: false,
            },
        );
        settle(&mut seed);
        send(&mut seed, enter(1, 2, "=SEQUENCE(3,1,D1)"));
        settle(&mut seed);
        let bytes = save(&mut seed);
        let mut cells = vec![k(1, 2), k(2, 2), k(3, 2), k(1, 5), k(2, 5), k(3, 5)];
        cells.extend((1..=17).map(|i| k(i, 6)));
        let req = ProjectionRequest { cells };
        let check = |book: &mut HostSession, prefix: &str| {
            settle(book);
            let result = &orders[prefix];
            let blocked = result[1] == 999;
            let base = if prefix.contains('A') { 29 } else { 11 };
            let mut expected = vec![base, base + 1, result[0]];
            expected.extend_from_slice(result);
            expected.extend((1..=17).map(|i| result[2] + i * result[0]));
            let page = project(book.host(), &req).unwrap();
            assert_eq!(page.cells().len(), expected.len());
            for (i, (cell, n)) in page.cells().iter().zip(expected).enumerate() {
                assert_eq!(cell.at(), req.cells[i]);
                let ok = match cell.value() {
                    ProjectedValue::Empty => blocked && i == 1,
                    ProjectedValue::Calculated { value, .. } if blocked && i == 0 => {
                        value.as_error() == Some(WorksheetErrorCode::Spill)
                    }
                    ProjectedValue::Calculated { value, .. } => {
                        !(blocked && i == 1) && value.as_number() == Some(n.into())
                    }
                    _ => false,
                };
                assert!(
                    ok,
                    "start {start} after {prefix}: expected {n}, blocked {blocked}, got {cell:?}"
                );
            }
        };
        for path in orders.keys().filter(|p| p.len() == 6) {
            let mut book = session(bytes.clone(), 4, true);
            send(&mut book, SkinIntent::Rebuild);
            check(&mut book, "");
            book.set_calculation_budget(WorkBudget::evaluations(1));
            for (i, action) in path.bytes().enumerate() {
                let prefix = &path[..=i];
                let op = match action {
                    b'A' => enter(1, 4, "29"),
                    b'B' => enter(2, 4, "47"),
                    b'R' => enter(3, 5, "=E2+2*B3"),
                    b'T' if path[..i].contains('T') == start => enter(3, 2, "=D2"),
                    b'T' => SkinIntent::Edit {
                        edits: vec![CellEdit::Clear {
                            area: GridArea::cell(k(3, 2)),
                        }],
                    },
                    b'S' => {
                        busy += usize::from(book.has_pending_calculation());
                        let data = Arc::new(MemorySource::new(save(&mut book)));
                        match HostSession::open(data, &Default::default(), Default::default()) {
                            Ok(mut copy) => {
                                send(&mut copy, SkinIntent::Rebuild);
                                check(&mut copy, prefix);
                            }
                            Err(e) => {
                                if refused == 0 {
                                    println!("First refusal: start {start}, {prefix}: {e:?}");
                                }
                                refused += 1;
                            }
                        }
                        continue;
                    }
                    _ => unreachable!(),
                };
                send(&mut book, op);
                if book.has_pending_calculation() && path[i + 1..].bytes().any(|a| a != b'S') {
                    if i % 2 == 0 {
                        book.cancel_calculation();
                        assert_eq!(book.advance_calculation(), HostProgress::Cancelled);
                        cancelled += 1;
                    }
                } else {
                    check(&mut book, prefix);
                }
            }
            check(&mut book, path);
            let mut copy = session(save(&mut book), 1, true);
            send(&mut copy, SkinIntent::Rebuild);
            check(&mut copy, path);
            book.set_calculation_budget(WorkBudget::UNLIMITED);
            workers += observed(&mut book)
                .iter()
                .filter(|k| k.column() == 6)
                .count();
            check(&mut book, path);
            trials += 1;
        }
    }
    println!(
        "{trials} trials, {cancelled} cancellations, {busy} busy saves, {workers} worker readings, {refused} copies refused"
    );
    assert_eq!(trials, 720);
    assert!(busy > 0 && cancelled > 0 && workers > 0);
    assert_eq!(refused, 0, "every intermediate copy must open");
}

// The literal 13 can move onto a calculated 13. Check ownership even
// when a saved copy looks just like the live sheet at that address.
#[test]
fn one_visit() {
    let dump = std::fs::read_to_string(std::env::var("VISIT_DUMP").unwrap()).unwrap();
    let plans = predictions(&dump, "report", |s| {
        (field(s, "left"), field(s, "right"), numbers(s, "route"))
    });
    assert_eq!(plans.len(), 16);
    let (mut trials, mut lost, mut cancelled, mut workers) = (0, 0, 0, 0);
    for ((left, right, route), orders) in plans {
        let mut seed = session(blank_package(), 1, true);
        let sheet = seed.host().sheets()[0].id();
        let k = |r, c| CellKey::new(sheet, r, c).unwrap();
        let site = |prefix: &str| k(3, 2 * route[prefix.matches('M').count()]);
        let enter = |at, text: &str| SkinIntent::EnterCell {
            at,
            text: text.into(),
        };
        for (at, text) in [
            (k(1, 1), "11"),
            (k(2, 1), "11"),
            (site(""), "13"),
            (k(1, 8), "=IFERROR(SUM(B1#),0)"),
            (k(2, 8), "=IFERROR(SUM(D1#),0)"),
            // Cut can shorten a direct reference when an endpoint moves inward.
            (k(3, 8), "=SUM(INDIRECT(\"B3:F3\"))"),
            (k(4, 8), "=COUNT(INDIRECT(\"B3:F3\"))"),
        ] {
            send(&mut seed, enter(at, text));
            settle(&mut seed);
        }
        for r in 1..=17 {
            send(&mut seed, enter(k(r, 9), &format!("=H1*{r}+H2+H3+H4")));
            settle(&mut seed);
        }
        for (i, n) in [(1, left), (2, right)] {
            send(
                &mut seed,
                enter(k(1, 2 * i), &format!("=SEQUENCE({n},1,A{i})")),
            );
            settle(&mut seed);
        }
        let bytes = save(&mut seed);
        let mut cells = vec![k(3, 2), k(3, 4), k(3, 6)];
        cells.extend((1..=4).map(|r| k(r, 8)));
        cells.extend((1..=17).map(|r| k(r, 9)));
        let req = ProjectionRequest { cells };
        let check = |book: &mut HostSession, prefix: &str| {
            settle(book);
            let entered = site(prefix);
            let mut want = orders[prefix].clone();
            want.push(want[..3].iter().sum());
            want.push(want[..3].iter().filter(|&&v| v != 0).count() as u32);
            let rest = want[4] + want[5] + want[6];
            let left_sum = want[3];
            want.extend((1..=17).map(|r| r * left_sum + rest));
            let page = project(book.host(), &req).unwrap();
            assert_eq!(page.cells().len(), want.len());
            for (i, (cell, n)) in page.cells().iter().zip(want).enumerate() {
                assert_eq!(cell.at(), req.cells[i]);
                let ok = match cell.value() {
                    ProjectedValue::Empty => i < 3 && n == 0 && cell.at() != entered,
                    ProjectedValue::Literal(v) => {
                        cell.at() == entered && n == 13 && v.as_number() == Some(13.)
                    }
                    ProjectedValue::Calculated { value, .. } => {
                        cell.at() != entered
                            && (i >= 3 || n > 0)
                            && value.as_number() == Some(n.into())
                    }
                    _ => false,
                };
                if !ok {
                    return Err(format!(
                        "{left}, {right}, {route:?} after {prefix}: R{}C{} expected {n} (input: {}), got {:?} (literal: {})",
                        cell.at().row(),
                        cell.at().column(),
                        cell.at() == entered,
                        cell.value().shown(),
                        matches!(cell.value(), ProjectedValue::Literal(_))
                    ));
                }
            }
            Ok(())
        };
        for path in orders.keys().filter(|p| p.len() == 5) {
            let mut book = session(bytes.clone(), 4, true);
            send(&mut book, SkinIntent::Rebuild);
            check(&mut book, "").unwrap();
            book.set_calculation_budget(WorkBudget::evaluations(1));
            for (i, action) in path.bytes().enumerate() {
                let prefix = &path[..=i];
                let op = match action {
                    b'A' => enter(k(1, 1), "29"),
                    b'B' => enter(k(2, 1), "47"),
                    b'M' => SkinIntent::Copy {
                        from: GridArea::cell(site(&path[..i])),
                        to: GridArea::cell(site(prefix)),
                        cut: true,
                    },
                    b'S' => {
                        let mut copy = session(save(&mut book), 1, true);
                        send(&mut copy, SkinIntent::Rebuild);
                        if let Err(problem) = check(&mut copy, prefix) {
                            if lost == 0 {
                                println!("First mismatch: {problem}");
                            }
                            lost += 1;
                        }
                        continue;
                    }
                    _ => unreachable!(),
                };
                send(&mut book, op);
                if book.has_pending_calculation() && path[i + 1..].bytes().any(|a| a != b'S') {
                    book.cancel_calculation();
                    assert_eq!(book.advance_calculation(), HostProgress::Cancelled);
                    cancelled += 1;
                } else {
                    check(&mut book, prefix).unwrap();
                }
            }
            let mut copy = session(save(&mut book), 1, true);
            send(&mut copy, SkinIntent::Rebuild);
            check(&mut copy, path).unwrap();
            book.set_calculation_budget(WorkBudget::UNLIMITED);
            workers += observed(&mut book)
                .iter()
                .filter(|c| c.column() == 9)
                .count();
            check(&mut book, path).unwrap();
            trials += 1;
        }
    }
    println!(
        "{trials} trials, {cancelled} cancellations, {workers} worker readings, {lost} intermediate mismatches"
    );
    assert_eq!(trials, 960);
    assert!(cancelled > 0 && workers > 0);
    assert_eq!(lost, 0, "each saved copy must keep the entered count");
}
