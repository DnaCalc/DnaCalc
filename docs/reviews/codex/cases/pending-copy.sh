#!/usr/bin/env bash
# Use Classic's own clipboard bridge and page helpers in the build directory.
source "$(dirname "$0")/shell-case.sh"
sed "s@^mod page;@#[path = \"$tests/page/mod.rs\"] mod page;@" "$tests/system_clipboard.rs" >"$out/pending_copy.rs"
cat >>"$out/pending_copy.rs" <<'RS'

#[test]
fn review_pending_copy() {
    use calc_skin::{CalculationMode, Change, Interest, IterationChoice, ModelChange,
        Operation, Provenance, SelectionCause, WorkbookPort, query::{Cells, Query}};

    let mut differences = Vec::new();
    for (middle, pairs, iteration) in [
        (29, 1, false), (53, 1, false), (47, 1, false), (47, 2, false),
        (29, 1, true), (53, 1, true), (47, 1, true),
    ] {
        let p = Page::open();
        let held = clipboard(&p);
        let press = |key| {
            assert!(p.press(key, Focus::Stage));
            p.settle();
        };
        if iteration {
            let choice = IterationChoice {
                enabled: true, max_iterations: 100, max_change_bits: 0.001f64.to_bits(),
            };
            dna_kit::changes::submit(p.session, "Iteration",
                vec![Change::Model(ModelChange::Iteration(choice))], || {}).unwrap();
            p.settle();
        }
        enter(&p, 1, 1, "=11");
        enter(&p, 1, 2, &format!("={middle}"));
        enter(&p, 1, 3, if iteration { "=IF(C1=0,47,C1)" } else { "=47" });
        select(&p, (1, 2), (1, 2));
        press("Ctrl+0");
        if !iteration {
            p.port.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
            p.settle();
        }
        select(&p, (1, 1), (1, 3));
        press("Alt+;");
        assert_eq!(selected(&p), [1, 3].map(|c| Area(p.at(1, c), p.at(1, c))));
        press("Ctrl+C");
        let text = held.borrow_mut().take().unwrap();
        assert_eq!(text, "11\t47\r\n");
        let last = 4 + 2 * pairs;
        select(&p, (4, 5), (4, last));
        // Set 35: an ordinary paste across a gap brings numbers. Ask for the formulas
        // explicitly to exercise their carried results on both sides of the repair.
        p.session.command("classic.paste-formulas").unwrap();
        p.settle();

        let read = |row, calculated| {
            let q = Cells { interest: Interest::Area(Area(p.at(row, 5), p.at(row, last))) };
            let cells = Cells::decode(p.port.ask(q.request(), page::BUDGET).unwrap()).unwrap().body.cells;
            (5..=last).map(|col| {
                let cell = cells.iter().find(|x| x.at == p.at(row, col)).unwrap();
                if row == 4 {
                    let second = if iteration { "=IF(F4=0,47,F4)" } else { "=47" };
                    assert_eq!(cell.input, if col % 2 == 1 { "=11" } else { second });
                    if calculated {
                        assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
                    }
                } else {
                    assert!(matches!(cell.shown.provenance, Provenance::Literal));
                }
                cell.shown.value.display().parse::<u32>().unwrap()
            }).collect::<Vec<_>>()
        };
        let before = read(4, iteration);
        if !iteration {
            select(&p, (4, 5), (4, last));
            press("Ctrl+C");
            let copied = held.borrow_mut().take().unwrap();
            assert_eq!(copied, before.iter().map(ToString::to_string).collect::<Vec<_>>().join("\t") + "\r\n");
            select(&p, (8, 5), (8, 5));
            p.session.command("classic.paste-values").unwrap();
            p.settle();
        }
        press("F9");
        let after = read(4, true);
        let expected = [11, 47].repeat(pairs as usize);
        if iteration {
            p.port.run(Operation::CalculateFull).unwrap();
            p.settle();
            assert_eq!(read(4, true), after);
        } else {
            assert_eq!(after, expected);
        }
        let bytes = p.host.with_session(SelectionCause::Open, |book| {
            assert_eq!(book.calc_mode() == calc_host::CalcMode::Automatic, iteration);
            let mut bytes = Vec::new();
            book.save(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        p.session.open("Birds.xlsx".into(), bytes);
        p.settle();
        let saved = read(if iteration { 4 } else { 8 }, false);
        println!("Iteration {iteration}, skipped {middle}: before {before:?}, F9 {after:?}, reopened {saved:?}");
        if before != expected || after != expected || saved != expected {
            differences.push((iteration, middle, pairs, before, saved));
        }
    }
    assert!(differences.is_empty(), "A skipped column supplied a result: {differences:?}");
}
RS
run_case pending_copy review_pending_copy
