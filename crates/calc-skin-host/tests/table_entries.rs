//! What the reviewer of docs/reviews/codex found wrong through the workbook port: a row that an App's form adds to a
//! table (entry-relative.md, entry-formula.md), a heading pasted with a formula (paste-header.md), a view bound to a
//! whole column (whole-binding.md), which way a result goes (feedback-direction.md, undefined-response.md), a clock
//! that moves (moved-clock.md) and a link to a range that loses a row for a while (undo-linked-total.md).

use calc_host::{HostSession, MemorySource, ValidationStatus, blank_package, value::CellKey};
use calc_skin::{
    grid::{Area, Key, Sheet},
    *,
};
use calc_skin_host::SkinHost;
use std::sync::Arc;

const BUDGET: Budget = Budget {
    cells: 1024,
    nodes: 1024,
    edges: 1024,
    bytes: 1 << 20,
    millis: 10000,
};

fn blank() -> (SkinHost, Sheet) {
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &Default::default(),
        Default::default(),
    )
    .unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    (SkinHost::new(session), sheet)
}

fn edits(host: &SkinHost, port: &impl WorkbookPort) -> impl FnMut(Vec<Change>) -> Result<(), Refusal> {
    let mut seq = 0;
    move |changes| {
        seq += 1;
        let stamp = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        let result = port.commit(Batch {
            id: seq.to_string(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: vec![],
            selection_seq: None,
            label: None,
            changes,
        });
        while host.advance() {}
        result.map(|_| ())
    }
}

fn accepted(limits: [&str; 2], maximum: &str, text: &str, together: bool) -> bool {
    let (host, sheet) = blank();
    let port = host.connect(
        Origin::User {
            view: ViewId("app".into()),
        },
        WritePolicy::Commit,
    );
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let enter = |r, c, text: &str| {
        Change::Model(ModelChange::Enter {
            at: at(r, c),
            text: text.into(),
            over: true,
        })
    };
    let mut commit = edits(&host, &port);
    commit(vec![
        enter(1, 1, "Qty"),
        enter(2, 1, "1"),
        enter(2, 3, limits[0]),
        enter(3, 3, limits[1]),
    ])
    .unwrap();
    commit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(at(1, 1), at(2, 1)),
        headers: true,
        style: None,
        name: None,
    })])
    .unwrap();
    commit(vec![Change::Model(ModelChange::SetValidationRule {
        selected: Area(at(2, 1), at(2, 1)),
        rule: Box::new(ValidationRule {
            allow: ValidationAllow::WholeNumber,
            first: "1".into(),
            second: maximum.into(),
            error_style: ValidationAlert::Stop,
            ..Default::default()
        }),
    })])
    .unwrap();

    let grow = Change::Model(ModelChange::ChangeTable {
        at: at(2, 1),
        change: TableEdit::Resize(Area(at(1, 1), at(3, 1))),
    });
    let entry = enter(3, 1, text);
    let result = if together {
        commit(vec![grow, entry])
    } else {
        commit(vec![grow]).unwrap();
        commit(vec![entry])
    };
    let accepted = match result {
        Ok(()) => true,
        Err(Refusal::Validation {
            target: SourceRef::Cells { areas, .. },
            ..
        }) if areas == [Area(at(3, 1), at(3, 1))] => false,
        other => panic!("unexpected result: {other:?}"),
    };
    host.read_session(|book| {
        let h = book.host();
        let key = CellKey::new(h.sheets()[0].id(), 3, 1).unwrap();
        let end = h.model().definitions().tables()[0].area.last().row();
        let audit = h.validation_status(key);
        assert_eq!(end, if together && !accepted { 2 } else { 3 });
        assert_eq!(h.model().cell(key).is_some(), accepted);
        if !together && accepted {
            assert_eq!(audit, Some(ValidationStatus::Valid));
        }
    }).unwrap();
    accepted
}

/// Native-only: it runs whole sessions through the port.
#[test]
fn a_new_row_is_judged_by_the_limit_beside_it() {
    let compare =
        |limits, max, entry| [false, true].map(|together| accepted(limits, max, entry, together));
    assert_eq!(compare(["9", "3"], "=$C$2", "7"), [true, true]);
    assert_eq!(compare(["9", "3"], "=C2", "3"), [true, true]);
    let lower = compare(["9", "3"], "=C2", "7");
    let higher = compare(["3", "9"], "=C2", "7");
    assert_eq!([lower, higher], [[false, false], [true, true]]);
}

/// Native-only: it runs whole sessions through the port.
#[test]
fn a_formula_in_a_new_row_meets_its_rule() {
    let compare = |entry| [false, true].map(|together| accepted(["9", "3"], "3", entry, together));
    assert_eq!(compare("7"), [false, false]);
    assert_eq!(compare("=2+1"), [true, true]);
    assert_eq!(compare("=6+1"), [false, false]);
}

/// A stock of 30 in A1 limits the order in B1 to ten times as much. What `entries` come to in one batch: the two cells.
fn ordered(entries: &[(u32, &str)], pasted: bool) -> Result<[String; 2], ()> {
    let (host, sheet) = blank();
    let port = host.connect(Origin::User { view: ViewId("app".into()) }, WritePolicy::Commit);
    let at = |column| Key(sheet.0, sheet.1, 1, column);
    let enter = |&(column, text): &(u32, &str)| {
        Change::Model(match pasted {
            true => ModelChange::PasteText { at: at(column), text: text.into() },
            false => ModelChange::Enter { at: at(column), text: text.into(), over: true },
        })
    };
    let mut commit = edits(&host, &port);
    commit(vec![enter(&(1, "30")), enter(&(2, "200"))]).unwrap();
    commit(vec![Change::Model(ModelChange::SetValidationRule {
        selected: Area(at(2), at(2)),
        rule: Box::new(ValidationRule { allow: ValidationAllow::WholeNumber, first: "1".into(), second: "=$A$1*10".into(), ..Default::default() }),
    })])
    .unwrap();
    let result = commit(entries.iter().map(enter).collect());
    let cells = host.read_session(|book| {
        let model = book.host().model();
        [1, 2].map(|column| match model.cell(CellKey::new(book.host().sheets()[0].id(), 1, column).unwrap()) {
            Some(calc_host::CellInput::Number(number)) => number.get().to_string(),
            other => format!("{other:?}"),
        })
    }).unwrap();
    match result {
        Ok(()) => Ok(cells),
        Err(Refusal::Validation { .. }) => {
            assert_eq!(cells, ["30", "200"], "a refused batch enters nothing");
            Err(())
        }
        other => panic!("unexpected result: {other:?}"),
    }
}

/// Native-only: it runs whole sessions through the port.
#[test]
fn entries_of_one_batch_are_judged_together() {
    let two = |a, b| Ok([a, b].map(str::to_owned));
    for turned in [false, true] {
        let both = |stock, order| {
            let mut entries = [(1, stock), (2, order)];
            if turned {
                entries.reverse();
            }
            ordered(&entries, false)
        };
        assert_eq!(both("20", "275"), Err(()), "within the old limit, over the new one");
        assert_eq!(both("40", "350"), two("40", "350"), "over the old limit, within the new one");
    }
    assert_eq!(ordered(&[(2, "350")], false), Err(()));
    // No paste is judged, one of plain text either.
    assert_eq!(ordered(&[(2, "350")], true), two("30", "350"));
}

/// The old formula has the old heading as a word of its own, or reads the column by it. A formula elsewhere that reads
/// the column only follows, and keeps the value it had.
/// Native-only: it runs whole sessions through the port.
#[test]
fn a_formula_pasted_under_a_heading_that_the_old_one_names_gets_its_own_value() {
    use calc_skin::query::Query;
    for (heading, new, old) in [
        ("Price", "Amount", "=SUBTOTAL(9,C2:D2)"),
        ("Total", "Amount", "=SUBTOTAL(9,C2:D2)"),
        ("11", "Amount", "=11+6"),
        ("11", "61", "=11+6"),
        ("Price", "Amount", "=17+0*LEN(\"price\")"),
        ("Price", "Amount", "=17+0*ROWS([Price])"),
        ("Bob's", "Amount", "=17+0*ROWS([Bob''s])"),
    ] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let (a1, a2, other) = (at(1, 1), at(2, 1), at(1, 6));
        let enter = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
        let paste = |at, text: &str| Change::Model(ModelChange::PasteText { at, text: text.into() });
        let run = |op| {
            port.run(op).unwrap();
            while host.advance() {}
        };
        let read = |at| {
            let query = query::Cells { interest: Interest::Area(Area(at, at)) };
            let answer = query::Cells::decode(port.ask(query.request(), BUDGET).unwrap()).unwrap();
            let cell = &answer.body.cells[0];
            let RawValue::Number { bits } = cell.shown.value else { panic!("{cell:?}") };
            (cell.input.clone(), f64::from_bits(bits))
        };
        commit(vec![enter(a1, heading), enter(at(2, 3), "11"), enter(at(2, 4), "6")]).unwrap();
        commit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(a1, a2), headers: true, style: None, name: None,
        })]).unwrap();
        commit(vec![enter(a2, old)]).unwrap();
        let reader = |name: &str| format!("=ROWS(Table1[{}])+H1", name.replace('\'', "''"));
        commit(vec![enter(other, &reader(heading))]).unwrap();
        run(Operation::SetCalculation(CalculationMode::Manual));
        commit(vec![enter(at(1, 8), "5")]).unwrap();
        assert_eq!((read(a2).1, read(other).1), (17., 1.), "{heading} {old}");

        commit(vec![paste(a1, new), paste(a2, "=61+6")]).unwrap();
        let pasted = read(a2);
        assert_eq!(read(other), (reader(new), 1.), "{heading} {old}: a new heading calculates nothing");
        run(Operation::Undo);
        assert_eq!((read(a2), read(other)), ((old.to_owned(), 17.), (reader(heading), 1.)), "{heading} {old}");
        run(Operation::Redo);
        assert_eq!((pasted, read(a2)), (("=61+6".to_owned(), 67.), ("=61+6".to_owned(), 67.)), "{heading} {old}");
        assert_eq!(read(other), (reader(new), 1.), "{heading} {old}");
    }
}

/// Native-only: it runs whole sessions through the port.
#[test]
fn a_formula_pasted_under_a_new_heading_gets_its_own_value() {
    use calc_skin::query::Query;
    for (manual, together, header, old) in [
        (false, true, "Amount", "=11+6"),
        (true, true, "Price", "=11+6"),
        (true, true, "Amount", "17"),
        (true, false, "Amount", "=11+6"),
        (true, true, "Amount", "=11+6"),
    ] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let (a1, a2, d1) = (at(1, 1), at(2, 1), at(1, 4));
        let enter = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
        let paste = |at, text: &str| Change::Model(ModelChange::PasteText { at, text: text.into() });
        let run = |op| {
            port.run(op).unwrap();
            while host.advance() {}
        };
        let read = |at, input: &str| {
            let query = query::Cells { interest: Interest::Area(Area(at, at)) };
            let answer = query::Cells::decode(port.ask(query.request(), BUDGET).unwrap()).unwrap();
            let cell = &answer.body.cells[0];
            assert_eq!(cell.input, input);
            let RawValue::Number { bits } = cell.shown.value else { panic!("{cell:?}") };
            bits
        };
        commit(vec![enter(a1, "Price"), enter(a2, old)]).unwrap();
        commit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(a1, a2), headers: true, style: None, name: None,
        })]).unwrap();
        if manual {
            run(Operation::SetCalculation(CalculationMode::Manual));
        }
        assert_eq!(read(a2, old), 17f64.to_bits());
        if together {
            commit(vec![paste(a1, header), paste(a2, "=61+6")]).unwrap();
        } else {
            commit(vec![paste(a1, header)]).unwrap();
            commit(vec![paste(a2, "=61+6")]).unwrap();
        }
        let pasted = read(a2, "=61+6");
        run(Operation::Undo);
        assert_eq!(read(a2, old), 17f64.to_bits());
        run(Operation::Redo);
        let redone = read(a2, "=61+6");
        commit(vec![enter(d1, "=A2+1")]).unwrap();
        let reader = read(d1, "=A2+1");
        run(Operation::CalculateFull);
        assert_eq!(read(a2, "=61+6"), 67f64.to_bits());
        assert_eq!(read(d1, "=A2+1"), 68f64.to_bits());
        assert_eq!([pasted, redone, reader], [67f64.to_bits(), 67f64.to_bits(), 68f64.to_bits()], "{manual} {together} {header} {old}");
    }
}

#[test]
fn a_view_bound_to_a_whole_column_follows_an_inserted_one() {
    use calc_skin::query::Query;
    use std::num::NonZeroU128;

    let anchor = AnchorId(NonZeroU128::new(1).unwrap());
    let connect = |host: &SkinHost| host.connect(Origin::User { view: ViewId("app".into()) }, WritePolicy::Commit);
    let read = |host: &SkinHost| {
        let port = connect(host);
        let part = query::ViewPartOf::decode(port.ask(query::ViewPartOf.request(), BUDGET).unwrap()).unwrap();
        let rows = &part.body.documents[0].body["root"]["bind"]["rows"];
        assert_eq!(rows["anchor"], anchor.to_string());
        let address = rows["address"].as_str().unwrap();
        let resolve = |address: &str| {
            let query = query::ResolveBound { bound: Bound { anchor, address: address.into() } };
            port.ask(query.request(), BUDGET).is_ok()
        };
        (address.to_owned(), resolve(address), resolve("Sheet1!C:C"))
    };
    for original in ["Sheet1!B1:B1048576", "Sheet1!B:B"] {
        let (host, sheet) = blank();
        let port = connect(&host);
        let mut commit = edits(&host, &port);
        let at = |col| Key(sheet.0, sheet.1, 1, col);
        commit(vec![Change::Model(ModelChange::Enter { at: at(2), text: "7".into(), over: false })]).unwrap();
        let resolve = query::Resolve { address: original.into() };
        let source = query::Resolve::decode(port.ask(resolve.request(), BUDGET).unwrap()).unwrap().body;
        let mut doc = PresentationChange::CreateDoc {
            doc: DocId(NonZeroU128::new(9).unwrap()), expect_view_rev: None,
            view: ViewId("forms".into()), sheet: None, schema: 1, body: Default::default(),
        };
        if let PresentationChange::CreateDoc { body, .. } = &mut doc {
            body["root"]["bind"]["rows"]["anchor"] = anchor.to_string().into();
            body["root"]["bind"]["rows"]["address"] = original.into();
        }
        commit(vec![
            Change::Presentation(PresentationChange::Bind { anchor, source }),
            Change::Presentation(doc),
        ]).unwrap();
        let before = read(&host);
        assert_eq!(before, (original.into(), true, false));
        commit(vec![Change::Model(ModelChange::InsertCells {
            selected: Area(at(1), at(1)), shift: InsertShift::EntireColumn,
        })]).unwrap();
        let after = read(&host);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), before);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), after);
        let saved = host.with_session(SelectionCause::Open, |session| {
            let mut bytes = Vec::new();
            session.save(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        let reopened = SkinHost::new(HostSession::open(
            Arc::new(MemorySource::new(saved)), &Default::default(), Default::default(),
        ).unwrap());
        let again = read(&reopened);
        assert!(after.2 && again.2, "the anchor must move to column C");
        assert!(after.1 && again.1, "the document must still resolve to that anchor");
    }
}

#[test]
fn a_response_does_not_take_the_fallback_for_a_function_that_cannot_be_tried() {
    use calc_skin::{Response::*, query::Query};

    let (host, sheet) = blank();
    let port = host.connect(Origin::User { view: ViewId("map".into()) }, WritePolicy::Commit);
    let mut commit = edits(&host, &port);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let enter = |row, text: &str| Change::Model(ModelChange::Enter {
        at: at(row), text: text.into(), over: true,
    });
    commit(vec![
        enter(1, "2"),
        enter(2, "=IFERROR(2*A1,-A1)"),
        enter(3, "=IFERROR(DNACALC.UNCERTAIN(\"Price\",1,2,3,0)*A1,-A1)"),
    ]).unwrap();
    let check = |expected: f64| {
        let q = query::Cells { interest: Interest::Area(Area(at(2), at(3))) };
        let cells = query::Cells::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
        assert_eq!(cells.len(), 2);
        for cell in cells {
            assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
            assert_eq!(cell.shown.value, RawValue::Number { bits: expected.to_bits() });
        }
    };
    check(4.0);
    let ask = query::ResponsesOf { of: vec![(at(2), at(1)), (at(3), at(1))] };
    let answers = query::ResponsesOf::decode(port.ask(ask.request(), BUDGET).unwrap()).unwrap().body;
    for (input, product) in [("1.9998", 3.9996), ("2.0002", 4.0004)] {
        commit(vec![enter(1, input)]).unwrap();
        check(product);
    }
    assert_eq!(answers[0], Rises);
    assert!(matches!(answers[1], Rises | Unknown), "if the function cannot be tried, say Unknown");
}

#[test]
fn a_moved_clock_goes_on() {
    use calc_skin::query::Query;

    for insert in [2, 1] {
        let (host, sheet) = blank();
        host.enable_model_clock();
        let port = host.connect(Origin::User { view: ViewId("map".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let at = |col| Key(sheet.0, sheet.1, 1, col);
        let enter = |col, text: &str| Change::Model(ModelChange::Enter {
            at: at(col), text: text.into(), over: true,
        });
        let read = |col| {
            let q = query::Cells { interest: Interest::Area(Area(at(col), at(col))) };
            let answer = query::Cells::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap();
            let cell = &answer.body.cells[0];
            assert!(matches!(cell.shown.provenance, Provenance::Calculated { .. }));
            (cell.input.clone(), cell.shown.value.clone())
        };
        let number = |n: f64| RawValue::Number { bits: n.to_bits() };
        let formula = r#"=RTD("DnaCalc.Clock",,"plant","tick",2,FALSE,B1,0)"#;
        commit(vec![enter(2, "0"), enter(1, formula), enter(3, "=A1+10")]).unwrap();
        assert_eq!(read(1).1, number(0.0));
        commit(vec![enter(2, "1")]).unwrap();
        assert_eq!(read(1).1, number(1.0));
        commit(vec![Change::Model(ModelChange::InsertCells {
            selected: Area(at(insert), at(insert)), shift: InsertShift::EntireColumn,
        })]).unwrap();
        let clock = if insert == 1 { 2 } else { 1 };
        assert_eq!(read(clock), (formula.replace("B1", "C1"), number(1.0)));
        assert_eq!(read(4).1, number(11.0));
        commit(vec![enter(3, "2")]).unwrap();
        let result = [read(clock).1, read(4).1];
        assert_eq!(result, [number(2.0), number(12.0)]);
    }
}

#[test]
fn an_error_neither_rises_nor_falls() {
    use calc_skin::{Response::*, query::Query};

    let (host, sheet) = blank();
    let port = host.connect(Origin::User { view: ViewId("map".into()) }, WritePolicy::Commit);
    let mut commit = edits(&host, &port);
    let at = |row| Key(sheet.0, sheet.1, row, 1);
    let enter = |row, text: &str| Change::Model(ModelChange::Enter {
        at: at(row), text: text.into(), over: true,
    });
    commit(vec![enter(1, "1"), enter(2, "=1/A1"), enter(3, "=A1*2")]).unwrap();
    let number = |n: f64| RawValue::Number { bits: n.to_bits() };
    let check = |reciprocal, double| {
        let read = query::Cells { interest: Interest::Area(Area(at(2), at(3))) };
        let cells = query::Cells::decode(port.ask(read.request(), BUDGET).unwrap()).unwrap().body.cells;
        assert_eq!(cells.len(), 2);
        assert!(cells.iter().all(|c| matches!(c.shown.provenance, Provenance::Calculated { .. })));
        assert_eq!(cells[0].shown.value, reciprocal);
        assert_eq!(cells[1].shown.value, double);
        let ask = query::ResponsesOf { of: vec![(at(2), at(1)), (at(3), at(1))] };
        let answers = query::ResponsesOf::decode(port.ask(ask.request(), BUDGET).unwrap()).unwrap().body;
        answers
    };
    assert_eq!(check(number(1.0), number(2.0)), [Falls, Rises]);
    commit(vec![enter(1, "0")]).unwrap();
    let zero = check(RawValue::Error("#DIV/0!".into()), number(0.0));
    commit(vec![enter(1, "-1")]).unwrap();
    assert_eq!(check(number(-1.0), number(-2.0)), [Falls, Rises]);
    assert_eq!(zero, [Unknown, Rises]);
}

#[test]
fn a_link_gets_its_whole_range_back_when_the_other_workbook_undoes_a_deletion() {
    use calc_host::portability::{HostKind, HostProfile};
    use calc_host::{Axis, AxisChange, AxisEdit, ProjectedValue, ProjectionRequest, SkinIntent, automation::HostRuntime};
    use calc_skin_host::WireSession;
    use std::{cell::RefCell, rc::Rc, time::Duration};

    let mut results = Vec::new();
    for (row, refresh) in [(3, true), (4, false), (4, true), (2, true)] {
        let runtime = HostRuntime::new();
        let [source, summary] = ["sales.xlsx", "summary.xlsx"].map(|name| {
            let bytes = Arc::new(MemorySource::new(blank_package()));
            let session = HostSession::open_named(bytes, &Default::default(), Default::default(), name).unwrap();
            let id = runtime.adopt(Rc::new(RefCell::new(session)));
            let host = SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap();
            let window = WireSession::from_host(host);
            window.welcome().unwrap();
            window
        });
        let settle = |window: &WireSession| {
            for _ in 0..100 {
                if window.tick(Duration::ZERO, 64).is_empty() && !window.host().has_pending_calculation() && !window.has_pending_frame() {
                    return;
                }
            }
            panic!("window did not settle");
        };
        let run = |window: &WireSession, intent| {
            assert!(window.host().with_session(SelectionCause::Open, |s| s.dispatch(intent).accepted()));
            settle(window);
        };
        let cell = |window: &WireSession, row| {
            window.host().with_session(SelectionCause::Open, |s| CellKey::new(s.host().sheets()[0].id(), row, 1).unwrap())
        };
        for (r, text) in [(2, "7"), (3, "13"), (4, "31")] {
            run(&source, SkinIntent::EnterCell { at: cell(&source, r), text: text.into() });
        }
        let at = cell(&summary, 1);
        let original = "=SUM([sales.xlsx]Sheet1!A2:A4)";
        run(&summary, SkinIntent::EnterCell { at, text: original.into() });
        let read = || {
            settle(&summary);
            summary.host().with_session(SelectionCause::Open, |s| {
                let p = calc_host::project(s.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
                let value = p.cells()[0].value();
                assert!(matches!(value, ProjectedValue::Calculated { .. }));
                let number = value.shown().unwrap().as_number().unwrap();
                (calc_host::shown_formula(s.host().model(), at).unwrap(), number.to_bits())
            })
        };
        let before = read();
        assert_eq!(before, (original.into(), 51f64.to_bits()));
        let delete = AxisEdit::new(cell(&source, 1).sheet(), Axis::Rows, AxisChange::Delete, row, 1).unwrap();
        run(&source, SkinIntent::EditAxis(delete));
        if refresh {
            assert_eq!(read().1, [44f64, 38., 20.][(row - 2) as usize].to_bits());
        }
        run(&source, SkinIntent::Undo);
        let after = read();
        run(&summary, SkinIntent::Recalculate);
        assert_eq!(read(), after);
        let mut file = Vec::new();
        summary.host().with_session(SelectionCause::Open, |s| s.save(&Default::default(), &mut file).unwrap());
        let saved = HostSession::open(Arc::new(MemorySource::new(file)), &Default::default(), Default::default()).unwrap();
        let first = CellKey::new(saved.host().sheets()[0].id(), 1, 1).unwrap();
        let formula = calc_host::shown_formula(saved.host().model(), first).unwrap();
        results.push((after == before, formula == original));
    }
    assert_eq!(results, [(true, true); 4]);
}

type Commit<'a> = Box<dyn FnMut(Vec<Change>) -> Result<(), Refusal> + 'a>;

/// What a form gives a new row under a table that ends in row `last`.
fn new_row(sheet: Sheet, table: Area, entries: &[(u32, &str)]) -> Vec<Change> {
    let row = table.1.2 + 1;
    let grown = Area(table.0, Key(sheet.0, sheet.1, row, table.1.3));
    let mut changes = vec![Change::Model(ModelChange::ChangeTable { at: table.0, change: TableEdit::Resize(grown) })];
    changes.extend(entries.iter().map(|(column, text)| Change::Model(ModelChange::Enter {
        at: Key(sheet.0, sheet.1, row, *column), text: (*text).into(), over: true,
    })));
    changes
}

/// A row that a form adds goes on as the rows above it do, also where the table itself records nothing: the formula that a
/// column repeats, the number format, and a rule that covers only the last cell of the column. The next row does so too
/// (docs/reviews/codex: uncharged-sale.md, merged-lots.md, rebate.md, closed-school.md).
#[test]
fn a_new_row_goes_on_as_the_rows_above_it() {
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &Default::default(),
        calc_host::HostOptions { locale: calc_host::FormatProfile::for_culture("en-US"), ..Default::default() },
    ).unwrap();
    let sheet = Sheet::of(session.host().sheets()[0].id());
    let host = SkinHost::new(session);
    let port = host.connect(Origin::User { view: ViewId("app".into()) }, WritePolicy::Commit);
    let mut commit: Commit = Box::new(edits(&host, &port));
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let enter = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    commit(vec![
        enter(1, 1, "Lot"), enter(1, 2, "Rate"), enter(1, 3, "Doubled"), enter(1, 4, "Open"),
        enter(2, 1, "'0041"), enter(2, 2, "0.05"), enter(2, 3, "=B2*2"), enter(2, 4, "Yes"),
        enter(3, 1, "'0042"), enter(3, 2, "0.07"), enter(3, 3, "=B3*2"), enter(3, 4, "No"),
    ]).unwrap();
    let format = |column, code: &str| Change::Model(ModelChange::FormatCells {
        areas: vec![Area(at(2, column), at(3, column))],
        format: Box::new(CellFormatting { number_format: Some(code.into()), ..Default::default() }),
    });
    commit(vec![format(1, "@")]).unwrap();
    commit(vec![format(2, "0%")]).unwrap();
    for row in [2, 3] {
        commit(vec![Change::Model(ModelChange::SetValidationRule {
            selected: Area(at(row, 4), at(row, 4)),
            rule: Box::new(ValidationRule {
                allow: ValidationAllow::List,
                first: if row == 2 { "Yes" } else { "Yes,No" }.into(),
                ..Default::default()
            }),
        })]).unwrap();
    }
    commit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(at(1, 1), at(3, 4)), headers: true, style: None, name: None,
    })]).unwrap();
    for last in [3, 4] {
        let table = Area(at(1, 1), at(last, 4));
        assert!(matches!(commit(new_row(sheet, table, &[(1, "0043"), (2, "5"), (4, "Maybe")])), Err(Refusal::Validation { .. })));
        commit(new_row(sheet, table, &[(1, "0043"), (2, "5"), (4, "No")])).unwrap();
        host.read_session(|book| {
            let host = book.host();
            let key = |column| CellKey::new(host.sheets()[0].id(), last + 1, column).unwrap();
            let held = |column| calc_host::search::entry_text(host.model().cell(key(column)));
            assert_eq!([held(1), held(2), held(3)], ["'0043".to_owned(), "0.05".into(), format!("=B{}*2", last + 1)]);
            assert_eq!([host.number_format(key(1)), host.number_format(key(2))], [Some("@"), Some("0%")]);
        }).unwrap();
    }
}

/// Reset gives an input its opening entry with what decides how the next entry is read: the apostrophe of a text and the
/// number format. An input that calculates by now stays, and the others are reset. After a sort Reset refuses, because the
/// cell has another row (docs/reviews/codex: depot-reset.md, reset-deposit.md, patron-credit.md).
#[test]
fn reset_restores_what_the_inputs_were_and_no_other_row() {
    use calc_skin::query::Query;
    use std::num::NonZeroU128;
    let (host, sheet) = blank();
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let enter = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    {
        let port = host.connect(Origin::User { view: ViewId("app".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        commit(vec![
            enter(1, 1, "Pass"), enter(1, 2, "Price"), enter(2, 1, "Student"), enter(2, 2, "45"), enter(3, 1, "Patron"), enter(3, 2, "775"),
            enter(1, 4, "'007"), enter(2, 4, "8"), enter(3, 4, "0.1"),
        ]).unwrap();
        commit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(at(1, 1), at(3, 2)), headers: true, style: None, name: None,
        })]).unwrap();
    }
    let saved = host.with_session(SelectionCause::Open, |session| {
        let mut bytes = Vec::new();
        session.save(&Default::default(), &mut bytes).unwrap();
        bytes
    });
    let host = SkinHost::new(HostSession::open(Arc::new(MemorySource::new(saved)), &Default::default(), Default::default()).unwrap());
    let sheet = host.read_session(|book| Sheet::of(book.host().sheets()[0].id())).unwrap();
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let enter = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    let port = host.connect(Origin::User { view: ViewId("app".into()) }, WritePolicy::Commit);
    let mut commit = edits(&host, &port);
    let mut bind = |number: u128, address: &str| {
        let anchor = AnchorId(NonZeroU128::new(number).unwrap());
        let source = query::Resolve::decode(port.ask(query::Resolve { address: address.into() }.request(), BUDGET).unwrap()).unwrap().body;
        commit(vec![Change::Presentation(PresentationChange::Bind { anchor, source })]).unwrap();
        Bound { anchor, address: address.into() }
    };
    let inputs = [bind(1, "Sheet1!D1"), bind(2, "Sheet1!D2"), bind(3, "Sheet1!D3")];
    let price = bind(4, "Sheet1!B2");
    let reset = |inputs: &[Bound]| vec![Change::Model(ModelChange::ResetInputs { inputs: inputs.to_vec() })];
    commit(vec![Change::Model(ModelChange::FormatCells {
        areas: vec![Area(at(2, 4), at(2, 4))],
        format: Box::new(CellFormatting { number_format: Some("0%".into()), ..Default::default() }),
    })]).unwrap();
    commit(vec![enter(1, 4, "7"), enter(2, 4, "0.1")]).unwrap();
    commit(vec![enter(3, 4, "=1/8")]).unwrap();
    commit(reset(&inputs)).unwrap();
    host.read_session(|book| {
        let host = book.host();
        let key = |row| CellKey::new(host.sheets()[0].id(), row, 4).unwrap();
        let held = |row| calc_host::search::entry_text(host.model().cell(key(row)));
        assert_eq!([held(1), held(2), held(3)], ["'007", "8", "=1/8"]);
        assert!(host.quote_prefix(key(1)));
        assert_eq!(host.number_format(key(2)), Some("General"));
    }).unwrap();
    commit(vec![enter(2, 1, "Patron"), enter(2, 2, "775"), enter(3, 1, "Student"), enter(3, 2, "45")]).unwrap();
    let refused = commit(reset(&[price])).unwrap_err();
    assert!(format!("{refused:?}").contains("another row"), "{refused:?}");
}

/// A table that becomes a range leaves the form without a table, also when another table takes its name, and Undo brings it
/// back (docs/reviews/codex, deposit-refund.md). A formula that the table keeps for its new rows follows the cells it reads
/// when they are cut and pasted elsewhere (free-january.md).
#[test]
fn a_form_keeps_its_own_table_and_a_new_row_reads_where_cells_went() {
    use calc_skin::query::Query;
    use std::num::NonZeroU128;
    let (host, sheet) = blank();
    let port = host.connect(Origin::User { view: ViewId("app".into()) }, WritePolicy::Commit);
    let mut commit = edits(&host, &port);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let enter = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    let create = |r, c, name: &str| Change::Model(ModelChange::CreateTable {
        selected: Area(at(r, c), at(r + 1, c + 1)), headers: true, style: None, name: Some(name.into()),
    });
    commit(vec![
        enter(1, 1, "Nights"), enter(1, 2, "Due"), enter(2, 1, "2"), enter(1, 7, "90"),
        enter(1, 4, "Guest"), enter(1, 5, "Paid"), enter(2, 4, "Ada"), enter(2, 5, "50"),
    ]).unwrap();
    commit(vec![create(1, 1, "Stays")]).unwrap();
    commit(vec![enter(2, 2, "=A2*$G$1")]).unwrap();
    commit(vec![Change::Model(ModelChange::MoveRange {
        from: Area(at(1, 7), at(1, 7)), to: Area(at(1, 9), at(1, 9)), alert_before_overwriting: false,
    })]).unwrap();
    commit(new_row(sheet, Area(at(1, 1), at(2, 2)), &[(1, "3")])).unwrap();
    host.read_session(|book| {
        let host = book.host();
        let key = CellKey::new(host.sheets()[0].id(), 3, 2).unwrap();
        assert_eq!(calc_host::search::entry_text(host.model().cell(key)), "=A3*$I$1");
    }).unwrap();

    let anchor = AnchorId(NonZeroU128::new(1).unwrap());
    let source = SourceRef::Table { name: "Stays".into(), part: TablePart::All };
    commit(vec![Change::Presentation(PresentationChange::Bind { anchor, source })]).unwrap();
    let bound = || port.ask(query::ResolveBound { bound: Bound { anchor, address: "Stays[#All]".into() } }.request(), BUDGET).is_ok();
    assert!(bound());
    commit(vec![Change::Model(ModelChange::ChangeTable { at: at(1, 1), change: TableEdit::ConvertToRange })]).unwrap();
    assert!(!bound());
    commit(vec![create(1, 4, "Stays")]).unwrap();
    assert!(!bound());
    for _ in 0..2 {
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
    }
    assert!(bound());
}

/// A total over two other workbooks, and one that moved in its own workbook, get their whole ranges back with each Undo there.
#[test]
fn a_total_over_two_workbooks_comes_back_with_each_undo_also_after_it_moved() {
    use calc_host::portability::{HostKind, HostProfile};
    use calc_host::{Axis, AxisChange, AxisEdit, ProjectionRequest, SkinIntent, automation::HostRuntime};
    use calc_skin_host::WireSession;
    use std::{cell::RefCell, rc::Rc, time::Duration};

    // What happens, to sales (0), costs (1) or the summary (2), and what the total is then.
    enum Step { Delete(usize), Undo(usize), Redo, InsertAbove, DeleteTotal }
    use Step::*;
    let cases: [(Vec<Step>, Vec<f64>); 7] = [
        (vec![Delete(0), Delete(1), Undo(0), Undo(1)], vec![-82., -20., -51. + 62., -51.]),
        (vec![Delete(0), Delete(1), Undo(1), Undo(0)], vec![-82., -20., -82., -51.]),
        (vec![Delete(0), InsertAbove, Undo(0)], vec![-82., -82., -51.]),
        (vec![Delete(0), InsertAbove, Delete(1), Undo(2), Undo(0), Undo(1)], vec![-82., -82., -20., -20., 11., -51.]),
        (vec![Delete(0), DeleteTotal, Undo(2), Undo(0)], vec![-82., f64::NAN, -82., -51.]),
        // The formula that Redo enters again was written before.
        (vec![Delete(0), Undo(0), Undo(2), Redo], vec![-82., -51., f64::NAN, -51.]),
        (vec![Delete(0), Delete(1), Undo(2), Redo, Undo(0), Undo(1)], vec![-82., -20., f64::NAN, -20., 11., -51.]),
    ];
    for (case, (steps, totals)) in cases.into_iter().enumerate() {
        let runtime = HostRuntime::new();
        let windows = ["sales.xlsx", "costs.xlsx", "summary.xlsx"].map(|name| {
            let bytes = Arc::new(MemorySource::new(blank_package()));
            let session = HostSession::open_named(bytes, &Default::default(), Default::default(), name).unwrap();
            let id = runtime.adopt(Rc::new(RefCell::new(session)));
            let window = WireSession::from_host(SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap());
            window.welcome().unwrap();
            window
        });
        let settle = |window: &WireSession| {
            for _ in 0..100 {
                if window.tick(Duration::ZERO, 64).is_empty() && !window.host().has_pending_calculation() && !window.has_pending_frame() {
                    return;
                }
            }
            panic!("window did not settle");
        };
        let run = |window: &WireSession, intent| {
            assert!(window.host().with_session(SelectionCause::Open, |s| s.dispatch(intent).accepted()));
            settle(window);
        };
        let cell = |window: &WireSession, row| {
            window.host().with_session(SelectionCause::Open, |s| CellKey::new(s.host().sheets()[0].id(), row, 1).unwrap())
        };
        let row = |window: &WireSession, change, row| {
            run(window, SkinIntent::EditAxis(AxisEdit::new(cell(window, 1).sheet(), Axis::Rows, change, row, 1).unwrap()));
        };
        for source in &windows[..2] {
            for (r, text) in [(2, "7"), (3, "13"), (4, "31")] {
                run(source, SkinIntent::EnterCell { at: cell(source, r), text: text.into() });
            }
        }
        let summary = &windows[2];
        let original = "=SUM([sales.xlsx]Sheet1!A2:A4)-SUM([costs.xlsx]Sheet1!A2:A4)*2";
        run(summary, SkinIntent::EnterCell { at: cell(summary, 1), text: original.into() });
        let mut at = 1;
        for (index, (step, total)) in steps.iter().zip(totals).enumerate() {
            match step {
                Delete(source) => row(&windows[*source], AxisChange::Delete, 4),
                Undo(2) => {
                    run(summary, SkinIntent::Undo);
                    at = 1;
                }
                Redo => run(summary, SkinIntent::Redo),
                Undo(source) => run(&windows[*source], SkinIntent::Undo),
                InsertAbove => {
                    row(summary, AxisChange::Insert, 1);
                    at = 2;
                }
                DeleteTotal => row(summary, AxisChange::Delete, 1),
            }
            settle(summary);
            if total.is_nan() {
                continue;
            }
            summary.host().with_session(SelectionCause::Open, |s| {
                let page = calc_host::project(s.host(), &ProjectionRequest { cells: vec![cell_of(s, at)] }).unwrap();
                let shown = calc_host::shown_formula(s.host().model(), cell_of(s, at)).unwrap();
                assert_eq!(page.cells()[0].value().shown().and_then(|value| value.as_number()), Some(total), "case {case}, step {index}: {shown}");
                if index + 1 == steps.len() {
                    assert_eq!(shown, original, "case {case}");
                }
            });
        }
    }
    fn cell_of(session: &HostSession, row: u32) -> CellKey {
        CellKey::new(session.host().sheets()[0].id(), row, 1).unwrap()
    }
}

/// An entry typed right below a table is under the rule of its column already: what the rule refuses neither stands nor
/// lets the table grow (Excel 16.0.20729, 1 January 2027; docs/reviews/findings.tsv, new-row-rule). Where the table would
/// not take the row in, the rule is not asked.
#[test]
fn an_entry_right_below_a_table_meets_the_rule_of_its_column() {
    let (host, sheet) = blank();
    let port = host.connect(Origin::User { view: ViewId("grid".into()) }, WritePolicy::Commit);
    let mut commit: Commit = Box::new(edits(&host, &port));
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let enter = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: true });
    commit(vec![
        enter(1, 1, "Item"), enter(1, 2, "Percent"), enter(2, 1, "a"), enter(2, 2, "10"), enter(3, 1, "b"), enter(3, 2, "20"),
    ]).unwrap();
    commit(vec![Change::Model(ModelChange::SetValidationRule {
        selected: Area(at(2, 2), at(3, 2)),
        rule: Box::new(ValidationRule {
            allow: ValidationAllow::WholeNumber, operator: ValidationOperator::LessThanOrEqualTo, first: "100".into(), ..Default::default()
        }),
    })]).unwrap();
    commit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(at(1, 1), at(3, 2)), headers: true, style: None, name: None,
    })]).unwrap();
    let state = || host.read_session(|book| {
        let host = book.host();
        let under = CellKey::new(host.sheets()[0].id(), 4, 2).unwrap();
        (host.model().definitions().tables()[0].area.last().row(), calc_host::search::entry_text(host.model().cell(under)))
    }).unwrap();
    assert!(matches!(commit(vec![enter(4, 2, "500")]), Err(Refusal::Validation { .. })));
    assert_eq!(state(), (3, String::new()));
    commit(vec![enter(4, 2, "50")]).unwrap();
    assert_eq!(state(), (4, "50".into()));
    // Further down the cells are no part of it.
    commit(vec![enter(6, 2, "500")]).unwrap();
    // Nor is the row whose other cells hold something, which stays outside.
    commit(vec![enter(6, 1, "x")]).unwrap();
    commit(vec![enter(5, 1, "")]).unwrap();
    assert_eq!(state().0, 4);
}

/// The drop-down of a list in cells shows an empty item for a blank cell between them; the blanks of a whole column after
/// its last value are not drawn (docs/reviews/findings.tsv, list-blank-item).
#[test]
fn a_drop_down_shows_the_blank_cells_of_its_source() {
    let (host, sheet) = blank();
    let port = host.connect(Origin::User { view: ViewId("grid".into()) }, WritePolicy::Commit);
    let mut commit: Commit = Box::new(edits(&host, &port));
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let enter = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: true });
    commit(vec![enter(1, 1, "11"), enter(3, 1, "33"), enter(1, 2, "11")]).unwrap();
    for (source, shown) in [("=$A$1:$A$3", 3), ("=$A$1:$A$5", 5), ("=$A:$A", 3)] {
        commit(vec![Change::Model(ModelChange::SetValidationRule {
            selected: Area(at(1, 2), at(1, 2)),
            rule: Box::new(ValidationRule { allow: ValidationAllow::List, first: source.into(), ..Default::default() }),
        })]).unwrap();
        let asked = query::ColumnEntries { at: at(1, 2), use_validation: true };
        let list = <query::ColumnEntries as query::Query>::decode(port.ask(query::Query::request(&asked), BUDGET).unwrap()).unwrap().body;
        assert_eq!(list.entries.len(), shown, "{source}");
        assert!(matches!(list.entries[..3], [RawValue::Number { .. }, RawValue::Blank, RawValue::Number { .. }]), "{source}");
        // A typed 0 is none of them.
        assert!(matches!(commit(vec![enter(1, 2, "0")]), Err(Refusal::Validation { .. })), "{source}");
    }
}
