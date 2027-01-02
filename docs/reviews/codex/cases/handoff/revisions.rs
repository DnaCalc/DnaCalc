//! Replay authored histories, not TLC's abstract worker timing. In each
//! history a T or C is a chance to advance or cancel *if still busy*.
use super::*;
use std::collections::BTreeMap;

type Inputs = [u32; 3];
const ROWS: u32 = 33;

fn histories() -> BTreeMap<String, Inputs> {
    let dump = std::fs::read_to_string(std::env::var("REVISION_DUMP").unwrap()).unwrap();
    let mut plans = BTreeMap::new();
    for block in dump.trim().split("\n\n") {
        let field = |name: &str| {
            let prefix = format!("/\\ {name} = <<");
            block
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap()
                .strip_suffix(">>")
                .unwrap()
        };
        let path = field("history").replace(['"', ',', ' '], "");
        let inputs: Inputs = field("book")
            .split(", ")
            .map(|s| s.parse().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        assert_eq!(
            *plans.entry(path).or_insert(inputs),
            inputs,
            "timing changed the authored inputs"
        );
    }
    assert_eq!(plans.len(), 1657);
    assert_eq!(plans.keys().filter(|p| p.len() == 4).count(), 1443);
    plans
}

fn worksheet(input: Inputs, threads: usize) -> HostSession {
    let mut b = session(blank_package(), threads, true);
    let sheet = b.host().sheets()[0].id();
    let entry = |r, c, text: String| {
        (
            GridArea::cell(CellKey::new(sheet, r, c).unwrap()),
            text.into(),
        )
    };
    let mut entries: Vec<_> = (1..=3)
        .map(|r| entry(r, 1, input[r as usize - 1].to_string()))
        .collect();
    for r in 1..=ROWS {
        entries.push(entry(r, 2, format!("=IF($A$3=1,$A$1,$A$2)+{r}")));
        entries.push(entry(r, 3, format!("=2*INDIRECT(\"A\"&$A$3)+{r}")));
    }
    entries.push(entry(1, 4, format!("=SUM(B1:C{ROWS})")));
    entries.push(entry(2, 4, "=D1+3*A1+5*A2+7*A3".into()));
    send(
        &mut b,
        SkinIntent::EnterEntries {
            entries,
            form: FormulaForm::Legacy,
            regional: false,
        },
    );
    settle(&mut b);
    b.take_calculation_events();
    b
}

// Enter each of the eight final sheets from scratch. Check the reference
// run independently: both columns add the row number, not the row index.
fn reference(input: Inputs) -> Vec<(CellKey, u64)> {
    let b = worksheet(input, 1);
    let sheet = b.host().sheets()[0].id();
    let [left, right, site] = input;
    let count = if site == 1 { left } else { right };
    let total = 3 * ROWS * count + ROWS * (ROWS + 1);
    let mut cells = Vec::new();
    let mut add = |r, c, expected| {
        let at = CellKey::new(sheet, r, c).unwrap();
        let bits = calculated(&b, at).to_bits();
        assert_eq!(
            bits,
            f64::from(expected).to_bits(),
            "reference {input:?} {at:?}"
        );
        cells.push((at, bits));
    };
    for r in 1..=ROWS {
        add(r, 2, count + r);
        add(r, 3, 2 * count + r);
    }
    add(1, 4, total);
    add(2, 4, total + 3 * left + 5 * right + 7 * site);
    cells
}

#[test]
fn single_step() {
    replay(1);
}

#[test]
fn desktop_step() {
    replay(64);
}

#[test]
fn worker_pool() {
    replay(usize::MAX);
}

fn replay(budget: usize) {
    let plans = histories();
    let mut answers = BTreeMap::new();
    for &input in plans.values() {
        answers.entry(input).or_insert_with(|| reference(input));
    }
    assert_eq!(answers.len(), 8);
    let mut cells: Vec<_> = answers[&plans[""]].iter().map(|x| x.0).collect();
    let sheet = cells[0].sheet();
    cells.extend((1..=3).map(|r| CellKey::new(sheet, r, 1).unwrap()));
    let request = ProjectionRequest { cells };
    let (mut trials, mut cuts, mut stops, mut steps, mut workers) = (0, 0, 0, 0, 0);
    let mut interrupted = 0;
    let (mut readings, mut stale, mut saved, mut omitted) = (0, 0, 0, 0);
    for path in plans.keys().filter(|p| p.len() == 4) {
        let mut b = worksheet(plans[""], 4);
        b.set_calculation_budget(WorkBudget::evaluations(budget));
        let mut paused = false;
        let check = |b: &HostSession,
                     prefix: &str,
                     complete: bool,
                     readings: &mut usize,
                     stale: &mut usize| {
            let input = plans[prefix];
            let page = project(b.host(), &request).unwrap();
            let (results, literals) = page.cells().split_at(answers[&input].len());
            assert_eq!(literals.len(), 3);
            for (c, want) in literals.iter().zip(input) {
                assert!(
                    matches!(c.value(), ProjectedValue::Literal(n) if n.as_number() == Some(want.into())),
                    "{path} {prefix} {budget} input {c:?} expected {want}"
                );
            }
            for (c, &(at, bits)) in results.iter().zip(&answers[&input]) {
                assert_eq!(c.at(), at);
                match c.value() {
                    ProjectedValue::Stale(_) if !complete => *stale += 1,
                    ProjectedValue::Calculated { value, .. }
                        if value.as_number().map(f64::to_bits) == Some(bits) =>
                    {
                        *readings += 1
                    }
                    other => panic!(
                        "{path} after {prefix} budget {budget} {at:?} expected {} complete={complete}, got {other:?}",
                        f64::from_bits(bits)
                    ),
                }
            }
        };
        for (i, action) in path.bytes().enumerate() {
            let prefix = &path[..=i];
            let input = plans[prefix];
            let busy = b.has_pending_calculation();
            match action {
                b'C' if busy => {
                    // F9 can still be queued after the previous calculation finished.
                    // Only a calculation that started gets a cancellation receipt.
                    let running = b.host().calculation_percent().is_some();
                    b.take_calculation_events();
                    b.cancel_calculation();
                    let receipts = b
                        .take_calculation_events()
                        .into_iter()
                        .filter(|e| matches!(e, CalcEvent::Completed(r) if r.outcome == CompletionOutcome::Cancelled))
                        .count();
                    assert_eq!(receipts, usize::from(running), "{path} {prefix} {budget}");
                    interrupted += receipts;
                    assert!(!b.has_pending_calculation());
                    assert_eq!(b.advance_calculation(), HostProgress::Cancelled);
                    paused = true;
                    stops += 1;
                }
                b'T' if busy => assert!(matches!(
                    b.advance_calculation(),
                    HostProgress::Calculating { .. }
                        | HostProgress::Published(_)
                        | HostProgress::Current
                )),
                b'T' | b'C' => (),
                b'W' => {
                    let mut bytes = vec![];
                    b.save_copy(&Default::default(), &mut bytes).unwrap();
                    let mut copy = session(bytes, 1, false);
                    let tab = copy.host().loaded().sheet(sheet).unwrap();
                    for &(key, bits) in &answers[&input] {
                        let formula = tab.formula(key.row(), key.column()).unwrap();
                        if let Some(v) = formula.cache() {
                            assert_eq!(
                                v.value().to_value().as_number().map(f64::to_bits),
                                Some(bits),
                                "{path} save {prefix} {budget} {key:?}"
                            );
                            saved += 1;
                        } else {
                            omitted += 1;
                        }
                    }
                    send(&mut copy, SkinIntent::Rebuild);
                    settle(&mut copy);
                    check(&copy, prefix, true, &mut readings, &mut stale);
                }
                _ => {
                    let intent = match action {
                        b'U' => SkinIntent::Undo,
                        b'D' => SkinIntent::Redo,
                        b'F' => SkinIntent::Recalculate,
                        _ => {
                            let r = b"LRS".iter().position(|&c| c == action).unwrap();
                            SkinIntent::EnterCell {
                                at: CellKey::new(sheet, r as u32 + 1, 1).unwrap(),
                                text: input[r].to_string(),
                            }
                        }
                    };
                    cuts += usize::from(busy && action != b'F');
                    send(&mut b, intent);
                    paused = false;
                }
            }
            check(
                &b,
                prefix,
                !paused && !b.has_unfinished_calculation(),
                &mut readings,
                &mut stale,
            );
        }
        if paused {
            send(&mut b, SkinIntent::Recalculate);
        }
        steps = steps.max(settle(&mut b));
        // Check before forcing another calculation, which could mask a missed update.
        check(&b, path, true, &mut readings, &mut stale);
        let pool = observed(&mut b);
        assert_eq!(!pool.is_empty(), budget == usize::MAX, "{path} {budget}");
        workers += pool.len();
        check(&b, path, true, &mut readings, &mut stale);
        trials += 1;
    }
    assert_eq!(trials, 1443);
    if budget != usize::MAX {
        assert!(
            cuts > 0 && interrupted > 0 && omitted > 0,
            "no interruptions for {budget}"
        );
    } else {
        assert!(saved > 0, "no stored results on completed runs");
    }
    assert_eq!(saved + omitted, 558 * (2 * ROWS + 2));
    println!(
        "budget {budget}: {trials} trials, {readings} calculated, {stale} stale, {saved} saved, {omitted} omitted, {cuts} edits with work pending, {stops} cancel commands, {interrupted} active calculations interrupted, {steps} max advances, {workers} worker entries"
    );
}
