//! Replay Boundary.tla across the anchor and the other column of a fixed array.
use super::*;
use calc_host::{
    ArrayFormula, ArrayKind, CellEdit, FormulaText,
    value::{ExcelText, WorksheetErrorCode},
};
use std::collections::BTreeMap;

#[test]
fn grow() {
    let dump = std::fs::read_to_string(std::env::var("BOUNDARY_DUMP").unwrap()).unwrap();
    let mut plans = BTreeMap::new();
    for state in dump.trim().split("\n\n") {
        let field = |name: &str| {
            let prefix = format!("/\\ {name} = ");
            state.lines().find_map(|l| l.strip_prefix(&prefix)).unwrap()
        };
        if field("pending") != "FALSE" {
            continue;
        }
        let start = field("start").parse::<u32>().unwrap();
        let side = field("side").parse::<u32>().unwrap();
        let path = field("path").replace(['<', '>', '"', ',', ' '], "");
        let cells = field("cells")
            .trim_matches(['<', '>'])
            .split(", ")
            .map(|n| n.parse::<u32>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(cells.len(), 6);
        let orders = plans.entry((start, side)).or_insert_with(BTreeMap::new);
        assert_eq!(orders.entry(path).or_insert_with(|| cells.clone()), &cells);
    }
    let save = |book: &mut HostSession| {
        let mut bytes = Vec::new();
        book.save_copy(&Default::default(), &mut bytes).unwrap();
        bytes
    };
    let (mut trials, mut cancelled, mut workers, mut busy) = (0, 0, 0, 0);
    for ((start, side), orders) in plans {
        let mut seed = session(blank_package(), 1, true);
        let sheet = seed.host().sheets()[0].id();
        let k = |r, c| CellKey::new(sheet, r, c).unwrap();
        let column = 3 + side;
        let anchor = if side == 0 { "C1" } else { "D1" };
        let mut entries = Vec::new();
        let mut put = |r, c, text: &str| entries.push((GridArea::cell(k(r, c)), text.into()));
        put(1, 7, &start.to_string());
        put(2, 7, "11");
        put(3, 7, "11");
        put(1, 8, "=SUM(C3:D4)");
        put(2, 8, &format!("=IFERROR(SUM({anchor}#),999)"));
        put(3, 8, "=C3+2*D3+3*C4+4*D4");
        for r in 1..=17 {
            put(r, 9, &format!("=$H$1*{r}+$H$2+$H$3"));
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
        let area = GridArea::new(k(3, 3), k(4, 4)).unwrap();
        send(
            &mut seed,
            SkinIntent::Edit {
                edits: vec![CellEdit::SetArray {
                    array: ArrayFormula::new(area, ArrayKind::Legacy),
                    formula: FormulaText::new(ExcelText::from_interop_assignment("{0,1;2,3}+$G$3"))
                        .unwrap(),
                }],
            },
        );
        settle(&mut seed);
        send(
            &mut seed,
            SkinIntent::EnterCell {
                at: k(1, column),
                text: "=SEQUENCE(G1,1,G2)".into(),
            },
        );
        settle(&mut seed);
        let bytes = save(&mut seed);
        for path in orders.keys().filter(|s| s.len() == 5) {
            let mut book = session(bytes.clone(), 4, true);
            let check = |b: &mut HostSession, prefix: &str| {
                settle(b);
                let mut expect = orders[prefix].clone();
                let blocked = expect[0] == 0;
                let sum = expect[2..].iter().sum::<u32>();
                let spill = if blocked { 999 } else { expect[0] + expect[1] };
                let weight = 10 * expect[2] + 20;
                expect.extend([sum, spill, weight]);
                expect.extend((1..=17).map(|r| sum * r + spill + weight));
                let mut cells = vec![
                    k(1, column),
                    k(2, column),
                    k(3, 3),
                    k(3, 4),
                    k(4, 3),
                    k(4, 4),
                ];
                cells.extend((1..=3).map(|r| k(r, 8)));
                cells.extend((1..=17).map(|r| k(r, 9)));
                let page = project(
                    b.host(),
                    &ProjectionRequest {
                        cells: cells.clone(),
                    },
                )
                .unwrap();
                assert_eq!(page.cells().len(), expect.len());
                for (i, (cell, n)) in page.cells().iter().zip(expect).enumerate() {
                    assert_eq!(cell.at(), cells[i]);
                    let ok = match cell.value() {
                        ProjectedValue::Empty => blocked && i == 1,
                        ProjectedValue::Calculated { value, .. } if blocked && i == 0 => {
                            value.as_error() == Some(WorksheetErrorCode::Spill)
                        }
                        ProjectedValue::Calculated { value, .. } => {
                            n > 0 && value.as_number() == Some(n.into())
                        }
                        _ => false,
                    };
                    assert!(
                        ok,
                        "{anchor} length {start}, {path} after {prefix}: expected {n}, got {cell:?}"
                    );
                }
            };
            send(&mut book, SkinIntent::Rebuild);
            check(&mut book, "");
            book.set_calculation_budget(WorkBudget::evaluations(1));
            for (i, action) in path.bytes().enumerate() {
                let prefix = &path[..=i];
                if action == b'S' {
                    busy += usize::from(book.has_pending_calculation());
                    let mut copy = session(save(&mut book), 1, true);
                    send(&mut copy, SkinIntent::Rebuild);
                    check(&mut copy, prefix);
                    continue;
                }
                let (row, value) = match action {
                    b'T' => (
                        1,
                        if path[..i].contains('T') {
                            start
                        } else {
                            6 - start
                        },
                    ),
                    b'D' => (2, 23),
                    b'F' => (3, 41),
                    _ => unreachable!(),
                };
                send(
                    &mut book,
                    SkinIntent::EnterCell {
                        at: k(row, 7),
                        text: value.to_string(),
                    },
                );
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
            let readers = observed(&mut book)
                .iter()
                .filter(|k| k.column() == 9)
                .count();
            assert!(readers > 0);
            workers += readers;
            check(&mut book, path);
            trials += 1;
        }
    }
    println!(
        "{trials} trials, {cancelled} cancellations, {busy} busy saves, {workers} dependent worker evaluations"
    );
    assert_eq!(trials, 240);
    assert!(busy > 0 && cancelled > 0);
}
