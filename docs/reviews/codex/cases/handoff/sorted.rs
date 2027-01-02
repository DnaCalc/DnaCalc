//! Replay the edit orders from SortedPairs.tla. TLC supplies the expected
//! pairs, but the workbook must filter and order its own data.
use super::*;
use std::collections::BTreeMap;

#[test]
fn paired() {
    let dump = std::fs::read_to_string(std::env::var("SORTED_PAIRS").unwrap()).unwrap();
    let mut plans = BTreeMap::new();
    for state in dump.trim().split("\n\n") {
        let field = |name: &str| {
            let prefix = format!("/\\ {name} = ");
            state.lines().find_map(|l| l.strip_prefix(&prefix)).unwrap()
        };
        if field("dirty") != "FALSE" {
            continue;
        }
        let direction = field("direction").parse::<i32>().unwrap();
        let mask = field("mask").parse::<u32>().unwrap();
        let path = field("history").replace(['<', '>', '"', ',', ' '], "");
        let values = field("result").replace(['<', '>'], "");
        let pairs: Vec<u32> = values.split(", ").map(|s| s.parse().unwrap()).collect();
        assert_eq!(pairs.len() % 2, 0);
        let orders = plans.entry((direction, mask)).or_insert_with(BTreeMap::new);
        assert_eq!(orders.entry(path).or_insert_with(|| pairs.clone()), &pairs);
    }
    assert_eq!(plans.len(), 30);
    let (mut trials, mut cancelled, mut workers) = (0, 0, 0);
    for ((direction, mask), orders) in plans {
        let mut seed = session(blank_package(), 1, true);
        let sheet = seed.host().sheets()[0].id();
        let key = |r, c| CellKey::new(sheet, r, c).unwrap();
        let mut entries = Vec::new();
        let mut put = |r, c, text: String| entries.push((GridArea::cell(key(r, c)), text.into()));
        put(1, 5, "1".into());
        for i in 1..=4 {
            put(i, 1, i.to_string());
            put(i, 2, [11, 11, 15, 20][i as usize - 1].to_string());
            put(i, 3, [11, 20, 30, 40][i as usize - 1].to_string());
            put(i, 4, format!("={}>=$E$1", 1 + ((mask >> (i - 1)) & 1)));
        }
        put(1, 6, "=FILTER(A1:B4,D1:D4)".into());
        put(1, 9, "=FILTER(C1:C4,D1:D4)".into());
        put(
            1,
            10,
            format!("=SORTBY(FILTER(A1:B4,D1:D4),FILTER(C1:C4,D1:D4),{direction})"),
        );
        put(1, 13, format!("=SORTBY(F1#,I1#,{direction})"));
        put(1, 16, "=K1+2*K2+3*K3+4*K4".into());
        send(
            &mut seed,
            SkinIntent::EnterEntries {
                entries,
                form: FormulaForm::Dynamic,
                regional: false,
            },
        );
        settle(&mut seed);
        let entries = (1..=33)
            .map(|i| (GridArea::cell(key(i, 17)), format!("=P1+{i}").into()))
            .collect();
        send(
            &mut seed,
            SkinIntent::EnterEntries {
                entries,
                form: FormulaForm::Legacy,
                regional: false,
            },
        );
        settle(&mut seed);
        let mut bytes = Vec::new();
        seed.save_copy(&Default::default(), &mut bytes).unwrap();
        for path in orders.keys().filter(|p| p.len() == 3) {
            let check = |book: &mut HostSession, prefix: &str| {
                settle(book);
                let pairs = &orders[prefix];
                for col in [10, 13] {
                    let cells = (0..8).map(|i| key(1 + i / 2, col + i % 2)).collect();
                    let page = project(book.host(), &ProjectionRequest { cells }).unwrap();
                    assert_eq!(page.cells().len(), 8);
                    for (i, cell) in page.cells().iter().enumerate() {
                        let good = match pairs.get(i) {
                            Some(&n) => {
                                matches!(cell.value(), ProjectedValue::Calculated { value, .. } if value.as_number() == Some(n.into()))
                            }
                            None => {
                                matches!(cell.value(), ProjectedValue::Empty)
                                    && book.host().spill_owner(cell.at()).is_none()
                            }
                        };
                        assert!(
                            good,
                            "{mask} {direction} {path} {prefix} {cell:?} expected {pairs:?}"
                        );
                    }
                }
                let weighted: u32 = pairs
                    .iter()
                    .skip(1)
                    .step_by(2)
                    .zip(1..)
                    .map(|(v, i)| v * i)
                    .sum();
                assert_eq!(calculated(book, key(1, 16)), f64::from(weighted));
                assert_eq!(calculated(book, key(33, 17)), f64::from(weighted + 33));
            };
            let mut b = session(bytes.clone(), 4, true);
            send(&mut b, SkinIntent::Rebuild);
            check(&mut b, "");
            b.set_calculation_budget(WorkBudget::evaluations(1));
            for (i, command) in path.bytes().enumerate() {
                let (at, text) = match command {
                    b'L' => (key(1, 3), "29"),
                    b'R' => (key(2, 2), "47"),
                    b'S' => (key(1, 5), "2"),
                    _ => unreachable!(),
                };
                send(
                    &mut b,
                    SkinIntent::EnterCell {
                        at,
                        text: text.into(),
                    },
                );
                if i < 2 && b.has_pending_calculation() {
                    b.cancel_calculation();
                    assert_eq!(b.advance_calculation(), HostProgress::Cancelled);
                    cancelled += 1;
                }
            }
            check(&mut b, path);
            send(&mut b, SkinIntent::Undo);
            check(&mut b, &path[..2]);
            send(&mut b, SkinIntent::Redo);
            check(&mut b, path);
            let mut saved = Vec::new();
            b.save_copy(&Default::default(), &mut saved).unwrap();
            b.set_calculation_budget(WorkBudget::UNLIMITED);
            workers += observed(&mut b).len();
            check(&mut b, path);
            let mut fresh = session(saved, 1, true);
            send(&mut fresh, SkinIntent::Rebuild);
            check(&mut fresh, path);
            trials += 1;
        }
    }
    println!("{trials} orders, {cancelled} cancellations, {workers} worker evaluations");
    assert_eq!(trials, 180);
    assert!(cancelled > 0 && workers > 0);
}
