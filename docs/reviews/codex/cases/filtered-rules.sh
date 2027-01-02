#!/usr/bin/env bash
# Classic's page, clipboard bridge and workbook service. Run from the repository root.
source "$(dirname "$0")/shell-case.sh"
sed "s@^mod page;@#[path = \"$tests/page/mod.rs\"] mod page;@" "$tests/system_clipboard.rs" >"$out/filtered_rules.rs"
cat >>"$out/filtered_rules.rs" <<'RS'

#[test]
fn review_filtered_rules() {
    use calc_skin::{Change, ConditionalTest, Interest, ModelChange, NewConditionalRule,
        Refusal, ReviewChange, SelectionCause, ValidationAlert, ValidationAllow,
        ValidationRule, WorkbookPort, query::{Cells, Query}};

    let mut differences = Vec::new();
    // No source rule in the note-only case. Neither rule case has a note.
    for limit in [None, Some(50), Some(20)] {
        for method in ["separate", "fill", "paste"] {
            let p = Page::open();
            let held = clipboard(&p);
            let k = |r| p.at(r, 2);
            let change = |op| {
                dna_kit::changes::submit(p.session, "Bird survey", vec![Change::Model(op)], || {}).unwrap();
                p.settle();
            };
            let press = |key| {
                assert!(p.press(key, Focus::Stage));
                p.settle();
            };
            for (i, (site, count)) in [("Site", "Count"), ("Lake", "11"), ("Lake", "13"),
                ("Grove", "29"), ("Lake", "17")].into_iter().enumerate() {
                enter(&p, i as u32 + 1, 1, site);
                enter(&p, i as u32 + 1, 2, count);
            }
            if let Some(max) = limit {
                for (first, last, n) in [(2, 2, max), (3, 5, 30)] {
                    let selected = Area(k(first), k(last));
                    let test = format!("=B{first}<={n}");
                    change(ModelChange::SetValidationRule { selected, rule: Box::new(ValidationRule {
                        allow: ValidationAllow::Custom, first: test.clone(), error_style: ValidationAlert::Stop,
                        ..Default::default()
                    }) });
                    change(ModelChange::AddConditionalRule { sheet: p.sheet, rule: Box::new(NewConditionalRule {
                        areas: vec![selected], test: ConditionalTest::Formula(test),
                        fill_rgb: Some("FFC7CE".into()), look: Default::default(), stop_if_true: false,
                    }) });
                }
            } else {
                change(ModelChange::ReviewCell { at: k(4), change: ReviewChange::NewNote {
                    author: "Lee".into(), text: "Grove count".into(), shown: false,
                } });
            }
            change(ModelChange::ToggleAutoFilter { selected: Area(p.at(1, 1), k(5)) });
            let filter = |clear| change(ModelChange::SetColumnFilter {
                at: p.at(1, 1), values: if clear { vec![] } else { vec!["Lake".into()] }, blank: false, clear,
            });
            filter(false);
            let read = |hidden, expected: [&str; 3]| {
                let query = Cells { interest: Interest::Area(Area(k(3), k(5))) };
                let cells = Cells::decode(p.port.ask(query.request(), page::BUDGET).unwrap()).unwrap().body.cells;
                let cell = |r| cells.iter().find(|c| c.at == k(r)).unwrap();
                assert_eq!([3, 4, 5].map(|r| cell(r).shown.value.display().to_string()), expected);
                let at = k(4).cell().unwrap();
                let status = p.host.read_session(|s| {
                    let geometry = s.host().sheet_geometry(at.sheet()).unwrap();
                    assert_eq!([3, 4, 5].map(|r| geometry.row_hidden(r)), [false, hidden, false]);
                    s.host().validation_status(at)
                }).unwrap();
                let note = cell(4).review.as_ref().map(|n| n.messages[0].text.clone());
                (note, cell(4).conditional_fill, status)
            };
            let before = read(true, ["13", "29", "17"]);
            if limit.is_some() {
                assert_eq!(before, (None, Some([255, 199, 206]), Some(calc_host::ValidationStatus::Valid)));
            } else {
                assert_eq!(before, (Some("Grove count".into()), None, None));
            }
            if method == "fill" {
                select(&p, (2, 2), (5, 2));
                press("Ctrl+d");
            } else {
                let transfer = |r| {
                    select(&p, (2, 2), (2, 2));
                    press("Ctrl+C");
                    let text = held.borrow().clone().unwrap();
                    assert_eq!(text, "11\r\n");
                    select(&p, (r, 2), (r, 2));
                    if method == "paste" {
                        press("Shift+ArrowDown");
                        assert_eq!(selected(&p), [Area(k(3), k(5))]);
                    }
                    paste(&p, &text);
                };
                transfer(3);
                if method == "separate" { transfer(5); }
            }
            let counts = ["11", "29", "11"];
            let after = read(true, counts);
            let steps = if method == "separate" { 2 } else { 1 };
            for _ in 0..steps { press("Ctrl+z"); }
            assert_eq!(read(true, ["13", "29", "17"]), before);
            for _ in 0..steps { press("Ctrl+y"); }
            assert_eq!(read(true, counts), after);
            let file = p.host.with_session(SelectionCause::Open, |s| {
                let mut bytes = vec![];
                s.save_copy(&Default::default(), &mut bytes).unwrap();
                bytes
            });
            p.session.open("Birds.xlsx".into(), file);
            p.settle();
            assert_eq!(read(true, counts), after);
            filter(true);
            assert_eq!(read(false, counts), after);
            let refused = if limit.is_some() {
                enter(&p, 4, 2, "47");
                let refused = match p.session.last_refusal() {
                    Some(Refusal::Validation { .. }) => true,
                    None => false,
                    other => panic!("Unexpected reply: {other:?}"),
                };
                read(false, ["11", if refused { "29" } else { "47" }, "11"]);
                Some(refused)
            } else { None };
            println!("{method} source limit {limit:?}: B4 {before:?} -> {after:?}, refused 47: {refused:?}");
            if before != after || refused == Some(false) { differences.push((method, limit)); }
        }
    }
    assert!(differences.is_empty(), "A skipped row changed: {differences:?}");
}
RS
run_case filtered_rules review_filtered_rules
