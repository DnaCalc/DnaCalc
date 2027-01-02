// Entries and bindings through the workbook port used by the App form and the grid.
use calc_host::{HostSession, MemorySource, ValidationStatus, blank_package, value::CellKey};
use calc_skin::{
    grid::{Area, Key, Sheet},
    *,
};
use calc_skin_host::{SkinHost, WireSession};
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
        println!("{limits:?} max={maximum} entry={text} together={together} accepted={accepted} last={end} A3={audit:?}");
        assert_eq!(end, if together && !accepted { 2 } else { 3 });
        assert_eq!(h.model().cell(key).is_some(), accepted);
        if !together && accepted {
            assert_eq!(audit, Some(ValidationStatus::Valid));
        }
    }).unwrap();
    accepted
}

#[test]
fn relative_limit() {
    let compare =
        |limits, max, entry| [false, true].map(|together| accepted(limits, max, entry, together));
    assert_eq!(compare(["9", "3"], "=$C$2", "7"), [true, true]);
    assert_eq!(compare(["9", "3"], "=C2", "3"), [true, true]);
    let lower = compare(["9", "3"], "=C2", "7");
    let higher = compare(["3", "9"], "=C2", "7");
    assert_eq!([lower, higher], [[false, false], [true, true]]);
}

#[test]
fn formula_limit() {
    let compare = |entry| [false, true].map(|together| accepted(["9", "3"], "3", entry, together));
    assert_eq!(compare("7"), [false, false]);
    assert_eq!(compare("=2+1"), [true, true]);
    assert_eq!(compare("=6+1"), [false, false]);
}

#[test]
fn manual_list() {
    use calc_skin::query::Query;
    let connect = |host: &SkinHost| host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let reopen = |host: &SkinHost| {
        let saved = host.with_session(SelectionCause::Open, |session| {
            let mut bytes = Vec::new();
            session.save(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        let book = HostSession::open(Arc::new(MemorySource::new(saved)), &Default::default(), Default::default()).unwrap();
        assert_eq!(book.calc_mode(), calc_host::CalcMode::Manual);
        SkinHost::new(book)
    };
    let enter = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
    let number = |n: f64| RawValue::Number { bits: n.to_bits() };
    for (first, reload, calculate) in [("2", true, false), ("=1+1", false, false), ("=1+1", true, true), ("=1+1", true, false)] {
        let (original, sheet) = blank();
        let (a1, a2, b1) = (Key(sheet.0, sheet.1, 1, 1), Key(sheet.0, sheet.1, 2, 1), Key(sheet.0, sheet.1, 1, 2));
        let selected = Area(b1, b1);
        let rule = ValidationRule { allow: ValidationAllow::List, first: "=$A$1:$A$2".into(), ..Default::default() };
        {
            let port = connect(&original);
            let mut commit = edits(&original, &port);
            commit(vec![enter(a1, first), enter(a2, "4")]).unwrap();
            commit(vec![Change::Model(ModelChange::SetValidationRule { selected, rule: Box::new(rule.clone()) })]).unwrap();
            port.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
            while original.advance() {}
        }
        let host = if reload { reopen(&original) } else { original };
        let port = connect(&host);
        if calculate {
            port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
            while host.advance() {}
        }
        let q = query::ValidationRuleFor { selected };
        assert_eq!(query::ValidationRuleFor::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body, rule);
        let q = query::Cells { interest: Interest::Area(Area(a1, a2)) };
        let source = query::Cells::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
        assert_eq!(source[0].input, first);
        assert_eq!(source[0].shown.value, number(2.0));
        assert_eq!(source[1].shown.value, number(4.0));
        let q = query::ColumnEntries { at: b1, use_validation: true };
        let list = query::ColumnEntries::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body;
        assert!(list.validation);
        let accepted = match edits(&host, &port)(vec![enter(b1, "77")]) {
            Ok(()) => true,
            Err(Refusal::Validation { target: SourceRef::Cells { areas, .. }, .. }) if areas == [selected] => false,
            other => panic!("{other:?}"),
        };
        println!("{first} reload={reload} calculate={calculate} A1={:?} list={:?} accepted={accepted}",
            source[0].shown.provenance, list.entries.iter().map(RawValue::display).collect::<Vec<_>>());
        if accepted {
            let saved = reopen(&host);
            let port = connect(&saved);
            port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
            while saved.advance() {}
            let q = query::Cells { interest: Interest::Area(selected) };
            let cell = &query::Cells::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.cells[0];
            assert_eq!(cell.shown.value, number(77.0));
            saved.read_session(|book| {
                let h = book.host();
                let key = CellKey::new(h.sheets()[0].id(), 1, 2).unwrap();
                let status = h.validation_status(key);
                println!("saved B1={} audit={status:?}", cell.input);
                assert!(matches!(status, Some(ValidationStatus::Invalid(_))));
            }).unwrap();
        }
        assert!(!accepted, "Stop must refuse 77");
        assert_eq!(list.entries, [number(2.0), number(4.0)]);
    }
}

#[test]
fn paste_header() {
    use calc_skin::query::Query;
    for (manual, together, original, header, old) in [
        (false, true, "Price", "Amount", "=11+6"),
        (true, true, "Price", "Price", "=11+6"),
        (true, true, "Price", "Amount", "17"),
        (true, false, "Price", "Amount", "=11+6"),
        (true, true, "Price", "Amount", "=11+6"),
        (true, true, "Price", "Amount", "=SUBTOTAL(9,C2:D2)"),
        (true, false, "Total", "Amount", "=SUBTOTAL(9,C2:D2)"),
        (true, true, "Total", "Amount", "=SUBTOTAL(9,C2:D2)"),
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
            println!("{input} shows {} ({:?})", f64::from_bits(bits), cell.shown.provenance);
            bits
        };
        println!("manual={manual} together={together} {original} to {header} old={old}");
        let mut inputs = vec![enter(a1, original), enter(a2, old)];
        if old.starts_with("=SUBTOTAL") {
            inputs.extend([enter(at(2, 3), "11"), enter(at(2, 4), "6")]);
        }
        commit(inputs).unwrap();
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
        assert_eq!([pasted, redone, reader], [67f64.to_bits(), 67f64.to_bits(), 68f64.to_bits()]);
    }
}

#[test]
fn whole_column_binding() {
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
        println!("{original}: (stored, resolves, C:C resolves) after {after:?}, reopened {again:?}");
        assert!(after.2 && again.2, "the anchor must move to column C");
        assert!(after.1 && again.1, "the document must still resolve to that anchor");
    }
}

#[test]
fn feedback_direction() {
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
        println!("Both formulas give {expected}");
    };
    check(4.0);
    let ask = query::ResponsesOf { of: vec![(at(2), at(1)), (at(3), at(1))] };
    let answers = query::ResponsesOf::decode(port.ask(ask.request(), BUDGET).unwrap()).unwrap().body;
    println!("Control, run zero: {answers:?}");
    for (input, product) in [("1.9998", 3.9996), ("2.0002", 4.0004)] {
        commit(vec![enter(1, input)]).unwrap();
        check(product);
    }
    assert_eq!(answers[0], Rises);
    assert!(matches!(answers[1], Rises | Unknown), "if the function cannot be tried, say Unknown");
}

#[test]
fn moved_clock() {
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
        println!("Inserted column {insert}: clock {}, reader {}", result[0].display(), result[1].display());
        assert_eq!(result, [number(2.0), number(12.0)]);
    }
}

#[test]
fn undefined_response() {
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
        println!("1/A1 = {}, A1*2 = {}: {answers:?}", reciprocal.display(), double.display());
        answers
    };
    assert_eq!(check(number(1.0), number(2.0)), [Falls, Rises]);
    commit(vec![enter(1, "0")]).unwrap();
    let zero = check(RawValue::Error("#DIV/0!".into()), number(0.0));
    commit(vec![enter(1, "-1")]).unwrap();
    assert_eq!(check(number(-1.0), number(-2.0)), [Falls, Rises]);
    assert_eq!(zero, [Unknown, Rises]);
}

fn open_books<const N: usize>(files: [(&str, Vec<u8>); N]) -> [WireSession; N] {
    use calc_host::portability::{HostKind, HostProfile};
    use std::{cell::RefCell, rc::Rc};

    let runtime = calc_host::automation::HostRuntime::new();
    files.map(|(name, file)| {
        let bytes = Arc::new(MemorySource::new(file));
        let session = HostSession::open_named(bytes, &Default::default(), Default::default(), name).unwrap();
        let id = runtime.adopt(Rc::new(RefCell::new(session)));
        let host = SkinHost::attach(runtime.clone(), id, false, HostProfile::new(HostKind::local())).unwrap();
        let window = WireSession::from_host(host);
        window.welcome().unwrap();
        window
    })
}

fn settle(window: &WireSession) {
    for _ in 0..100 {
        if window.tick(std::time::Duration::ZERO, 64).is_empty() && !window.host().has_pending_calculation() && !window.has_pending_frame() {
            return;
        }
    }
    panic!("window did not settle");
}

fn run(window: &WireSession, intent: calc_host::SkinIntent) {
    assert!(window.host().with_session(SelectionCause::Open, |s| s.dispatch(intent).accepted()));
    settle(window);
}

#[test]
fn undo_linked_total() {
    use calc_host::{Axis, AxisChange, AxisEdit, ProjectedValue, ProjectionRequest, SkinIntent};

    let mut results = Vec::new();
    for (row, refresh) in [(3, true), (4, false), (4, true), (2, true)] {
        let [source, summary] = linked_windows();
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
        println!("row {row}, refreshed {refresh}: {} gives {}, saved as {formula}", after.0, f64::from_bits(after.1));
        results.push((after == before, formula == original));
    }
    assert_eq!(results, [(true, true); 4]);
}

fn linked_cell(window: &WireSession, sheet: usize, row: u32, column: u32) -> CellKey {
    window.host().read_session(|s| CellKey::new(s.host().sheets()[sheet].id(), row, column).unwrap()).unwrap()
}

fn price_on_rates(early: bool, extra: bool) -> [WireSession; 2] {
    use calc_host::{SheetChange, SkinIntent, WorkbookCommand, value::GridArea};

    let [source, summary] = linked_windows();
    let add = || {
        run(&source, SkinIntent::Command(WorkbookCommand::Sheet {
            sheet: None, change: SheetChange::Add { name: "Rates".into() },
        }));
        settle(&summary);
    };
    let old = linked_cell(&source, 0, 1, 1);
    let local = linked_cell(&source, 0, 1, 2);
    let at = linked_cell(&summary, 0, 1, 1);
    run(&source, SkinIntent::EnterCell { at: old, text: "17".into() });
    run(&source, SkinIntent::EnterCell { at: local, text: "=A1*2".into() });
    if early { add(); }
    run(&summary, SkinIntent::EnterCell { at, text: "=[sales.xlsx]Sheet1!A1*2".into() });
    assert_eq!(summary.host().read_session(|s| calculated(s, at).to_bits()).unwrap(), 34f64.to_bits());
    if !early { add(); }
    if extra {
        run(&summary, SkinIntent::EnterCell { at: linked_cell(&summary, 0, 1, 2), text: "=[sales.xlsx]Rates!J5".into() });
    }
    let to = GridArea::cell(linked_cell(&source, 1, 3, 4));
    run(&source, SkinIntent::Copy { from: GridArea::cell(old), to, cut: true });
    settle(&summary);
    assert_eq!(source.host().read_session(|s| calculated(s, local)).unwrap(), 34.);
    [source, summary]
}

#[test]
fn moved_price() {
    use calc_host::SkinIntent;

    for (early, extra) in [(true, false), (false, true), (false, false)] {
        let [source, summary] = price_on_rates(early, extra);
        let old = linked_cell(&source, 0, 1, 1);
        let local = linked_cell(&source, 0, 1, 2);
        let at = linked_cell(&summary, 0, 1, 1);
        let total = || summary.host().read_session(|s| calculated(s, at).to_bits()).unwrap();
        run(&source, SkinIntent::EnterCell { at: old, text: "29".into() });
        settle(&summary);
        assert_eq!(source.host().read_session(|s| calculated(s, local)).unwrap(), 34.);
        let live = total();
        run(&summary, SkinIntent::Rebuild);
        assert_eq!(total(), live);
        let mut file = Vec::new();
        summary.host().with_session(SelectionCause::Open, |s| s.save_copy(&Default::default(), &mut file).unwrap());
        let saved = HostSession::open(Arc::new(MemorySource::new(file)), &Default::default(), Default::default()).unwrap();
        let first = CellKey::new(saved.host().sheets()[0].id(), 1, 1).unwrap();
        let formula = saved.host().shown_formula(first).unwrap();
        let page = calc_host::project(saved.host(), &calc_host::ProjectionRequest { cells: vec![first] }).unwrap();
        let cached = page.cells()[0].value().shown().unwrap().as_number().unwrap();
        println!("Rates before link={early}, extra link={extra}: live {}, saved {formula} with {cached}", f64::from_bits(live));
        assert_eq!(cached.to_bits(), live);
        assert_eq!((f64::from_bits(live), formula.as_str()), (34., "=[sales.xlsx]Rates!D3*2"));
    }
}

#[test]
fn saved_link_price() {
    let results = [(true, false), (true, true), (false, false), (false, true)].map(|(extra, recovery)| {
        let [source, summary] = price_on_rates(true, extra);
        let files = [1, 2].map(|_| {
            let file = if recovery {
                summary.host().copy_for_recovery().unwrap().2
            } else {
                let mut bytes = Vec::new();
                summary.host().with_session(SelectionCause::Open, |s| s.save(&Default::default(), &mut bytes).unwrap());
                bytes
            };
            settle(&summary);
            file
        });
        drop(summary);
        drop(source);
        let totals = files.map(|file| {
            let mut saved = HostSession::open_named(
                Arc::new(MemorySource::new(file)), &Default::default(), Default::default(), "summary.xlsx",
            ).unwrap();
            let at = CellKey::new(saved.host().sheets()[0].id(), 1, 1).unwrap();
            assert_eq!(saved.host().shown_formula(at).as_deref(), Some("=[sales.xlsx]Rates!D3*2"));
            assert!(saved.dispatch(calc_host::SkinIntent::Rebuild).accepted());
            while saved.has_pending_calculation() { saved.advance_calculation(); }
            calculated(&saved, at)
        });
        println!("Extra link={extra}, recovery={recovery}, rebuilt with the saved inputs: {totals:?}");
        totals.map(f64::to_bits)
    });
    assert_eq!(results, [[34f64.to_bits(); 2]; 4]);
}

fn linked_windows() -> [WireSession; 2] {
    open_books([("sales.xlsx", blank_package()), ("summary.xlsx", blank_package())])
}

#[test]
fn added_link_sheet() {
    use calc_host::{ProjectedValue, ProjectionRequest, SheetChange, SkinIntent, WorkbookCommand};

    let save = |window: &WireSession| {
        let mut file = Vec::new();
        window.host().with_session(SelectionCause::Open, |s| s.save(&Default::default(), &mut file).unwrap());
        file
    };
    let enter = |window: &WireSession, sheet, column, text: &str| {
        run(window, SkinIntent::EnterCell { at: linked_cell(window, sheet, 1, column), text: text.into() });
    };
    let add_rates = |source: &WireSession| {
        run(source, SkinIntent::Command(WorkbookCommand::Sheet {
            sheet: None, change: SheetChange::Add { name: "Rates".into() },
        }));
        enter(source, 1, 1, "29");
    };
    let expected = [34f64, 87., 121.].map(f64::to_bits);
    let results = [(true, false), (true, true), (false, false)].map(|(early, swap)| {
        let [source, summary] = linked_windows();
        enter(&source, 0, 1, "17");
        if early { add_rates(&source); }
        enter(&summary, 0, 1, "=[sales.xlsx]Sheet1!A1*2");
        let [sales, orders] = [source, summary].map(|window| save(&window));
        let [source, summary] = open_books([("sales.xlsx", sales), ("summary.xlsx", orders)]);
        settle(&source);
        settle(&summary);
        if !early { add_rates(&source); }
        settle(&summary);
        enter(&summary, 0, 2, "=[sales.xlsx]Rates!A1*3");
        enter(&summary, 0, 3, "=A1+B1");
        if swap {
            for (index, name) in [(0, "Temp"), (1, "Sheet1"), (0, "Rates")] {
                run(&source, SkinIntent::Command(WorkbookCommand::Sheet {
                    sheet: Some(linked_cell(&source, index, 1, 1).sheet()),
                    change: SheetChange::Rename { name: name.into() },
                }));
                settle(&summary);
            }
        }
        run(&summary, SkinIntent::Rebuild);
        let cells = [1, 2, 3].map(|c| linked_cell(&summary, 0, 1, c));
        assert_eq!(summary.host().read_session(|s| cells.map(|k| calculated(s, k).to_bits())).unwrap(), expected);
        let file = save(&summary);
        drop(summary);
        drop(source);

        let mut saved = HostSession::open_named(
            Arc::new(MemorySource::new(file)), &Default::default(), Default::default(), "summary.xlsx",
        ).unwrap();
        let cells = [1, 2, 3].map(|c| CellKey::new(saved.host().sheets()[0].id(), 1, c).unwrap());
        let sheets = if swap { ["Rates", "Sheet1"] } else { ["Sheet1", "Rates"] };
        for (i, name) in sheets.iter().enumerate() {
            assert_eq!(saved.host().shown_formula(cells[i]).unwrap(), format!("=[sales.xlsx]{name}!A1*{}", i + 2));
        }
        assert!(saved.dispatch(SkinIntent::Rebuild).accepted());
        while saved.has_pending_calculation() { saved.advance_calculation(); }
        let page = calc_host::project(saved.host(), &ProjectionRequest { cells: cells.to_vec() }).unwrap();
        let numbers = [0, 1, 2].map(|i| match page.cells()[i].value() {
            ProjectedValue::Calculated { value, .. } => value.as_number(),
            ProjectedValue::NotModeled { refusal, .. } => { println!("{refusal:?}"); None }
            other => panic!("expected a calculated value, got {other:?}"),
        });
        println!("Rates before first link={early}, names exchanged={swap}, summary alone: {numbers:?}");
        numbers.map(|n| n.map(f64::to_bits))
    });
    assert_eq!(results, [expected.map(Some); 3]);
}

fn enter(book: &mut HostSession, at: CellKey, text: &str) {
    use calc_host::{SkinIntent, Unobserved, WorkBudget};
    assert!(book.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
    while book.has_pending_calculation() {
        book.advance(WorkBudget::UNLIMITED, &mut Unobserved);
    }
}

fn calculated(book: &HostSession, cell: CellKey) -> f64 {
    use calc_host::{ProjectedValue, ProjectionRequest};
    let page = calc_host::project(book.host(), &ProjectionRequest { cells: vec![cell] }).unwrap();
    let held = page.cells()[0].value();
    assert!(matches!(held, ProjectedValue::Calculated { .. }));
    held.shown().unwrap().as_number().unwrap()
}

#[test]
fn cut_qualifier() {
    use calc_host::{
        NameEdit, NameScope, ProjectedValue, ProjectionRequest, SheetChange, SkinIntent, WorkbookCommand,
        value::GridArea,
    };
    let send = |book: &mut HostSession, op| {
        let reply = book.dispatch(op);
        assert!(reply.accepted(), "{reply:?}");
        while book.has_pending_calculation() {
            book.advance_calculation();
        }
    };
    let read = |book: &HostSession| {
        let sheet = book.host().sheets()[1].id();
        let names = book.host().model().definitions().name_table();
        let total = names.lookup(NameScope::Sheet(sheet), "TotalCost").unwrap();
        let cell = CellKey::new(sheet, 2, 2).unwrap();
        let page = calc_host::project(book.host(), &ProjectionRequest { cells: vec![cell] }).unwrap();
        let value = match page.cells()[0].value() {
            ProjectedValue::Calculated { value, .. } => value.as_number(),
            ProjectedValue::NotModeled { refusal, .. } => {
                println!("{refusal:?}");
                None
            }
            _ => panic!("no fresh result"),
        };
        println!("Rates!TotalCost: {} gives {value:?}", total.definition().formula);
        value.map(f64::to_bits)
    };
    for local in ["Unused", "Rates"] {
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default(),
        ).unwrap();
        send(&mut book, SkinIntent::Command(WorkbookCommand::Sheet {
            sheet: None, change: SheetChange::Add { name: "Rates".into() },
        }));
        let src = book.host().sheets()[0].id();
        let dst = book.host().sheets()[1].id();
        enter(&mut book, CellKey::new(src, 1, 1).unwrap(), "13");
        enter(&mut book, CellKey::new(dst, 1, 1).unwrap(), "31");
        for (name, formula) in [(local, "=Sheet1!$A$1"), ("TotalCost", "=Rates!$A$1*2")] {
            send(&mut book, SkinIntent::Command(WorkbookCommand::Name(NameEdit {
                id: None, version: None, scope: NameScope::Sheet(src), name: name.into(), formula: Some(formula.into()),
            })));
        }
        let from = GridArea::cell(CellKey::new(src, 2, 2).unwrap());
        let to = GridArea::cell(CellKey::new(dst, 2, 2).unwrap());
        enter(&mut book, from.first(), "=TotalCost");
        assert_eq!(calculated(&book, from.first()), 62.);
        println!("unused name on Sheet1: {local}");
        send(&mut book, SkinIntent::Copy { from, to, cut: true });
        let cut = read(&book);
        send(&mut book, SkinIntent::Undo);
        assert_eq!(calculated(&book, from.first()), 62.);
        send(&mut book, SkinIntent::Redo);
        let redone = read(&book);
        let mut file = Vec::new();
        book.save(&Default::default(), &mut file).unwrap();
        let mut opened = HostSession::open(Arc::new(MemorySource::new(file)), &Default::default(), Default::default()).unwrap();
        send(&mut opened, SkinIntent::Rebuild);
        assert_eq!([cut, redone, read(&opened)], [Some(62f64.to_bits()); 3]);
    }
}

fn slopes_at(book: &HostSession, x: CellKey, value: f64, y: CellKey, expected: f64) -> [calc_host::Slope; 2] {
    use calc_host::{Domain, Input, value::CalcValue};
    book.host().with_fast_calc(|fast| {
        let point = fast.point(&[Input { cell: x, may_be: Domain::Number }], &[CalcValue::number(value)], &[y]);
        assert_eq!(point.value(0), &Ok(CalcValue::number(expected)));
        [point.forward(&[1.]).remove(0), point.backward(&[1.]).remove(0)]
    }).unwrap()
}

#[test]
fn rate_at_zero() {
    use calc_host::Slope;

    let mut wrong = Vec::new();
    for rate in ["20", "=IF(A1<>0,20,-3)", "=IF(A1,20,-3)"] {
        let mut book = HostSession::open(Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default()).unwrap();
        let [x, price, total] = [1, 2, 3].map(|c| CellKey::new(book.host().sheets()[0].id(), 1, c).unwrap());
        enter(&mut book, x, "0");
        enter(&mut book, price, rate);
        enter(&mut book, total, "=A1*B1");
        let slopes = slopes_at(&book, x, 0., total, 0.);
        println!("B1 {rate}, C1 at zero: {slopes:?}");
        for value in [-0.125_f64, 0., 0.125, -0.0009765625, 0.0009765625] {
            enter(&mut book, x, &value.to_string());
            let actual = calculated(&book, total);
            println!("A1={value}, C1={actual}");
            assert_eq!(actual.to_bits(), (20. * value).to_bits());
        }
        for slope in slopes {
            match slope {
                Slope::By { slope: 20., .. } => (),
                Slope::Doubtful { at, .. } if rate != "20" && at == price => (),
                other => wrong.push((rate, other)),
            }
        }
    }
    assert!(wrong.is_empty(), "expected slope 20 or a doubtful rate: {wrong:?}");
}

// Compare a two-cell model with ordinary worksheet edits on both sides of a jump.
fn jump_at_zero(formulas: &[&str], expected: impl Fn(f64) -> f64) {
    use calc_host::Slope;

    let mut wrong = Vec::new();
    for &formula in formulas {
        let mut book = HostSession::open(Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default()).unwrap();
        let [x, y] = [1, 2].map(|c| CellKey::new(book.host().sheets()[0].id(), 1, c).unwrap());
        enter(&mut book, x, "0");
        enter(&mut book, y, formula);
        for value in [-0.125_f64, -0.0009765625, 0., 0.0009765625, 0.125] {
            enter(&mut book, x, &value.to_string());
            let actual = calculated(&book, y);
            assert_eq!(actual.to_bits(), expected(value).to_bits());
            let slopes = slopes_at(&book, x, value, y, actual);
            println!("{formula}, A1={value}, B1={actual}: {slopes:?}");
            for slope in slopes {
                match slope {
                    Slope::By { slope: 0., .. } if value != 0. => (),
                    Slope::Doubtful { at, .. } if value == 0. && at == y => (),
                    other => wrong.push((formula, value, other)),
                }
            }
        }
    }
    assert!(wrong.is_empty(), "expected doubt at the jump and zero on either side: {wrong:?}");
}

#[test]
fn numeric_condition() {
    jump_at_zero(&["=IF(A1<>0,12,A1*7+4)", "=IF(A1,12,A1*7+4)"], |x| if x == 0. { 4. } else { 12. });
}

#[test]
fn symmetric_jump() {
    jump_at_zero(&["=IF(A1<0,-1,IF(A1>0,1,0))", "=IFS(A1<0,-1,A1>0,1,TRUE,0)", "=SIGN(A1)"], |x| {
        if x == 0. { 0. } else { x.signum() }
    });
}

#[test]
fn undo_iteration() {
    use calc_host::{
        Axis, AxisChange, AxisEdit, CalcMode, CellEdit, IterationSettings, ProjectedValue,
        ProjectionRequest, SessionCommand as Command, Unobserved, WorkBudget,
    };
    let run = |old: bool, insert: bool, undo: bool| {
        let mut b = HostSession::open(
            Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default(),
        ).unwrap();
        let sheet = b.host().sheets()[0].id();
        let at = CellKey::new(sheet, 1, 1).unwrap();
        let send = |b: &mut HostSession, command| {
            assert!(b.execute(command).accepted());
            while b.has_pending_calculation() {
                b.advance(WorkBudget::UNLIMITED, &mut Unobserved);
            }
        };
        let settings = IterationSettings::new(true, 1, 0.001);
        send(&mut b, Command::SetCalcMode(CalcMode::Manual));
        send(&mut b, Command::Edit { edits: vec![CellEdit::SetIteration(settings)] });
        if old {
            send(&mut b, Command::EnterCell { at, text: "=23+50".into() });
            assert_eq!(calculated(&b, at), 73.);
        }
        let formula = "=IFERROR(A1+7,100)";
        let edits = b.prepare_cell_entry(at, formula).unwrap();
        send(&mut b, Command::Edit { edits });
        let pending = |b: &HostSession| {
            assert_eq!(b.host().calc_mode(), CalcMode::Manual);
            assert_eq!(b.host().model().definitions().iteration(), settings);
            assert_eq!(calc_host::shown_formula(b.host().model(), at).unwrap(), formula);
            let p = calc_host::project(b.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
            let v = p.cells()[0].value();
            assert!(!matches!(v, ProjectedValue::Calculated { .. }));
            assert_eq!(v.shown().and_then(|x| x.as_number()), old.then_some(73.));
        };
        pending(&b);
        if insert {
            send(&mut b, Command::EditAxis(AxisEdit::new(sheet, Axis::Rows, AxisChange::Insert, 10, 1).unwrap()));
            pending(&b);
        }
        if undo {
            send(&mut b, Command::Undo);
            pending(&b);
        }
        let results = [0, 1].map(|_| {
            send(&mut b, Command::Recalculate);
            calculated(&b, at)
        });
        println!("previous 73={old}, insert row 10={insert}, undo={undo}: {results:?}");
        results.map(f64::to_bits)
    };
    let expected = [7f64, 14.].map(f64::to_bits);
    for old in [false, true] {
        assert_eq!(run(old, false, false), expected);
        assert_eq!(run(old, true, false), expected);
    }
    assert_eq!([false, true].map(|old| run(old, true, true)), [expected; 2]);
}

#[test]
fn repeat_reference() {
    use calc_host::{
        automation::HostRuntime, c_api_macros::{DialogScreen, DialogStep},
        value::{CalcArray, CalcValue as V, ExcelText},
    };
    use std::{cell::{Cell, RefCell}, collections::BTreeMap, rc::Rc};
    let text = |s: &str| V::text(ExcelText::from_interop_assignment(s));
    let n = V::number;
    let mut rows = vec![vec![V::empty(); 7]; 3];
    rows[0][3] = n(300.);
    rows[0][4] = n(200.);
    rows[0][5] = text("Sales");
    rows[1][0] = n(10.); // Reference
    rows[2][0] = n(1.);
    rows[2][5] = text("OK");
    let table = V::array(CalcArray::from_rows(rows).unwrap());
    let names = RefCell::new(BTreeMap::new());
    let own = calc_xll_values::OwnNames(&names, |names| names);
    let mut wrong = Vec::new();
    for chosen in ["$C$2:$C$3", "$C$1:$C$1048576", "$C:$C", "Sheet1!$C:$C", "$2:$3"] {
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default(),
        ).unwrap();
        let sheet = book.host().sheets()[0].id();
        let at = |row, col| CellKey::new(sheet, row, col).unwrap();
        enter(&mut book, at(2, 3), "175");
        enter(&mut book, at(3, 3), "7");
        let runtime = HostRuntime::new();
        let first = Cell::new(true);
        runtime.set_dialog_box(DialogScreen { files: false, show: Rc::new(move |_, send| {
            if first.replace(false) {
                let event = format!(r#"{{"event":"changed","id":"item1","value":"{chosen}"}}"#);
                assert!(matches!(send(&event), DialogStep::Wait));
            }
            matches!(send(r#"{"event":"accept"}"#), DialogStep::Close)
        }) });
        let mut references = Vec::new();
        calc_skin_host::AddinMacros::default().run_unseen(
            &runtime, &mut book, MacroSecurity::Guarded, "Sales", |workbook| {
                let call = |target: V, member: &str, how: &str, arg: V| {
                    let result = workbook.object(&[target, text(member), text(how), text(""), arg]);
                    let mut cells = result.as_array().unwrap().iter_row_major();
                    assert_ne!(cells.next(), Some(&text("x")), "{result:?}");
                    cells.next().unwrap().clone()
                };
                let first = workbook.dialog(&table, &own).unwrap();
                let again = workbook.dialog(&first, &own).unwrap();
                for (cell, answer) in [("A8", first), ("A9", again)] {
                    let reference = answer.as_array().unwrap().iter_row_major().nth(13).unwrap();
                    let reference = reference.as_text().unwrap().to_string_lossy();
                    let target = call(n(0.), "Range", "get", text(cell));
                    call(target, "FormulaR1C1", "put", text(&format!("=SUM({reference})")));
                    references.push(reference);
                }
                Ok(())
            },
        ).unwrap();
        let results = [8, 9].map(|row| calculated(&book, at(row, 1)));
        println!("{chosen}: {references:?} -> {results:?}");
        assert_eq!(results[0], 182.);
        if results[0].to_bits() != results[1].to_bits() { wrong.push(chosen); }
    }
    assert!(wrong.is_empty(), "accepting the returned table changed the sum: {wrong:?}");
}

#[test]
fn sparkline_sales() {
    check_sales_source(false);
}

#[test]
fn sparkline_reused_tab() {
    check_sales_source(true);
}

fn check_sales_source(reuse_tab: bool) {
    use calc_host::{
        Axis, AxisChange, AxisEdit, SheetChange, SkinIntent as I, SparklineChange,
        WorkbookCommand as W, value::GridArea,
    };
    let open = |bytes| HostSession::open(
        Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default(),
    ).unwrap();
    let send = |book: &mut HostSession, intent| {
        let result = book.dispatch(intent);
        assert!(result.accepted(), "{result:?}");
        while book.has_pending_calculation() { book.advance_calculation(); }
    };
    let reopen = |book: &mut HostSession| {
        let mut bytes = Vec::new();
        book.save_copy(&Default::default(), &mut bytes).unwrap();
        let mut book = open(bytes);
        send(&mut book, I::Rebuild);
        book
    };
    let expected = [30.0_f64, 20.0, 11.0].map(|n| Some(n.to_bits()));
    let mut wrong = Vec::new();
    for save_first in [true, false] {
        let mut book = open(blank_package());
        send(&mut book, I::Command(W::Sheet {
            sheet: None, change: SheetChange::Add { name: "Sales".into() },
        }));
        if reuse_tab {
            send(&mut book, I::Command(W::Sheet {
                sheet: None, change: SheetChange::Add { name: "Spare".into() },
            }));
        }
        let sheet = book.host().sheets()[0].id();
        let sales = book.host().sheets()[1].id();
        let at = |r, c| CellKey::new(sales, r, c).unwrap();
        let other = if reuse_tab { book.host().sheets()[2].id() } else { sales };
        for (source, row, values) in [(sales, 2, [30, 20, 11]), (other, if reuse_tab { 2 } else { 3 }, [10, 40, 80])] {
            for (i, value) in values.into_iter().enumerate() {
                enter(&mut book, CellKey::new(source, row, 1 + i as u32).unwrap(), &value.to_string());
            }
        }
        enter(&mut book, CellKey::new(sheet, 1, 1).unwrap(), "=SUM(Sales!A2:C2)");
        let revision = book.host().revision().get();
        send(&mut book, I::Command(W::Sparkline {
            sheet, revision, change: SparklineChange::Add {
                data: GridArea::new(at(2, 1), at(2, 3)).unwrap(),
                cell: CellKey::new(sheet, 1, 2).unwrap(), kind: None,
            },
        }));
        if save_first { book = reopen(&mut book); }
        let mut check = |book: &HostSession, step| {
            let sheet = book.host().sheets()[0].id();
            let total = calculated(book, CellKey::new(sheet, 1, 1).unwrap());
            assert_eq!(total.to_bits(), 61.0_f64.to_bits());
            let groups = book.host().sparklines(sheet);
            let line = &groups[0].1[0];
            assert_eq!(line.cell, CellKey::new(sheet, 1, 2).unwrap());
            println!("reopened first: {save_first}, {step}: {total}, {:?}", line.values);
            if line.values.iter().map(|x| x.map(f64::to_bits)).ne(expected) {
                wrong.push((save_first, step));
            }
        };
        check(&book, "before");
        let sales = book.host().sheets()[1].id();
        if reuse_tab {
            let rename = |sheet, name: &str| I::Command(W::Sheet {
                sheet: Some(sheet), change: SheetChange::Rename { name: name.into() },
            });
            let result = book.dispatch(rename(sales, "Archive"));
            if !result.accepted() {
                assert!(format!("{:?}", result.error).contains("sparkline"), "{result:?}");
                check(&book, "refused");
                continue;
            }
            while book.has_pending_calculation() { book.advance_calculation(); }
            check(&book, "rename");
            let spare = book.host().sheets()[2].id();
            send(&mut book, rename(spare, "Sales"));
            check(&book, "reuse");
        } else {
            send(&mut book, I::EditAxis(AxisEdit::new(sales, Axis::Rows, AxisChange::Delete, 1, 1).unwrap()));
            check(&book, "delete");
        }
        send(&mut book, I::Undo);
        check(&book, "undo");
        if reuse_tab {
            send(&mut book, I::Undo);
            check(&book, "undo both");
            send(&mut book, I::Redo);
            check(&book, "redo first");
        }
        send(&mut book, I::Redo);
        check(&book, "redo");
        check(&reopen(&mut book), "reopen");
    }
    assert!(wrong.is_empty(), "the sparkline changed series: {wrong:?}");
}

#[test]
fn manual_sort() {
    use calc_host::{SkinIntent, SortKey, WorkbookCommand, value::GridArea};
    use calc_skin::query::Query;

    for classic in [false, true] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let enter = |r, c, text: &str| Change::Model(ModelChange::Enter {
            at: at(r, c), text: text.into(), over: false,
        });
        let read = |key| {
            let q = query::Cells { interest: Interest::Area(Area(key, key)) };
            query::Cells::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.cells.remove(0)
        };
        let number = |n: f64| RawValue::Number { bits: n.to_bits() };
        let mut commit = edits(&host, &port);
        commit(vec![enter(1, 7, "10"), enter(2, 7, "20"), enter(1, 8, "=G1*10"), enter(2, 8, "=G2*10")]).unwrap();
        port.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
        while host.advance() {}
        commit(vec![enter(1, 7, "5")]).unwrap();
        assert_eq!(read(at(1, 8)).shown.value, number(100.));
        if classic {
            commit(vec![Change::Model(ModelChange::SortRows {
                selected: Area(at(1, 7), at(2, 8)), keys: vec![RowSort { column: 0, descending: true }],
                header: false, case_sensitive: false, orders: vec![],
            })]).unwrap();
        } else {
            host.with_session(SelectionCause::Open, |book| {
                let s = book.host().sheets()[0].id();
                let area = GridArea::new(CellKey::new(s, 1, 7).unwrap(), CellKey::new(s, 2, 8).unwrap()).unwrap();
                let command = WorkbookCommand::SortRows {
                    area, keys: vec![SortKey { column: 7, descending: true }], header: false,
                    revision: book.host().revision().get(),
                };
                assert!(book.dispatch(SkinIntent::Command(command)).accepted());
                while book.has_pending_calculation() { book.advance_calculation(); }
            });
        }
        assert_eq!(read(at(2, 7)).shown.value, number(5.));
        assert_eq!(read(at(1, 8)).shown.value, number(200.));
        let (h2, k1) = (at(2, 8), at(1, 11));
        let moved = read(h2);
        assert_eq!(moved.input, "=G2*10");
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CopyCells { workbook, copy: 1, from: Area(h2, h2) }).unwrap();
        commit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(k1, k1), contents: PasteContents::Values,
        })]).unwrap();
        port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
        while host.advance() {}
        assert_eq!(read(h2).shown.value, number(50.));
        let saved = host.with_session(SelectionCause::Open, |book| {
            let mut bytes = vec![];
            book.save(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        let book = HostSession::open(Arc::new(MemorySource::new(saved)), &Default::default(), Default::default()).unwrap();
        let cell = CellKey::new(book.host().sheets()[0].id(), 1, 11).unwrap();
        let pinned = book.host().model().cell(cell);
        println!("classic={classic} H2 after sort: {:?}; reopened K1: {pinned:?}", moved.shown);
        assert_eq!(pinned, calc_host::interpret_entry("100").unwrap().as_ref());
        assert_eq!(moved.shown.value, number(100.));
    }
}

fn sales_table(columns: &[u32]) -> (SkinHost, Sheet) {
    let (host, sheet) = blank();
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let selected = Area(at(1, 1), at(3, 2));
    let enter = |r, c, text: &str| Change::Model(ModelChange::Enter {
        at: at(r, c), text: text.into(), over: false,
    });
    {
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        commit(vec![enter(1, 1, "Part"), enter(1, 2, "Sold"), enter(2, 1, "Bolt"), enter(2, 2, "20"),
                    enter(3, 1, "Axle"), enter(3, 2, "10"), enter(5, 5, "=B2")]).unwrap();
        commit(vec![Change::Model(ModelChange::CreateTable {
            selected, headers: true, style: None, name: None,
        })]).unwrap();
        for &column in columns {
            commit(vec![Change::Model(ModelChange::SortRows {
                selected, keys: vec![RowSort { column, descending: false }],
                header: true, case_sensitive: false, orders: vec![],
            })]).unwrap();
        }
    }
    (host, sheet)
}

#[test]
fn reapply_sales() {
    for classic in [false, true] {
        let (host, sheet) = sales_table(&[1]);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let top = || host.read_session(|book| {
            let s = book.host().sheets()[0].id();
            let keys = &book.host().model().definitions().tables()[0].sorted;
            assert_eq!(keys.iter().map(|k| (k.column, k.descending)).collect::<Vec<_>>(), [(1, false)]);
            calculated(book, CellKey::new(s, 5, 5).unwrap())
        }).unwrap();
        assert_eq!(top(), 10.);
        commit(vec![Change::Model(ModelChange::Enter { at: at(2, 2), text: "30".into(), over: false })]).unwrap();
        assert_eq!(top(), 30.);
        if classic {
            commit(vec![Change::Model(ModelChange::ReapplyFilter { at: at(1, 2) })]).unwrap();
        } else {
            host.with_session(SelectionCause::Open, |book| {
                let header = CellKey::new(book.host().sheets()[0].id(), 1, 2).unwrap();
                let edits = calc_host::prepare_filter_reapply(book.host(), header).unwrap();
                assert!(book.dispatch(calc_host::SkinIntent::Edit { edits }).accepted());
                while book.has_pending_calculation() { book.advance_calculation(); }
            });
        }
        port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
        while host.advance() {}
        println!("classic={classic} E5 after Reapply and Calculate: {}", top());
        assert_eq!(top().to_bits(), 20_f64.to_bits());
    }
}

#[test]
fn saved_sort_column() {
    for columns in [&[1][..], &[0, 1][..]] {
        let (host, _) = sales_table(columns);
        let bytes = host.with_session(SelectionCause::Open, |book| {
            let s = book.host().sheets()[0].id();
            assert_eq!(calculated(book, CellKey::new(s, 5, 5).unwrap()), 10.);
            let mut bytes = vec![];
            book.save(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
        let key = book.host().model().definitions().tables()[0].sorted.clone();
        let s = book.host().sheets()[0].id();
        let cell = |r, c| CellKey::new(s, r, c).unwrap();
        enter(&mut book, cell(2, 2), "30");
        let edits = calc_host::prepare_filter_reapply(book.host(), cell(1, 2)).unwrap();
        if !edits.is_empty() {
            assert!(book.dispatch(calc_host::SkinIntent::Edit { edits }).accepted());
            while book.has_pending_calculation() { book.advance_calculation(); }
        }
        let first = calculated(&book, cell(5, 5));
        println!("sorts={columns:?} reopened key={key:?} first sale={first}");
        assert_eq!(key.iter().map(|k| (k.column, k.descending)).collect::<Vec<_>>(), [(1, false)], "the last sort was Sold ascending");
        assert_eq!(first.to_bits(), 20_f64.to_bits());
    }
}

#[test]
fn manual_fill() {
    use calc_skin::query::Query;

    let mut totals = Vec::new();
    for action in ["range", "fill", "clipboard"] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let (b1, b2, b3, m1, k1) = (at(1, 2), at(2, 2), at(3, 2), at(1, 13), at(1, 11));
        let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
        let read = |key| {
            let q = query::Cells { interest: Interest::Area(Area(key, key)) };
            query::Cells::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.cells.remove(0)
        };
        let number = |n: f64| RawValue::Number { bits: n.to_bits() };
        let mut commit = edits(&host, &port);
        commit(vec![put(at(1, 1), "1"), put(at(2, 1), "2"), put(at(3, 1), "3"), put(b1, "=A1*2")]).unwrap();
        port.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
        while host.advance() {}
        commit(vec![put(at(1, 1), "10")]).unwrap();
        assert_eq!(read(b1).shown.value, number(2.));
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        match action {
            "range" => for k in [b2, b3] {
                commit(vec![Change::Model(ModelChange::CopyRange {
                    from: Area(b1, b1), to: Area(k, k), alert_before_overwriting: false,
                })]).unwrap();
            },
            "fill" => commit(vec![Change::Model(ModelChange::FillRange {
                selected: Area(b1, b3), direction: FillDirection::Down,
            })]).unwrap(),
            _ => {
                port.run(Operation::CopyCells { workbook, copy: 1, from: Area(b1, b1) }).unwrap();
                commit(vec![Change::Model(ModelChange::PasteCopied {
                    copy: 1, to: Area(b2, b3),
                    contents: PasteContents::Special {
                        part: PastePart::All, transpose: false, skip_blanks: false, arithmetic: None,
                    },
                })]).unwrap();
            }
        }
        assert_eq!(read(b2).input, "=A2*2");
        assert_eq!(read(b3).input, "=A3*2");
        commit(vec![put(m1, "=B2+B3")]).unwrap();
        let values = [b2, b3, m1].map(|k| read(k).shown.value);
        port.run(Operation::CopyCells { workbook, copy: 2, from: Area(m1, m1) }).unwrap();
        commit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 2, to: Area(k1, k1), contents: PasteContents::Values,
        })]).unwrap();
        port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
        while host.advance() {}
        assert_eq!(read(m1).shown.value, number(10.));
        let saved = host.with_session(SelectionCause::Open, |book| {
            let mut bytes = vec![];
            book.save(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        let book = HostSession::open(Arc::new(MemorySource::new(saved)), &Default::default(), Default::default()).unwrap();
        let key = CellKey::new(book.host().sheets()[0].id(), 1, 11).unwrap();
        let literal = book.host().model().cell(key);
        println!("{action}: B2 B3 M1 {:?}, reopened K1 {literal:?}", values.each_ref().map(|v| v.display()));
        totals.push((values, literal == calc_host::interpret_entry("4").unwrap().as_ref()));
    }
    assert_eq!(totals, vec![([2., 2., 4.].map(|n: f64| RawValue::Number { bits: n.to_bits() }), true); 3]);
}

#[test]
fn replace_price() {
    use calc_host::{FormulaForm, SkinIntent, value::GridArea};
    use calc_skin::query::Query;

    let open = |bytes| HostSession::open(
        Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default(),
    ).unwrap();
    let mut book = open(blank_package());
    let sheet = book.host().sheets()[0].id();
    let entries = [(2, 1, "7"), (3, 1, "19"), (4, 1, "29"), (3, 3, "=SUM(A2:A4*2)+N(\"Old\")")]
        .map(|(r, c, t)| (GridArea::cell(CellKey::new(sheet, r, c).unwrap()), t.into()));
    assert!(book.dispatch(SkinIntent::EnterEntries {
        entries: entries.to_vec(), form: FormulaForm::Legacy, regional: false,
    }).accepted());
    while book.has_pending_calculation() { book.advance_calculation(); }
    let mut original = vec![];
    book.save(&Default::default(), &mut original).unwrap();

    let mut wrong = vec![];
    for action in ["type", "one", "all"] {
        let book = open(original.clone());
        let sheet = Sheet::of(book.host().sheets()[0].id());
        let at = Key(sheet.0, sheet.1, 3, 3);
        let host = SkinHost::new(book);
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        run(Operation::CalculateFull);
        let scope = FindScope { sheet, areas: vec![Area(at, at)] };
        let options = |text: &str| FindOptions {
            text: text.into(), within: FindWithin::Sheet, order: FindOrder::ByRows,
            look_in: FindLookIn::Formulas, match_case: false, entire_cell: false,
        };
        let read = |text| {
            let q = query::FindIn { offset: 0, scope: scope.clone(), options: options(text) };
            let found = query::FindIn::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body;
            assert!(!found.partial);
            assert_eq!(found.cells.len(), 1);
            let hit = &found.cells[0];
            assert_eq!(hit.at, at);
            println!("{action}: {} gives {}", hit.formula, hit.value);
            (hit.formula.clone(), hit.value.clone())
        };
        let before = read("Old");
        assert_eq!(before, ("=SUM(@A2:A4*2)+N(\"Old\")".into(), "38".into()));
        let new = before.0.replace("Old", "New");
        let change = if action == "type" {
            ModelChange::Enter { at, text: new.clone(), over: false }
        } else {
            ModelChange::Replace {
                scope: scope.clone(), options: options("Old"), replacement: "New".into(),
                only: (action == "one").then_some(at),
            }
        };
        commit(vec![Change::Model(change)]).unwrap();
        let changed = read("New");
        run(Operation::Undo);
        assert_eq!(read("Old"), before);
        run(Operation::Redo);
        assert_eq!(read("New"), changed);
        let bytes = host.with_session(SelectionCause::Open, |b| {
            let mut bytes = vec![];
            b.save(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        let mut reopened = open(bytes);
        assert!(reopened.dispatch(SkinIntent::Rebuild).accepted());
        while reopened.has_pending_calculation() { reopened.advance_calculation(); }
        let address = CellKey::new(reopened.host().sheets()[0].id(), 3, 3).unwrap();
        let amount = calculated(&reopened, address);
        let formula = reopened.host().shown_formula(address).unwrap();
        println!("{action}: saved {formula} gives {amount}");
        if formula != new || changed != (new, "38".into()) || amount.to_bits() != 38f64.to_bits() {
            wrong.push(action);
        }
    }
    assert!(wrong.is_empty(), "changing only Old to New changed the price: {wrong:?}");
}

#[test]
fn find_total() {
    use calc_skin::query::Query;

    let total = "=SUM(A2:A4+1)";
    let mut wrong = vec![];
    for price in ["=SUM(A3+1)", "=SUM(@A2:A4+1)"] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let key = |r, c| Key(sheet.0, sheet.1, r, c);
        let (c3, d3) = (key(3, 3), key(3, 4));
        for (at, text) in [(key(2, 1), "7"), (key(3, 1), "19"), (key(4, 1), "29"), (c3, price), (d3, total)] {
            commit(vec![Change::Model(ModelChange::Enter { at, text: text.into(), over: false })]).unwrap();
        }
        let scope = FindScope { sheet, areas: vec![Area(c3, d3)] };
        let options = |text: &str, entire_cell| FindOptions {
            text: text.into(), within: FindWithin::Sheet, order: FindOrder::ByRows,
            look_in: FindLookIn::Formulas, match_case: true, entire_cell,
        };
        let find = |text, whole| {
            let q = query::FindIn { offset: 0, scope: scope.clone(), options: options(text, whole) };
            let found = query::FindIn::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body;
            assert!(!found.partial);
            found.cells.into_iter().map(|m| (m.at, m.formula, m.value)).collect::<Vec<_>>()
        };
        let list = find("SUM", false);
        assert_eq!(list, [(c3, price.into(), "20".into()), (d3, total.into(), "58".into())]);
        let prices = find(price, true);
        let totals = find(total, true);
        println!("{price}: price matches {prices:?}, total matches {totals:?}");
        commit(vec![Change::Model(ModelChange::Replace {
            scope: scope.clone(), options: options(total, true), replacement: "=SUM(A2:A4)".into(), only: None,
        })]).unwrap();
        let changed = find("SUM", false);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(find("SUM", false), list);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(find("SUM", false), changed);
        let bytes = host.with_session(SelectionCause::Open, |b| {
            let mut bytes = vec![];
            b.save(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
        assert!(book.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while book.has_pending_calculation() { book.advance_calculation(); }
        let saved = [3, 4].map(|c| calculated(&book, CellKey::new(book.host().sheets()[0].id(), 3, c).unwrap()));
        println!("After Replace All: {changed:?}, reopened: {saved:?}");
        if prices != list[..1] || totals != list[1..] || changed != [list[0].clone(), (d3, "=SUM(A2:A4)".into(), "55".into())]
            || saved.map(f64::to_bits) != [20f64.to_bits(), 55f64.to_bits()] {
            wrong.push(price);
        }
    }
    assert!(wrong.is_empty(), "only D3 matches the entire formula: {wrong:?}");
}

#[test]
fn saved_rate() {
    use calc_host::{NameEdit, NameScope, SaveFormat, SavePolicy, SkinIntent, WorkbookCommand};

    let send = |book: &mut HostSession, op| {
        let reply = book.dispatch(op);
        assert!(reply.accepted(), "{reply:?}");
        while book.has_pending_calculation() { book.advance_calculation(); }
    };
    let open = |bytes| {
        let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
        send(&mut book, SkinIntent::Rebuild);
        book
    };
    let key = |book: &HostSession, row, col| CellKey::new(book.host().sheets()[1].id(), row, col).unwrap();
    let read = |book: &HostSession| {
        let at = key(book, 5, 8);
        (book.host().shown_formula(at).unwrap(), calculated(book, at).to_bits())
    };
    let mut wrong = vec![];
    for (ext, format) in [("xlsx", SaveFormat::Xml), ("xlsb", SaveFormat::Xlsb)] {
        let file = std::fs::read(format!("crates/calc-doc/tests/fixtures/dc_5sr/features.{ext}")).unwrap();
        let policy = SavePolicy { format, ..Default::default() };
        let reopen = |book: &mut HostSession| {
            let mut bytes = vec![];
            book.save_copy(&policy, &mut bytes).unwrap();
            open(bytes)
        };
        for (name, old) in [("OrderCost", "=SUM(D4:D6+2)"), ("Rate", "=3+4"), ("Rate", "=SUM(D4:D6+2)")] {
            let mut book = open(file.clone());
            let scope = NameScope::Sheet(book.host().sheets()[1].id());
            send(&mut book, SkinIntent::Command(WorkbookCommand::Name(NameEdit {
                id: None, version: None, name: name.into(), scope, formula: Some("='Other Sheet'!$D$4:$D$6".into()),
            })));
            for (r, c, text) in [(4, 4, "7"), (5, 4, "19"), (6, 4, "29"), (5, 8, old)] {
                let at = key(&book, r, c);
                enter(&mut book, at, text);
            }
            let mut book = reopen(&mut book);
            let original = read(&book);
            assert_eq!(original, (old.into(), if old == "=3+4" { 7f64 } else { 61f64 }.to_bits()));
            let formula = format!("=SUM({name}+1)");
            let total = key(&book, 5, 8);
            enter(&mut book, total, &formula);
            let changed = read(&book);
            assert_eq!(changed, (formula, 58f64.to_bits()));
            send(&mut book, SkinIntent::Undo);
            assert_eq!(read(&book), original);
            send(&mut book, SkinIntent::Redo);
            assert_eq!(read(&book), changed);
            let saved = read(&reopen(&mut book));
            println!("{ext}, over {old}: {} = 58, reopened {} = {}", changed.0, saved.0, f64::from_bits(saved.1));
            if saved != changed { wrong.push((ext, name, old)); }
        }
    }
    assert!(wrong.is_empty(), "the local total changed on reopen: {wrong:?}");
}

#[test]
fn missed_subtotal() {
    use calc_host::{
        CalcMode, DeltaMirror, FilterChange, FilterCriteria, Interest, ProjectedValue, ProjectionRequest,
        SkinIntent, WorkbookCommand, project, value::GridArea,
    };
    use std::{cell::RefCell, rc::Rc};

    let mut wrong = Vec::new();
    for repeat in [false, true] {
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default(),
        ).unwrap();
        let sheet = book.host().sheets()[0].id();
        let at = |r, c| CellKey::new(sheet, r, c).unwrap();
        let total = at(1, 6);
        for (r, c, text) in [(1, 1, "Amount"), (2, 1, "2"), (3, 1, "4"), (4, 4, "8"), (1, 6, "=SUBTOTAL(9,D4)")] {
            enter(&mut book, at(r, c), text);
        }
        let run = |book: &mut HostSession, intent| {
            let receipt = book.dispatch(intent);
            assert!(receipt.accepted(), "{receipt:?}");
            while book.has_pending_calculation() { book.advance_calculation(); }
            receipt.deltas
        };
        let hide = || SkinIntent::Command(WorkbookCommand::AxisFormat {
            sheet, rows: true, first: 4, count: 1, size_bits: None, hidden: Some(true),
        });
        if repeat { run(&mut book, hide()); }
        for change in [
            FilterChange::Enable { area: GridArea::new(at(1, 1), at(3, 1)).unwrap() },
            FilterChange::Column {
                column: 1, criteria: Some(FilterCriteria::Values { values: vec!["2".into()], blank: false }),
            },
        ] {
            let revision = book.host().revision().get();
            run(&mut book, SkinIntent::Command(WorkbookCommand::AutoFilter { sheet, revision, change }));
        }
        run(&mut book, SkinIntent::SetCalcMode(CalcMode::Manual));
        assert_eq!(calculated(&book, total).to_bits(), 8f64.to_bits());
        let mirror = Rc::new(RefCell::new(DeltaMirror::default()));
        let sink = Rc::clone(&mirror);
        book.subscribe(Interest::Area(GridArea::cell(total)), Box::new(move |delta| {
            sink.borrow_mut().apply(delta).unwrap();
        })).unwrap();
        let current = |book: &HostSession| {
            let page = project(book.host(), &ProjectionRequest { cells: vec![total] }).unwrap();
            let sent = mirror.borrow();
            let held = sent.cell(total).unwrap();
            let describe = |v: &ProjectedValue| (v.shown().unwrap().as_number().unwrap(), matches!(v, ProjectedValue::Stale(_)));
            (describe(page.cells()[0].value()), describe(held.value()))
        };
        assert_eq!(current(&book), ((8., false), (8., false)));
        let deltas = run(&mut book, hide());
        let (asked, sent) = current(&book);
        println!("repeated={repeat}: {deltas} updates, (amount, stale) asked={asked:?} sent={sent:?}");
        if asked != sent { wrong.push(repeat); }
        run(&mut book, SkinIntent::Recalculate);
        assert_eq!(current(&book), ((0., false), (0., false)));
    }
    assert!(wrong.is_empty(), "subscriber disagrees with a fresh read: repeated={wrong:?}");
}

#[test]
fn named_price() {
    use calc_host::{SheetChange, SkinIntent, WorkbookCommand};
    #[derive(Debug, PartialEq)]
    enum Case { NameFirst, Comment, WestFirst, Fresh, Redirect, BothOpen, SwitchBook }
    use Case::*;

    let results = [NameFirst, Comment, WestFirst, Fresh, Redirect, BothOpen, SwitchBook].map(|case| {
        let (old, [sales, summary]) = if matches!(case, BothOpen | SwitchBook) {
            let [old, sales, summary] = open_books(["old.xlsx", "sales.xlsx", "summary.xlsx"].map(|name| (name, blank_package())));
            run(&old, SkinIntent::EnterCell { at: linked_cell(&old, 0, 1, 1), text: "17".into() });
            (Some(old), [sales, summary])
        } else {
            (None, linked_windows())
        };
        run(&sales, SkinIntent::EnterCell { at: linked_cell(&sales, 0, 1, 1), text: "43".into() });
        run(&sales, SkinIntent::Command(WorkbookCommand::Sheet {
            sheet: None, change: SheetChange::Add { name: "West".into() },
        }));
        let (column, price) = if matches!(case, Fresh | Redirect) { (2, "71") } else { (1, "53") };
        run(&sales, SkinIntent::EnterCell { at: linked_cell(&sales, 1, 1, column), text: price.into() });
        settle(&summary);
        {
            let host = summary.host();
            let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
            let mut commit = edits(host, &port);
            let sheet = Sheet::of(linked_cell(&summary, 0, 1, 1).sheet());
            let cell = |column, text: &str| Change::Model(ModelChange::Enter {
                at: Key(sheet.0, sheet.1, 1, column), text: text.into(), over: true,
            });
            let west = || cell(2, "=[sales.xlsx]West!A1+1");
            let first = "=[sales.xlsx]Sheet1!$A$1";
            let second = "=[sales.xlsx]West!$B$1";
            let name = |change| Change::Model(ModelChange::Name { scope: NameScope::Workbook, change });
            let mut apply = |change| {
                commit(vec![change]).unwrap();
                settle(&summary);
            };
            if case == WestFirst { apply(west()); }
            apply(name(NameChange::Define {
                name: "CurrentPrice".into(),
                formula: match case { Fresh => second, SwitchBook => "=[old.xlsx]Sheet1!$A$1", _ => first }.into(),
                comment: (case == Comment).then(|| "Per unit".into()),
            }));
            apply(cell(1, "=CurrentPrice*3"));
            match case {
                NameFirst | Comment => apply(west()),
                BothOpen | SwitchBook => {
                    apply(west());
                    apply(cell(3, "=A1+B1"));
                }
                WestFirst => (),
                Fresh | Redirect => apply(cell(2, "=A1+17")),
            }
            if matches!(case, Redirect | SwitchBook) {
                let (before, new_price) = if case == Redirect { (129., second) } else { (51., first) };
                let order = linked_cell(&summary, 0, 1, 1);
                assert_eq!(host.read_session(|s| calculated(s, order)).unwrap(), before);
                apply(name(NameChange::SetFormula {
                    name: "CurrentPrice".into(), formula: new_price.into(), comment: None,
                }));
            }
        }
        run(&summary, SkinIntent::Rebuild);
        let mut file = Vec::new();
        summary.host().with_session(SelectionCause::Open, |s| s.save(&Default::default(), &mut file).unwrap());
        drop(summary);
        drop(sales);
        drop(old);
        let mut saved = HostSession::open_named(
            Arc::new(MemorySource::new(file)), &Default::default(), Default::default(), "summary.xlsx",
        ).unwrap();
        assert!(saved.dispatch(SkinIntent::Rebuild).accepted());
        while saved.has_pending_calculation() { saved.advance_calculation(); }
        let [order, other] = [1, 2].map(|column| CellKey::new(saved.host().sheets()[0].id(), 1, column).unwrap());
        assert_eq!(saved.host().shown_formula(order).as_deref(), Some("=CurrentPrice*3"));
        let amounts = [order, other].map(|at| calculated(&saved, at));
        println!("{case:?}: {amounts:?}");
        if matches!(case, BothOpen | SwitchBook) {
            let total = calculated(&saved, CellKey::new(order.sheet(), 1, 3).unwrap());
            println!("{case:?} total: {total}");
            assert_eq!(total.to_bits(), (amounts[0] + amounts[1]).to_bits());
        }
        amounts.map(f64::to_bits)
    });
    let original = [129., 54.].map(f64::to_bits);
    let changed = [213., 230.].map(f64::to_bits);
    assert_eq!(results, [original, original, original, changed, changed, original, original]);
}

#[test]
fn array_link_price() {
    use calc_host::{ArrayFormula, ArrayKind, CellEdit, FormulaText, ProjectedValue, ProjectionRequest, SkinIntent, value::{ExcelText, GridArea}};

    let results = [(false, false), (true, true), (true, false)].map(|(fixed, extra)| {
        let [source, summary] = price_on_rates(true, extra);
        let [d1, d2] = [1, 2].map(|row| linked_cell(&summary, 0, row, 4));
        if fixed {
            run(&summary, SkinIntent::Edit { edits: vec![CellEdit::SetArray {
                array: ArrayFormula::new(GridArea::new(d1, d2).unwrap(), ArrayKind::Legacy),
                formula: FormulaText::new(ExcelText::from_interop_assignment("{1;2}")).unwrap(),
            }] });
        } else {
            run(&summary, SkinIntent::EnterCell { at: d1, text: "=SEQUENCE(2)".into() });
        }
        let price = linked_cell(&source, 1, 3, 4);
        run(&source, SkinIntent::EnterCell { at: price, text: "73".into() });
        let local = linked_cell(&source, 0, 1, 2);
        assert_eq!(source.host().read_session(|s| calculated(s, local)).unwrap(), 146.);
        settle(&summary);
        run(&summary, SkinIntent::Rebuild);
        let files = [1, 2].map(|_| {
            let mut bytes = Vec::new();
            summary.host().with_session(SelectionCause::Open, |s| s.save(&Default::default(), &mut bytes).unwrap());
            settle(&summary);
            bytes
        });
        drop(summary);
        drop(source);
        let orders = files.map(|file| {
            let mut saved = HostSession::open_named(
                Arc::new(MemorySource::new(file)), &Default::default(), Default::default(), "summary.xlsx",
            ).unwrap();
            assert!(saved.dispatch(SkinIntent::Rebuild).accepted());
            while saved.has_pending_calculation() { saved.advance_calculation(); }
            let cell = |row, column| CellKey::new(saved.host().sheets()[0].id(), row, column).unwrap();
            assert_eq!([1, 2].map(|r| calculated(&saved, cell(r, 4))), [1., 2.]);
            let at = cell(1, 1);
            assert_eq!(saved.host().shown_formula(at).as_deref(), Some("=[sales.xlsx]Rates!D3*2"));
            let page = calc_host::project(saved.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
            match page.cells()[0].value() {
                ProjectedValue::Calculated { value, .. } => value.as_number(),
                ProjectedValue::NotModeled { refusal, .. } => { println!("{refusal:?}"); None }
                other => panic!("expected a calculated order, got {other:?}"),
            }
        });
        println!("Fixed array={fixed}, extra link={extra}, orders: {orders:?}");
        orders.map(|v| v.map(f64::to_bits))
    });
    assert_eq!(results, [[Some(146f64.to_bits()); 2]; 3]);
}

#[test]
fn copied_bird_count() {
    use calc_host::SkinIntent;
    let totals = ["Nests", "Birds"].map(|tab| {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let mut change = |op| commit(vec![Change::Model(op)]).unwrap();
        let key = |s: Sheet, row, col| Key(s.0, s.1, row, col);
        let put = |at, text: &str| ModelChange::Enter { at, text: text.into(), over: false };
        let tab_at = |i: usize| host.with_session(SelectionCause::Open, |b| Sheet::of(b.host().sheets()[i].id()));
        change(ModelChange::InsertWorksheetAfter { after: sheet });
        let other = tab_at(1);
        change(ModelChange::RenameSheet { sheet: other, name: tab.into() });
        change(put(key(other, 1, 1), "100"));
        change(put(key(sheet, 1, 1), "Count"));
        change(put(key(sheet, 2, 1), "7"));
        change(ModelChange::CreateTable {
            selected: Area(key(sheet, 1, 1), key(sheet, 2, 1)), headers: true, style: None, name: Some("Birds".into()),
        });
        change(put(key(sheet, 1, 3), &format!("=SUM(Birds[Count])+{tab}!A1")));
        change(put(key(sheet, 2, 3), "=SUM(Birds[Count])"));
        change(ModelChange::CopySheet { sheet, before: None });

        let read = |b: &HostSession, count: f64, original: f64| {
            let cell = |i: usize, row| CellKey::new(b.host().sheets()[i].id(), row, 3).unwrap();
            assert_eq!(calculated(b, cell(0, 1)), original);
            assert_eq!(calculated(b, cell(2, 2)), count);
            let total = calculated(b, cell(2, 1));
            println!("{tab}: original {original}, copy count {count}, {:?} gives {total}", b.host().shown_formula(cell(2, 1)));
            total.to_bits()
        };
        let live = |count| host.with_session(SelectionCause::Open, |b| read(b, count, 107.));
        assert_eq!(live(7.), 107f64.to_bits());
        change(put(key(tab_at(2), 2, 1), "29"));
        let edited = live(29.);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(live(7.), 107f64.to_bits());
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        let redone = live(29.);

        let mut bytes = Vec::new();
        host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
        let mut opened = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
        assert!(opened.dispatch(SkinIntent::Rebuild).accepted());
        while opened.has_pending_calculation() { opened.advance_calculation(); }
        let reopened = read(&opened, 29., 107.);
        let source = CellKey::new(opened.host().sheets()[0].id(), 2, 1).unwrap();
        enter(&mut opened, source, "41");
        [edited, redone, reopened, read(&opened, 29., 141.)]
    });
    assert_eq!(totals, [[129f64.to_bits(); 4]; 2]);
}

#[test]
fn pasted_bird_column() {
    let totals = ["Nests", "Birds"].map(|tab| {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let mut change = |op| commit(vec![Change::Model(op)]).unwrap();
        let at = |row, col| Key(sheet.0, sheet.1, row, col);
        let put = |at, text: &str| ModelChange::Enter { at, text: text.into(), over: false };
        change(ModelChange::InsertWorksheetAfter { after: sheet });
        let other = host.with_session(SelectionCause::Open, |b| Sheet::of(b.host().sheets()[1].id()));
        change(ModelChange::RenameSheet { sheet: other, name: tab.into() });
        change(put(Key(other.0, other.1, 1, 1), "100"));
        change(put(at(1, 1), "Count"));
        change(put(at(1, 2), "Observed"));
        change(put(at(2, 1), "7"));
        let from = Area(at(1, 1), at(2, 2));
        change(ModelChange::CreateTable { selected: from, headers: true, style: None, name: Some("Birds".into()) });
        change(put(at(2, 2), &format!("=SUM(Birds[Count])+{tab}!$A$1")));
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CopyCells { workbook, copy: 1, from }).unwrap();
        change(ModelChange::PasteCopied {
            copy: 1, to: Area(at(1, 4), at(1, 4)),
            contents: PasteContents::Special { part: PastePart::All, transpose: false, skip_blanks: false, arithmetic: None },
        });

        let mut bytes = Vec::new();
        host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
        let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
        assert!(book.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while book.has_pending_calculation() { book.advance_calculation(); }
        let id = book.host().sheets()[0].id();
        let cell = |row, col| CellKey::new(id, row, col).unwrap();
        let pair = |b: &HostSession| [2, 3].map(|r| calculated(b, cell(r, 5)));
        assert_eq!(calculated(&book, cell(2, 5)), 107.);
        enter(&mut book, cell(3, 4), "13");
        let grown = pair(&book);
        enter(&mut book, cell(2, 1), "41");
        assert_eq!(calculated(&book, cell(2, 2)), 141.);
        let after = pair(&book);
        println!("{tab}: E3 {:?}, E2:E3 {grown:?}, after editing A2 {after:?}", book.host().shown_formula(cell(3, 5)));
        [grown, after]
    });
    assert_eq!(totals, [[[120.; 2]; 2]; 2]);
}

// The last assertion is a prediction pending Excel. See ../excel-questions/midnight-filter.md.
#[test]
fn midnight_filter() {
    use calc_skin::query::Query;

    let results = ["46022.999994", "46022.999997"].map(|late| {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let mut commit = edits(&host, &port);
        let mut change = |op| commit(vec![Change::Model(op)]).unwrap();
        for (r, c, text) in [
            (1, 1, "Seen"), (1, 2, "Count"), (2, 1, "46022"), (2, 2, "1"),
            (3, 1, "46022.5"), (3, 2, "2"), (4, 1, late), (4, 2, "7"),
            (1, 4, "=SUBTOTAL(109,B2:B4)"),
        ] {
            change(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        }
        change(ModelChange::FormatCells {
            areas: vec![Area(at(2, 1), at(4, 1))],
            format: Box::new(CellFormatting {
                number_format: Some("yyyy-mm-dd hh:mm:ss.000".into()), ..Default::default()
            }),
        });
        change(ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(4, 2)) });
        let list = query::ColumnEntries { at: at(1, 1), use_validation: true };
        let menu = query::ColumnEntries::decode(port.ask(list.request(), BUDGET).unwrap()).unwrap().body.filter.unwrap();
        let values: Vec<_> = menu.values.iter().zip(&menu.dates)
            .filter(|(_, date)| date.starts_with(&[2025, 12, 31, 0]))
            .map(|(item, _)| item.0.clone()).collect();
        assert_eq!(values.len(), 1);
        let read = |h: &SkinHost| {
            let (sheet, total) = h.with_session(SelectionCause::Open, |book| {
                let id = book.host().sheets()[0].id();
                (Sheet::of(id), calculated(book, CellKey::new(id, 1, 4).unwrap()))
            });
            let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
            let rows = query::Geometry::decode(p.ask(query::Geometry { sheet }.request(), BUDGET).unwrap()).unwrap().body.rows;
            (rows.into_iter().filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>(), total)
        };
        let all = read(&host);
        assert_eq!(all, (vec![], 10.));
        change(ModelChange::SetColumnFilter { at: at(1, 1), values, blank: false, clear: false });
        let filtered = read(&host);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), all);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), filtered);

        let mut bytes = Vec::new();
        host.with_session(SelectionCause::Open, |book| book.save_copy(&Default::default(), &mut bytes).unwrap());
        let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
        assert!(book.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while book.has_pending_calculation() { book.advance_calculation(); }
        let id = Sheet::of(book.host().sheets()[0].id());
        let reopened = SkinHost::new(book);
        assert_eq!(read(&reopened), filtered);
        let p = reopened.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        edits(&reopened, &p)(vec![Change::Model(ModelChange::ReapplyFilter { at: Key(id.0, id.1, 1, 1) })]).unwrap();
        assert_eq!(read(&reopened), filtered);
        println!("A4={late}, hours {:?}, hidden rows and subtotal {filtered:?}", menu.dates);
        filtered
    });
    assert_eq!(results, [(vec![3, 4], 1.), (vec![3, 4], 1.)]);
}

#[test]
fn chart_after_row_insert() {
    let connect = |host: &SkinHost| host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let save = |host: &SkinHost| {
        let mut bytes = Vec::new();
        host.with_session(SelectionCause::Open, |book| book.save_copy(&Default::default(), &mut bytes).unwrap());
        bytes
    };
    let open = |bytes| {
        let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
        assert!(book.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while book.has_pending_calculation() { book.advance_calculation(); }
        SkinHost::new(book)
    };
    let read = |host: &SkinHost| host.with_session(SelectionCause::Open, |book| {
        let id = book.host().sheets()[0].id();
        let last = book.host().model().definitions().tables()[0].area.last().row();
        let total = calculated(book, CellKey::new(id, 1, 3).unwrap());
        let points = book.host().charts(id).0[0].plots[0].series[0].values.clone();
        (last, total, points)
    });
    let results = [false, true].map(|shrink| {
        let (host, sheet) = blank();
        let port = connect(&host);
        let mut commit = edits(&host, &port);
        let mut change = |op| commit(vec![Change::Model(op)]).unwrap();
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| ModelChange::Enter { at: at(r, c), text: text.into(), over: false };
        change(put(1, 1, "Count"));
        change(put(2, 1, "7"));
        change(put(3, 1, "13"));
        if shrink { change(put(4, 1, "43")); }
        let selected = Area(at(1, 1), at(if shrink { 4 } else { 3 }, 1));
        change(ModelChange::CreateTable { selected, headers: true, style: None, name: Some("Birds".into()) });
        change(put(1, 3, "=SUM(Birds[Count])"));
        change(ModelChange::InsertChart { selected, chart: ChartChoice::Column, shown: Area(at(5, 3), at(30, 16)), by_rows: None });
        let bytes = save(&host);
        [false, true].map(|insert_first| {
            let host = open(bytes.clone());
            let port = connect(&host);
            let mut commit = edits(&host, &port);
            let insert = ModelChange::InsertCells { selected: Area(at(50, 1), at(50, 1)), shift: InsertShift::EntireRow };
            let resize = if shrink {
                ModelChange::ChangeTable { at: at(1, 1), change: TableEdit::Resize(Area(at(1, 1), at(3, 1))) }
            } else {
                put(4, 1, "43")
            };
            for op in if insert_first { [insert, resize] } else { [resize, insert] } {
                commit(vec![Change::Model(op)]).unwrap();
            }
            let after = read(&host);
            assert_eq!(read(&open(save(&host))), after);
            println!("shrink={shrink} insert_first={insert_first}: (last row, sum, points) = {after:?}");
            after
        })
    });
    let grown = (4, 63., vec![Some(7.), Some(13.), Some(43.)]);
    let shortened = (3, 20., vec![Some(7.), Some(13.)]);
    assert_eq!(results, [[grown.clone(), grown], [shortened.clone(), shortened]]);
}

#[test]
fn sum_after_spill_exchange() {
    use calc_host::{ProjectedValue, ProjectionRequest, SkinIntent};
    let read = |book: &HostSession| {
        let id = book.host().sheets()[0].id();
        let cells = [2, 5, 6].map(|col| CellKey::new(id, 2, col).unwrap());
        let page = calc_host::project(book.host(), &ProjectionRequest { cells: cells.to_vec() }).unwrap();
        assert_eq!(book.host().shown_formula(cells[2]).as_deref(), Some("=B2+E2"));
        let number = |i: usize| page.cells()[i].value().shown().unwrap().as_number().unwrap();
        let ProjectedValue::Calculated { calculation, .. } = page.cells()[2].value() else {
            panic!("No calculation record for F2");
        };
        (number(0), number(1), number(2), calculation.held_by_circular_rule())
    };
    let results = ["100", "A2"].map(|start| {
        [true, false].map(|extra_first| {
            let (host, sheet) = blank();
            let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
            let mut commit = edits(&host, &port);
            let mut put = |r, c, text: &str| {
                let at = Key(sheet.0, sheet.1, r, c);
                commit(vec![Change::Model(ModelChange::Enter { at, text: text.into(), over: false })]).unwrap();
            };
            put(1, 4, "2");
            put(2, 5, "7");
            put(2, 1, "=SEQUENCE(1,3-D1,100)");
            put(1, 2, &format!("=SEQUENCE(D1,1,{start})"));
            put(2, 6, "=B2+E2");
            let live = || host.with_session(SelectionCause::Open, |book| read(book));
            assert_eq!(live(), (101., 7., 108., false));
            if extra_first { put(2, 5, "47"); }
            put(1, 4, "1");
            if !extra_first { put(2, 5, "47"); }
            let final_cells = live();
            let mut bytes = Vec::new();
            host.with_session(SelectionCause::Open, |book| book.save_copy(&Default::default(), &mut bytes).unwrap());
            let mut back = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
            assert!(back.dispatch(SkinIntent::Rebuild).accepted());
            while back.has_pending_calculation() { back.advance_calculation(); }
            let reopened = read(&back);
            println!("start={start} E2 first={extra_first}: (B2, E2, F2, held) {final_cells:?}, reopened {reopened:?}");
            [final_cells, reopened]
        })
    });
    assert_eq!(results, [[[(101., 47., 148., false); 2]; 2]; 2]);
}

#[test]
fn fixed_array_convergence() {
    use calc_skin::query::Query;

    let results = [true, false].map(|read_last| {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let mut change = |edit| commit(vec![Change::Model(edit)]).unwrap();
        let key = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |c, text: &str| ModelChange::Enter { at: key(1, c), text: text.into(), over: false };
        change(ModelChange::Iteration(IterationChoice {
            enabled: true, max_iterations: 5, max_change_bits: 0.5f64.to_bits(),
        }));
        change(put(1, "0"));
        change(ModelChange::EnterLegacyArray {
            area: Area(key(1, 2), key(3, 2)),
            text: "=IF(A1,B1:B3+{0;1;-1},{10;20;30})".into(),
        });
        change(put(6, "=SUM(B1:B3)"));
        if read_last { change(put(7, "=B3")); }
        let read = || host.with_session(SelectionCause::Open, |book| {
            let id = book.host().sheets()[0].id();
            let value = |r, c| calculated(book, CellKey::new(id, r, c).unwrap());
            assert_eq!(value(1, 6), 60.);
            if read_last { assert_eq!(value(1, 7), value(3, 2)); }
            [1, 2, 3].map(|r| value(r, 2))
        });
        assert_eq!(read(), [10., 20., 30.]);
        change(put(1, "1"));
        [false, true].map(|again| {
            if again {
                port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
                while host.advance() {}
            }
            let answer = query::CalcIteration::decode(port.ask(query::CalcIteration.request(), BUDGET).unwrap()).unwrap();
            let Evidence::Observed { body, at, .. } = answer.body else { panic!("No iteration report") };
            assert_eq!(at.calc, answer.stamp.calc);
            assert_eq!(body.max_change_bits, 0.5f64.to_bits());
            let result = (read(), body.passes, body.stop, body.residual_bits.map(f64::from_bits));
            println!("G1 reads B3: {read_last}, calculation {}: {result:?}", at.calc.0);
            result
        })
    });
    // Moving one unit from B3 to B2 changes both cells by more than 0.5 on every pass.
    let expected = [[10., 25., 25.], [10., 30., 20.]].map(|cells| (cells, 5, IterationStop::MaximumIterations, Some(1.)));
    assert_eq!(results, [expected; 2]);
}

#[test]
fn pasted_scan_result() {
    let open = |bytes| {
        let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
        assert!(book.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while book.has_pending_calculation() { book.advance_calculation(); }
        book
    };
    let results = ["plus", "sumforce", "sum"].map(|case| {
        let file = format!("crates/calc-host/tests/fixtures/engine/ms-rollgrid-{case}/book.xlsx");
        let book = open(std::fs::read(file).unwrap());
        let sheet = Sheet::of(book.host().sheets()[0].id());
        let host = SkinHost::new(book);
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let key = |r, c| Key(sheet.0, sheet.1, r, c);
        let input = |text: &str| Change::Model(ModelChange::Enter { at: key(1, 1), text: text.into(), over: false });
        let cell = |b: &HostSession, r, c| CellKey::new(b.host().sheets()[0].id(), r, c).unwrap();
        let pair = |b: &HostSession| [calculated(b, cell(b, 2, 4)), calculated(b, cell(b, 1, 6))];
        let live = || host.with_session(SelectionCause::Open, |b| pair(b));
        assert_eq!(live(), [9., 9.]);
        commit(vec![input("=\"7\"")]).unwrap();
        let [scan, reduce] = live();
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        let one = |c| Area(key(2, c), key(2, c));
        port.run(Operation::CopyCells { workbook, copy: 1, from: one(4) }).unwrap();
        commit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: one(8),
            contents: PasteContents::Special { part: PastePart::Values, transpose: false, skip_blanks: false, arithmetic: None },
        })]).unwrap();
        let pasted = |b: &HostSession| {
            let page = calc_host::project(b.host(), &calc_host::ProjectionRequest { cells: vec![cell(b, 2, 8)] }).unwrap();
            let calc_host::ProjectedValue::Literal(value) = page.cells()[0].value() else { panic!("Expected a number in H2") };
            value.as_number().unwrap()
        };
        assert_eq!(host.with_session(SelectionCause::Open, |b| pasted(b)), scan);
        commit(vec![input("7")]).unwrap();
        assert_eq!(live(), [9., 9.]);
        let mut bytes = Vec::new();
        host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
        let back = open(bytes);
        assert_eq!(pair(&back), [9., 9.]);
        let saved = pasted(&back);
        assert_eq!(saved, scan);
        println!("{case}: text input gave SCAN {scan}, REDUCE {reduce}; reopened with numeric input: D2 9, H2 {saved}");
        [scan, reduce, saved]
    });
    // The recordings give 9 for SCAN in all three books, but 2 for REDUCE on the plain range with SUM.
    assert_eq!(results, [[9., 9., 9.], [9., 9., 9.], [9., 2., 9.]]);
}

// Four counts, one line. Compare the same hidden row and the same dates in different places.
#[derive(Clone, Copy, Debug)]
enum HideBy { Hand, Filter, Group }

fn bird_sparkline(dates: Option<u32>, by: HideBy) -> Sparkline {
    use calc_skin::query::Query;
    let (host, sheet) = blank();
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let port = connect(&host);
    let mut commit = edits(&host, &port);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    let mut data = vec![put(1, 1, "Count"), put(1, 4, "=SUBTOTAL(109,A2:A5)")];
    for (i, (count, day)) in [("8", "45658"), ("97", "45660"), ("19", "45664"), ("23", "45666")].into_iter().enumerate() {
        data.push(put(2 + i as u32, 1, count));
        if let Some(first) = dates { data.push(put(first + i as u32, 2, day)); }
    }
    commit(data).unwrap();
    let mut change = |op| commit(vec![Change::Model(op)]).unwrap();
    let cells = Area(at(1, 6), at(1, 6));
    change(ModelChange::InsertSparklines { data: Area(at(2, 1), at(5, 1)), cells, kind: SparklineKind::Line });
    if let Some(first) = dates {
        change(ModelChange::EditSparklines {
            active: cells.0, selected: vec![cells], change: SparklineEdit::Dates(format!("B{first}:B{}", first + 3)),
        });
    }
    match by {
        HideBy::Hand => (),
        HideBy::Filter => change(ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(5, 1)) }),
        HideBy::Group => change(ModelChange::GroupBands { sheet, rows: true, first: 3, last: 3, group: true }),
    }
    let read = |h: &SkinHost, hidden: bool| {
        let (sheet, total) = h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            (Sheet::of(id), calculated(b, CellKey::new(id, 1, 4).unwrap()))
        });
        let p = connect(h);
        let rows = query::Geometry::decode(p.ask(query::Geometry { sheet }.request(), BUDGET).unwrap()).unwrap().body.rows;
        assert_eq!(rows.iter().filter(|r| r.2).map(|r| r.0).collect::<Vec<_>>(), if hidden { vec![3] } else { vec![] });
        assert_eq!(total, if hidden { 50. } else { 147. });
        let key = Key(sheet.0, sheet.1, 1, 6);
        let line = |window: CellWindow| window.cells.into_iter().find(|c| c.at == key).unwrap().mark.unwrap().sparkline.unwrap();
        let area = query::Cells { interest: Interest::Area(Area(key, key)) };
        let cell = line(query::Cells::decode(p.ask(area.request(), BUDGET).unwrap()).unwrap().body);
        let print = query::PrintPreviewOf::decode(p.ask(query::PrintPreviewOf { sheet }.request(), BUDGET).unwrap()).unwrap();
        assert_eq!(cell, line(print.body.cells));
        assert!(!cell.hidden_data);
        *cell
    };
    let original = read(&host, false);
    assert_eq!(original.values, [8., 97., 19., 23.].map(Some));
    if dates.is_some() { assert_eq!(original.positions, [0., 0.25, 0.75, 1.].map(Some)); }
    change(match by {
        HideBy::Hand => ModelChange::SetRowsHidden { sheet, bands: vec![(3, 3)], hidden: true },
        HideBy::Filter => ModelChange::SetColumnFilter { at: at(1, 1), values: ["8", "19", "23"].map(String::from).to_vec(), blank: false, clear: false },
        HideBy::Group => ModelChange::OutlineDetail { sheet, rows: true, first: 3, last: 3, show: false },
    });
    let hidden = read(&host, true);
    port.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!(read(&host, false), original);
    port.run(Operation::Redo).unwrap();
    while host.advance() {}
    assert_eq!(read(&host, true), hidden);
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
    let mut back = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
    assert!(back.dispatch(calc_host::SkinIntent::Rebuild).accepted());
    while back.has_pending_calculation() { back.advance_calculation(); }
    let groups = back.host().sparklines(back.host().sheets()[0].id());
    println!("date row {dates:?}, {by:?}, row 3 hidden, total 50: {:?}, positions {:?}", groups[0].1[0], hidden.positions);
    assert_eq!(read(&SkinHost::new(back), true), hidden);
    hidden
}

#[test]
fn sparkline_dates_after_hide() {
    let beside = bird_sparkline(Some(2), HideBy::Hand);
    let below = bird_sparkline(Some(8), HideBy::Hand);
    assert_eq!(beside.values, [8., 19., 23.].map(Some));
    assert_eq!(below.values, beside.values);
    assert_eq!(beside.positions, [0., 0.75, 1.].map(Some));
    assert_eq!(below.positions, beside.positions);
}

#[test]
fn sparkline_after_filter() {
    let by_hand = bird_sparkline(None, HideBy::Hand);
    let filtered = bird_sparkline(None, HideBy::Filter);
    assert_eq!(by_hand.values, [8., 19., 23.].map(Some));
    assert_eq!(by_hand.max, 23.);
    assert_eq!((filtered.values, filtered.max), (by_hand.values, by_hand.max));
}

#[test]
fn sparkline_after_collapse() {
    let collapsed = bird_sparkline(None, HideBy::Group);
    assert_eq!((collapsed.values, collapsed.max), (vec![Some(8.), Some(19.), Some(23.)], 23.));
}

fn survey_filter(h: &SkinHost, sheet: Sheet) -> (Vec<(String, bool)>, Vec<u32>, f64) {
    use calc_skin::query::Query;
    let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let q = query::ColumnEntries { at: Key(sheet.0, sheet.1, 1, 1), use_validation: true };
    let choices = query::ColumnEntries::decode(p.ask(q.request(), BUDGET).unwrap()).unwrap().body.filter.unwrap();
    let geometry = query::Geometry::decode(p.ask(query::Geometry { sheet }.request(), BUDGET).unwrap()).unwrap().body;
    let shown = (2..=4).filter(|r| !geometry.rows.iter().any(|row| row.0 == *r && row.2)).collect::<Vec<_>>();
    let total = h.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 4).unwrap()));
    assert_eq!(total, shown.iter().map(|&r| [11., 29., 53.][r as usize - 2]).sum::<f64>());
    (choices.values, shown, total)
}

fn reopen_survey(host: &SkinHost) -> SkinHost {
    let mut bytes = Vec::new();
    host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
    let mut back = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
    assert!(back.dispatch(calc_host::SkinIntent::Rebuild).accepted());
    while back.has_pending_calculation() { back.advance_calculation(); }
    SkinHost::new(back)
}

// An arrow can combine equal codes in one choice. If it offers two boxes, either tick must stick.
#[test]
fn filter_code_ticks() {
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut selections = Vec::new();
    for code in ["=\"07\"", "=7", "=\"7\""] {
        let (host, sheet) = blank();
        let port = connect(&host);
        let mut commit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let mut data = Vec::new();
        for (r, a, b) in [(1, "Code", "Birds"), (2, "7", "11"), (3, code, "29"), (4, "Pine", "53")] {
            for (c, text) in [(1, a), (2, b)] {
                data.push(Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false }));
            }
        }
        data.push(Change::Model(ModelChange::Enter { at: at(1, 4), text: "=SUBTOTAL(109,B2:B4)".into(), over: false }));
        commit(data).unwrap();
        commit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(4, 2)) })]).unwrap();
        let read = |h: &SkinHost| survey_filter(h, sheet);
        let original = read(&host);
        assert_eq!(original.2, 93.);
        for (index, (value, _)) in original.0.iter().enumerate().filter(|(_, item)| item.0 != "Pine") {
            commit(vec![Change::Model(ModelChange::SetColumnFilter {
                at: at(1, 1), values: vec![value.clone()], blank: false, clear: false,
            })]).unwrap();
            let filtered = read(&host);
            println!("A3 {code}, chose index {index} in {:?}, got {filtered:?}", original.0);
            if code == "=\"07\"" { assert_eq!(filtered.2, if value == "7" { 11. } else { 29. }); }
            if code == "=7" { assert_eq!(filtered.2, 40.); }
            let selected = filtered.0.iter().enumerate().filter_map(|(i, item)| item.1.then_some(i)).collect::<Vec<_>>();
            selections.push((index, selected));
            port.run(Operation::Undo).unwrap();
            while host.advance() {}
            assert_eq!(read(&host), original);
            port.run(Operation::Redo).unwrap();
            while host.advance() {}
            assert_eq!(read(&host), filtered);
            assert_eq!(read(&reopen_survey(&host)), filtered);
            port.run(Operation::Undo).unwrap();
            while host.advance() {}
            assert_eq!(read(&host), original);
        }
    }
    for (chosen, checked) in selections { assert_eq!(checked, [chosen]); }
}

// A search found only the text Wed. Does confirming the same list make Monday pass too?
#[test]
fn filter_wednesday() {
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    for last in ["46021", "46023"] {
        let (host, sheet) = blank();
        let port = connect(&host);
        let mut commit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let read = |h: &SkinHost| survey_filter(h, sheet);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        commit(vec![
            put(1, 1, "Seen"), put(1, 2, "Birds"), put(1, 4, "=SUBTOTAL(109,B2:B4)"),
            put(2, 1, "46022"), put(2, 2, "11"), put(3, 1, "=\"Wed\""), put(3, 2, "29"),
            put(4, 1, last), put(4, 2, "53"),
        ]).unwrap();
        commit(vec![Change::Model(ModelChange::FormatCells {
            areas: vec![Area(at(2, 1), at(2, 1)), Area(at(4, 1), at(4, 1))],
            format: Box::new(CellFormatting { number_format: Some("ddd".into()), ..Default::default() }),
        })]).unwrap();
        commit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(4, 2)) })]).unwrap();
        let choose = |values| Change::Model(ModelChange::SetColumnFilter { at: at(1, 1), values, blank: false, clear: false });
        let original = read(&host);
        assert_eq!(original.2, 93.);
        let found: Vec<_> = original.0.into_iter().filter_map(|(v, _)| (v == "Wed").then_some(v)).collect();
        assert_eq!(found, ["Wed"]);
        commit(vec![choose(found)]).unwrap();
        let filtered = read(&host);
        let results = [false, true].map(|confirm| {
            let copy = reopen_survey(&host);
            let before = read(&copy);
            assert_eq!(before, filtered);
            if confirm {
                let p = connect(&copy);
                let values = before.0.into_iter().filter_map(|(v, tick)| tick.then_some(v)).collect();
                edits(&copy, &p)(vec![choose(values)]).unwrap();
            }
            let h = reopen_survey(&copy);
            assert_eq!(read(&h), filtered);
            let p = connect(&h);
            let mut edit = edits(&h, &p);
            edit(vec![put(2, 1, "46020")]).unwrap();
            let changed = read(&h);
            p.run(Operation::Undo).unwrap();
            while h.advance() {}
            assert_eq!(read(&h), filtered);
            p.run(Operation::Redo).unwrap();
            while h.advance() {}
            assert_eq!(read(&h), changed);
            edit(vec![Change::Model(ModelChange::ReapplyFilter { at: at(1, 1) })]).unwrap();
            let result = read(&h);
            assert_eq!(read(&reopen_survey(&h)), result);
            println!("A4={last}, confirm={confirm}, after search {filtered:?}, after Monday and Reapply {result:?}");
            result.2
        });
        assert_eq!(results, [29., 29.]);
    }
}

// Reapplying the last sort without editing either row should leave the first sighting first.
// Test a custom list on both a table and a range with filter arrows.
fn reapply_sites(sites: &[&str]) {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut differences = Vec::new();
    for table in [true, false] {
        for &site in sites {
            let (host, sheet) = blank();
            let port = connect(&host);
            let mut commit = edits(&host, &port);
            let at = |r, c| Key(sheet.0, sheet.1, r, c);
            let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
            commit(vec![
                put(1, 1, "Site"), put(1, 2, "Birds"), put(1, 4, "=B2+0"),
                put(2, 1, "Hill"), put(2, 2, "11"), put(3, 1, site), put(3, 2, "29"),
            ]).unwrap();
            let selected = Area(at(1, 1), at(3, 2));
            commit(vec![Change::Model(if table {
                ModelChange::CreateTable { selected, headers: true, style: None, name: Some("Sightings".into()) }
            } else {
                ModelChange::ToggleAutoFilter { selected }
            })]).unwrap();
            commit(vec![Change::Model(ModelChange::SortRows {
                selected, keys: vec![RowSort { column: 0, descending: false }], header: true,
                case_sensitive: false, orders: vec![vec![site.into(), "Hill".into()]],
            })]).unwrap();
            let read = |h: &SkinHost| {
                let q = query::Cells { interest: Interest::Area(Area(at(2, 1), at(3, 1))) };
                let cells = query::Cells::decode(connect(h).ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
                let sites = [2, 3].map(|r| cells.iter().find(|c| c.at == at(r, 1)).unwrap().input.clone());
                let first = h.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 4).unwrap()));
                (sites, first)
            };
            let sorted = ([site.to_owned(), "Hill".to_owned()], 29.);
            let back = reopen_survey(&host);
            for (reopened, h) in [(false, &host), (true, &back)] {
                assert_eq!(read(h), sorted);
                let p = connect(h);
                edits(h, &p)(vec![Change::Model(ModelChange::ReapplyFilter { at: at(1, 1) })]).unwrap();
                let after = read(h);
                println!("table={table} reopened={reopened} sorted={sorted:?} reapplied={after:?}");
                assert_eq!(read(&reopen_survey(h)), after);
                if after != sorted { differences.push((table, site, reopened, after)); }
            }
        }
    }
    assert!(differences.is_empty(), "Reapply changed the order: {differences:?}");
}

// Reapply grows the range. Its filter and its sort must agree on where the total is.
#[test]
fn appended_subtotal() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut totals = Vec::new();
    for extend_first in [true, false] {
        let (host, sheet) = blank();
        let port = connect(&host);
        let mut commit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        commit(vec![
            put(5, 1, "Site"), put(5, 2, "Birds"), put(6, 1, "Hill"), put(6, 2, "11"),
            put(7, 1, "Hill"), put(7, 2, "29"), put(8, 1, "Pine"), put(8, 2, "13"),
        ]).unwrap();
        let selected = Area(at(5, 1), at(8, 2));
        commit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected })]).unwrap();
        let hill = || Change::Model(ModelChange::SetColumnFilter {
            at: at(5, 1), values: vec!["Hill".into()], blank: false, clear: false,
        });
        commit(vec![hill()]).unwrap();
        commit(vec![Change::Model(ModelChange::SortRows {
            selected, keys: vec![RowSort { column: 1, descending: true }], header: true,
            case_sensitive: false, orders: vec![],
        })]).unwrap();
        commit(vec![put(9, 1, "Total")]).unwrap();
        commit(vec![put(9, 2, "=SUBTOTAL(9,B6:B8)")]).unwrap();
        if extend_first { commit(vec![hill()]).unwrap(); }
        let read = |h: &SkinHost| {
            let q = query::Cells { interest: Interest::Area(Area(at(6, 1), at(9, 1))) };
            let cells = query::Cells::decode(connect(h).ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
            let row = cells.iter().find(|c| c.input == "Total").unwrap().at.2;
            h.with_session(SelectionCause::Open, |b| {
                let id = b.host().sheets()[0].id();
                let filter = b.host().model().definitions().auto_filter(id).unwrap();
                assert_eq!(filter.filtered_rows.iter().copied().collect::<Vec<_>>(), [8]);
                let key = CellKey::new(id, row, 2).unwrap();
                (filter.area.last().row(), row, b.host().shown_formula(key).unwrap(), calculated(b, key))
            })
        };
        let back = reopen_survey(&host);
        for (reopened, h) in [(false, &host), (true, &back)] {
            let p = connect(h);
            let before = read(h);
            assert_eq!(before, (if extend_first { 9 } else { 8 }, 9, "=SUBTOTAL(9,B6:B8)".into(), 40.));
            edits(h, &p)(vec![Change::Model(ModelChange::ReapplyFilter { at: at(5, 1) })]).unwrap();
            let after = read(h);
            println!("extend_first={extend_first} reopened={reopened} {before:?} -> {after:?}");
            assert_eq!(read(&reopen_survey(h)), after);
            if after != before {
                p.run(Operation::Undo).unwrap();
                while h.advance() {}
                assert_eq!(read(h), before);
                p.run(Operation::Redo).unwrap();
                while h.advance() {}
                assert_eq!(read(h), after);
            }
            totals.push(after);
        }
    }
    assert_eq!(totals, vec![(9, 9, "=SUBTOTAL(9,B6:B8)".into(), 40.); 4]);
}

// A table takes over the original filter range, not rows the filter reached below it.
#[test]
fn saved_filter_range() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut pairs = Vec::new();
    for last in [3, 2] {
        let (host, sheet) = blank();
        let port = connect(&host);
        let mut commit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        commit(vec![
            put(1, 1, "Site"), put(1, 2, "Birds"), put(1, 4, "=SUBTOTAL(109,B2:B3)"),
            put(2, 1, "Hill"), put(2, 2, "11"), put(3, 1, "Pine"), put(3, 2, "29"),
        ]).unwrap();
        let range = |r| Area(at(1, 1), at(r, 2));
        commit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: range(last) })]).unwrap();
        let read = |h: &SkinHost| {
            let p = connect(h);
            let q = query::ColumnEntries { at: at(1, 1), use_validation: true };
            let choices = query::ColumnEntries::decode(p.ask(q.request(), BUDGET).unwrap()).unwrap().body.filter.unwrap();
            let rows = query::Geometry::decode(p.ask(query::Geometry { sheet }.request(), BUDGET).unwrap()).unwrap().body.rows;
            let hidden = rows.into_iter().filter(|row| row.2).map(|row| row.0).collect::<Vec<_>>();
            let subtotal = h.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 4).unwrap()));
            (choices.values, hidden, subtotal)
        };
        let both = (vec![("Hill".into(), true), ("Pine".into(), true)], vec![], 40.);
        let hill = (vec![("Hill".into(), true), ("Pine".into(), false)], vec![3], 11.);
        assert_eq!(read(&host), both);
        commit(vec![Change::Model(ModelChange::SetColumnFilter {
            at: at(1, 1), values: vec!["Hill".into()], blank: false, clear: false,
        })]).unwrap();
        let back = reopen_survey(&host);
        let pair = [&host, &back].map(|h| {
            assert_eq!(read(h), hill);
            let p = connect(h);
            edits(h, &p)(vec![Change::Model(ModelChange::CreateTable {
                selected: range(3), headers: true, style: None, name: None,
            })]).unwrap();
            let table = read(h);
            assert_eq!(read(&reopen_survey(h)), table);
            p.run(Operation::Undo).unwrap();
            while h.advance() {}
            assert_eq!(read(h), hill);
            p.run(Operation::Redo).unwrap();
            while h.advance() {}
            assert_eq!(read(h), table);
            table
        });
        println!("Filter A1:B{last}, then table A1:B3: live and reopened {pair:?}");
        assert_eq!(pair[0], if last == 3 { hill } else { both });
        pairs.push(pair);
    }
    for [live, reopened] in pairs { assert_eq!(live, reopened); }
}

// A fill offered by the arrow must work on the same rows as its list of values.
#[test]
fn filter_extra_color() {
    use calc_skin::query::Query;
    let (host, sheet) = blank();
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut commit = edits(&host, &port);
    let at = |r| Key(sheet.0, sheet.1, r, 1);
    let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
    commit(vec![
        put(at(1), "Birds"), put(at(2), "11"), put(at(3), "29"),
        put(Key(sheet.0, sheet.1, 1, 3), "=SUBTOTAL(109,A2:A3)"),
    ]).unwrap();
    commit(vec![Change::Model(ModelChange::FormatCells {
        areas: vec![Area(at(3), at(3))],
        format: Box::new(CellFormatting { fill_color: Some(FormatColor::Rgb([255, 199, 206])), ..Default::default() }),
    })]).unwrap();
    commit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: Area(at(1), at(2)) })]).unwrap();
    let pink = || {
        let q = query::ColumnEntries { at: at(1), use_validation: true };
        let menu = query::ColumnEntries::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.filter.unwrap();
        assert_eq!(menu.values, [("11".into(), true), ("29".into(), true)]);
        assert_eq!(menu.fills.len(), 2);
        let sample = menu.fills.iter().find(|item| item.color.as_deref() == Some("#ffc7ce")).unwrap();
        assert_eq!(sample.at, at(3));
        Change::Model(ModelChange::FilterByCell { at: sample.at, by: CellFilter::Fill })
    };
    let subtotal = || host.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 3).unwrap()));
    assert_eq!(subtotal(), 40.);
    let first = commit(vec![pink()]);
    let got = subtotal();
    println!("Pink first: {first:?}, subtotal {got}");
    if first.is_ok() {
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
    }
    assert_eq!(subtotal(), 40.);
    commit(vec![Change::Model(ModelChange::SetColumnFilter {
        at: at(1), values: vec!["29".into()], blank: false, clear: false,
    })]).unwrap();
    assert_eq!(subtotal(), 29.);
    commit(vec![Change::Model(ModelChange::ClearFilter { at: at(1) })]).unwrap();
    assert_eq!(subtotal(), 40.);
    commit(vec![pink()]).unwrap();
    println!("Pink after choosing 29 and clearing: subtotal {}", subtotal());
    assert_eq!(subtotal(), 29.);
    first.unwrap();
    assert_eq!(got, subtotal());
}

// Sort by Color from a filter arrow must keep the heading above the data.
#[test]
fn color_sort_heading() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let results = [3, 2].map(|end| {
        let (host, sheet) = blank();
        let port = connect(&host);
        let mut commit = edits(&host, &port);
        let at = |r| Key(sheet.0, sheet.1, r, 1);
        let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
        commit(vec![
            put(at(1), "Bird"), put(at(2), "Wren"), put(at(3), "Owl"),
            put(Key(sheet.0, sheet.1, 1, 3), "=COUNTIF(A2:A3,\"Owl\")"),
        ]).unwrap();
        commit(vec![Change::Model(ModelChange::FormatCells {
            areas: vec![Area(at(3), at(3))],
            format: Box::new(CellFormatting { fill_color: Some(FormatColor::Rgb([255, 199, 206])), ..Default::default() }),
        })]).unwrap();
        commit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: Area(at(1), at(end)) })]).unwrap();
        let q = query::ColumnEntries { at: at(1), use_validation: true };
        let menu = query::ColumnEntries::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.filter.unwrap();
        let pink = menu.fills.iter().find(|item| item.color.as_deref() == Some("#ffc7ce")).unwrap().at;
        assert_eq!(pink, at(3));
        let read = |h: &SkinHost| {
            let q = query::Cells { interest: Interest::Area(Area(at(1), at(3))) };
            let cells = query::Cells::decode(connect(h).ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
            let birds = [1, 2, 3].map(|r| cells.iter().find(|cell| cell.at == at(r)).unwrap().input.clone());
            let count = h.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 3).unwrap()));
            (birds, count)
        };
        let before = read(&host);
        assert_eq!(before, (["Bird", "Wren", "Owl"].map(str::to_owned), 1.));
        commit(vec![Change::Model(ModelChange::SortOnTop { selected: Area(pink, pink), at: pink, by: CellFilter::Fill })]).unwrap();
        let sorted = read(&host);
        println!("Filter A1:A{end}, pink from A3: {before:?} -> {sorted:?}");
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), before);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), sorted);
        assert_eq!(read(&reopen_survey(&host)), sorted);
        sorted
    });
    assert_eq!(results[0], (["Bird", "Owl", "Wren"].map(str::to_owned), 1.));
    assert_eq!(results[1], results[0]);
}

// Copying a fill onto a number must not leave its reader calculating in an idle workbook.
#[test]
fn pasted_fill_result() {
    use calc_skin::query::Query;
    let results = [false, true].map(|paste| {
        let (host, s) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let (a, b) = (Key(s.0, s.1, 1, 1), Key(s.0, s.1, 1, 2));
        let pink = [255, 199, 206];
        let fill = |at| Change::Model(ModelChange::FormatCells {
            areas: vec![Area(at, at)],
            format: Box::new(CellFormatting { fill_color: Some(FormatColor::Rgb(pink)), ..Default::default() }),
        });
        commit(vec![
            Change::Model(ModelChange::Enter { at: a, text: "7".into(), over: false }),
            Change::Model(ModelChange::Enter { at: b, text: "=A1+5".into(), over: false }),
        ]).unwrap();
        commit(vec![fill(b)]).unwrap();
        let read = |colored| {
            let q = query::Cells { interest: Interest::Area(Area(a, b)) };
            let cells = query::Cells::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
            let first = cells.iter().find(|c| c.at == a).unwrap();
            let sum = cells.iter().find(|c| c.at == b).unwrap();
            assert_eq!(first.shown.value.display(), "7");
            assert_eq!(first.solid_fill, if colored { Some(pink) } else { None });
            assert_eq!(sum.solid_fill, Some(pink));
            assert_eq!(sum.shown.value.display(), "12");
            host.with_session(SelectionCause::Open, |book| {
                assert_eq!(book.host().calc_mode(), calc_host::CalcMode::Automatic);
                assert_eq!(book.host().calculation_state(), 0);
                assert!(!book.has_unfinished_calculation());
            });
            sum.shown.provenance.clone()
        };
        assert!(matches!(read(false), Provenance::Calculated { .. }));
        if paste {
            let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
            port.run(Operation::CopyCells { workbook, copy: 1, from: Area(b, b) }).unwrap();
            commit(vec![Change::Model(ModelChange::PasteCopied {
                copy: 1, to: Area(a, a),
                contents: PasteContents::Special {
                    part: PastePart::Formats, transpose: false, skip_blanks: false, arithmetic: None,
                },
            })]).unwrap();
        } else {
            commit(vec![fill(a)]).unwrap();
        }
        let saved = || {
            let mut bytes = Vec::new();
            host.with_session(SelectionCause::Open, |book| book.save(&Default::default(), &mut bytes).unwrap());
            let mut back = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
            let sum = CellKey::new(back.host().sheets()[0].id(), 1, 2).unwrap();
            let page = calc_host::project(back.host(), &calc_host::ProjectionRequest { cells: vec![sum] }).unwrap();
            let before_calculation = page.cells()[0].value().shown().and_then(|v| v.as_number());
            assert!(back.dispatch(calc_host::SkinIntent::Rebuild).accepted());
            while back.has_pending_calculation() { back.advance_calculation(); }
            assert_eq!(calculated(&back, sum), 12.);
            before_calculation
        };
        let status = read(true);
        let cached = saved();
        println!("Paste Formats={paste}: B1 shows 12, {status:?}, saved {cached:?}");
        port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
        while host.advance() {}
        assert!(matches!(read(true), Provenance::Calculated { .. }));
        assert_eq!(saved(), Some(12.));
        (matches!(status, Provenance::Calculated { .. }), cached)
    });
    assert_eq!(results[0], (true, Some(12.)));
    assert_eq!(results[1], results[0]);
}

// B1 always contains zero. Leaving it out of the sum must not turn a square into a line.
#[test]
fn solver_spill_maximum() {
    use calc_host::{SolverAim, SolverConstraint, SolverEnd, SolverMethod, SolverMust, SolverRelation, SolverRight, SolverSetUp};
    let answers = ["=SUM(B1:B3)-A1", "=SUM(B2:B3)-A1"].map(|formula| {
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(blank_package())), &Default::default(), Default::default(),
        ).unwrap();
        let sheet = book.host().sheets()[0].id();
        let cell = |col| CellKey::new(sheet, 1, col).unwrap();
        let (input, output) = (cell(1), cell(3));
        enter(&mut book, input, "0");
        enter(&mut book, cell(2), "=SEQUENCE(A1+1,1,0,2)");
        enter(&mut book, output, formula);
        let scores = ["0", "1", "2"].map(|count| {
            enter(&mut book, input, count);
            assert_eq!(calculated(&book, cell(2)), 0.);
            calculated(&book, output)
        });
        assert_eq!(scores, [0., 1., 4.]);
        let model = SolverSetUp {
            sheet, changing: vec![input], objective: Some((output, SolverAim::Maximize)),
            method: SolverMethod::Linear, not_negative: true, precision: 1e-6, seconds: None,
            constraints: vec![
                SolverConstraint { left: vec![input], must: SolverMust::BeWhole },
                SolverConstraint {
                    left: vec![input],
                    must: SolverMust::Compare(SolverRelation::AtMost, SolverRight::Number(2.)),
                },
            ],
        };
        let answer = book.host().solve(&model, &mut || true).unwrap();
        println!("{formula}: allowed scores {scores:?}, starting at 4, got {answer:?}");
        assert_eq!(calculated(&book, output), 4.);
        (answer.end, SolverEnd::NotLinear(output))
    });
    for (got, expected) in answers {
        assert_eq!(got, expected);
    }
}

// Paste the format before entering the formula. A1 still holds 12.25 and B1 calculates 49.
fn four_lengths() -> (SkinHost, Key, Key) {
    let (host, s) = blank();
    host.with_session(SelectionCause::Open, |book| {
        assert!(book.dispatch(calc_host::SkinIntent::SetDisplayedPrecision).accepted());
    });
    while host.advance() {}
    let [a, b] = [1, 2].map(|c| Key(s.0, s.1, 1, c));
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    edit(vec![Change::Model(ModelChange::Enter { at: a, text: "12.25".into(), over: false })]).unwrap();
    edit(vec![Change::Model(ModelChange::FormatCells {
        areas: vec![Area(b, b)],
        format: Box::new(CellFormatting { number_format: Some("0".into()), ..Default::default() }),
    })]).unwrap();
    let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
    port.run(Operation::CopyCells { workbook, copy: 1, from: Area(b, b) }).unwrap();
    edit(vec![Change::Model(ModelChange::PasteCopied {
        copy: 1, to: Area(a, a),
        contents: PasteContents::Special {
            part: PastePart::Formats, transpose: false, skip_blanks: false, arithmetic: None,
        },
    })]).unwrap();
    edit(vec![Change::Model(ModelChange::Enter { at: b, text: "=A1*4".into(), over: false })]).unwrap();
    drop(edit);
    (host, a, b)
}

fn length_sum(host: &SkinHost) -> f64 {
    host.with_session(SelectionCause::Open, |book| {
        let sheet = book.host().sheets()[0].id();
        assert!(book.host().precision_as_displayed());
        assert_eq!(book.host().number_format(CellKey::new(sheet, 1, 1).unwrap()), Some("0"));
        calculated(book, CellKey::new(sheet, 1, 2).unwrap())
    })
}

#[test]
fn seek_length() {
    let answers = [false, true].map(|seek| {
        let (host, a, b) = four_lengths();
        assert_eq!(length_sum(&host), 49.);
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let change = if seek {
            ModelChange::GoalSeek { target: b, goal: "48".into(), changing: a, found: None }
        } else {
            ModelChange::Enter { at: a, text: "12.25".into(), over: false }
        };
        edits(&host, &port)(vec![Change::Model(change)]).unwrap();
        let answer = (length_sum(&host), length_sum(&reopen_survey(&host)));
        println!("Goal Seek={seek}, B1 after OK and on reopening: {answer:?}");
        answer
    });
    assert_eq!(answers[0], (48., 48.));
    assert_eq!(answers[1], answers[0]);
}

#[test]
fn undo_length() {
    let answers = [true, false].map(|column| {
        let (host, a, _) = four_lengths();
        assert_eq!(length_sum(&host), 49.);
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let change = if column {
            ModelChange::DeleteCells { selected: Area(a, a), shift: DeleteShift::EntireColumn }
        } else {
            ModelChange::ClearContents { areas: vec![Area(a, a)] }
        };
        edits(&host, &port)(vec![Change::Model(change)]).unwrap();
        if column {
            host.with_session(SelectionCause::Open, |book| {
                let cell = CellKey::new(book.host().sheets()[0].id(), 1, 1).unwrap();
                assert!(book.host().shown_formula(cell).unwrap().contains("#REF!"));
            });
        } else {
            assert_eq!(length_sum(&host), 0.);
        }
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        let result = (length_sum(&host), length_sum(&reopen_survey(&host)));
        println!("Deleted column={column}, B1 after Undo and on reopening: {result:?}");
        result
    });
    assert_eq!(answers[0], (49., 49.));
    assert_eq!(answers[1], answers[0]);
}

// Before the first calculation the file supplies the displayed numbers and their spill range.
#[test]
fn saved_spill_range() {
    use calc_skin::query::Query;
    let (book, sheet) = blank();
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
    let port = connect(&book);
    edits(&book, &port)(vec![put(Key(sheet.0, sheet.1, 2, 2), "=SEQUENCE(2,1,13,7)")]).unwrap();
    port.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
    while book.advance() {}
    let mut bytes = Vec::new();
    book.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
    let [window] = open_books([("Birds.xlsx", bytes)]);
    let host = window.host();
    let port = connect(host);
    let sheet = host.with_session(SelectionCause::Open, |b| Sheet::of(b.host().sheets()[0].id()));
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let area = Area(at(2, 2), at(3, 2));
    let marked = || {
        let question = query::Cells { interest: Interest::Area(area) };
        let page = query::Cells::decode(port.ask(question.request(), BUDGET).unwrap()).unwrap().body;
        host.with_session(SelectionCause::Open, |b| {
            assert_eq!(b.host().calc_mode(), calc_host::CalcMode::Manual);
            let anchor = CellKey::new(b.host().sheets()[0].id(), 2, 2).unwrap();
            assert_eq!(b.host().spill_area(anchor).map(Area::of), Some(area));
        });
        [2, 3].map(|row| {
            let cell = page.cells.iter().find(|c| c.at == at(row, 2)).unwrap();
            assert_eq!(cell.shown.value.display(), if row == 2 { "13" } else { "20" });
            cell.spill == Some(SpillExtent::Filled(area))
        })
    };
    assert_eq!(marked(), [true; 2]);
    edits(host, &port)(vec![put(at(1, 6), "97")]).unwrap();
    let edited = marked();
    port.run(Operation::Undo).unwrap();
    while host.advance() {}
    let undone = marked();
    port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
    while host.advance() {}
    assert_eq!(marked(), [true; 2]);
    println!("B2:B3 reported to the grid after editing F1: {edited:?}, after Undo: {undone:?}");
    assert_eq!([edited, undone], [[true; 2]; 2]);
}

// Only G reads the first table. H substitutes the same 11 the formula already uses.
fn check_linked_trial(named: bool) {
    let results = ["only", "both", "reverse", "undo"].map(|route| {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let mut edit = edits(&host, &port);
        if named { edit(vec![trial_name(false)]).unwrap(); }
        edit(vec![
            put(1, 1, "7"), put(2, 1, "11"), put(3, 1, "17"), put(4, 1, "19"),
            put(1, 4, "=A1+A3"), put(2, 3, "5"),
            put(1, 7, "=D2+A2"), put(1, 8, if named { "=A2+Birds" } else { "=A2+A4" }), put(2, 6, "11"),
        ]).unwrap();
        for (left, right, input) in [(3, 4, 1), (6, 8, 2)] {
            edit(vec![Change::Model(ModelChange::DataTable {
                area: Area(at(1, left), at(2, right)), row_input: None, column_input: Some(at(input, 1)),
            })]).unwrap();
        }
        let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |book| {
            let s = book.host().sheets()[0].id();
            [(2, 4), (2, 7), (1, 8), (2, 8)].map(|(r, c)| calculated(book, CellKey::new(s, r, c).unwrap()))
        });
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        run(Operation::SetCalculation(CalculationMode::Manual));
        assert_eq!(read(&host), [22., 33., 30., 30.]);
        if matches!(route, "both" | "undo") { edit(vec![put(3, 1, "29")]).unwrap(); }
        if route == "undo" { run(Operation::Undo); }
        edit(vec![if named { trial_name(true) } else { put(4, 1, "47") }]).unwrap();
        if route == "reverse" { edit(vec![put(3, 1, "29")]).unwrap(); }
        run(Operation::Calculate { scope: SourceRef::Workbook });
        let first = read(&host);
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        let h2 = at(2, 8);
        run(Operation::CopyCells { workbook, copy: 1, from: Area(h2, h2) });
        edit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(at(2, 10), at(2, 10)), contents: PasteContents::Values,
        })]).unwrap();
        let back = reopen_survey(&host);
        let d2 = if matches!(route, "both" | "reverse") { 34. } else { 22. };
        assert_eq!(read(&back), [d2, d2 + 11., 58., 58.]);
        let copied = back.with_session(SelectionCause::Open, |book| {
            let j2 = CellKey::new(book.host().sheets()[0].id(), 2, 10).unwrap();
            book.host().model().cell(j2).cloned()
        });
        println!("{route}: D2 G2 H1 H2 after Calculate: {first:?}, reopened J2: {copied:?}");
        assert_eq!(first[0], d2);
        if d2 == 22. { assert_eq!(first[1], 33.); }
        ([first[2], first[3]], copied)
    });
    assert_eq!(results[0], ([58., 58.], calc_host::interpret_entry("58").unwrap()));
    for result in &results[1..] { assert_eq!(*result, results[0]); }
}

// Choose Average from the Total Row list for two identical columns, as Classic does.
#[test]
fn matching_averages() {
    use calc_skin::query::Query;
    let (host, sheet) = blank();
    host.with_session(SelectionCause::Open, |book| {
        assert!(book.dispatch(calc_host::SkinIntent::SetDisplayedPrecision).accepted());
    });
    while host.advance() {}
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    edit(vec![
        put(1, 1, "North"), put(1, 2, "South"), put(2, 1, "11"), put(2, 2, "11"), put(3, 1, "14"), put(3, 2, "14"),
    ]).unwrap();
    edit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(at(1, 1), at(3, 2)), headers: true, style: None, name: Some("Birds".into()),
    })]).unwrap();
    edit(vec![Change::Model(ModelChange::FormatCells {
        areas: vec![Area(at(2, 1), at(3, 2))],
        format: Box::new(CellFormatting { number_format: Some("0".into()), ..Default::default() }),
    })]).unwrap();
    edit(vec![Change::Model(ModelChange::ChangeTable {
        at: at(2, 1), change: TableEdit::Set { option: TableOption::TotalRow, on: true },
    })]).unwrap();
    for c in [1, 2] {
        let q = query::ColumnEntries { at: at(4, c), use_validation: true };
        let choices = || query::ColumnEntries::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.totals.unwrap();
        let menu = choices();
        let i = menu.functions.iter().position(|(name, _)| name == "Average").unwrap();
        edit(vec![put(4, c, &menu.functions[i].1)]).unwrap();
        assert_eq!(choices().chosen, Some(i as u32));
    }
    edit(vec![put(1, 4, "=A4=B4")]).unwrap();
    let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |book| {
        assert!(book.host().precision_as_displayed());
        let key = |r, c| CellKey::new(book.host().sheets()[0].id(), r, c).unwrap();
        let formats = [1, 2].map(|c| book.host().number_format(key(4, c)).unwrap_or("General").to_owned());
        let averages = [1, 2].map(|c| calculated(book, key(4, c)));
        let page = calc_host::project(book.host(), &calc_host::ProjectionRequest { cells: vec![key(1, 4)] }).unwrap();
        let equal = page.cells()[0].value();
        assert!(matches!(equal, calc_host::ProjectedValue::Calculated { .. }));
        (formats, averages, equal.shown().unwrap().as_logical().unwrap())
    });
    let live = read(&host);
    let back = read(&reopen_survey(&host));
    println!("A4 and B4 formats, averages and equality: live {live:?}, reopened {back:?}");
    assert_eq!(back, live);
    assert_eq!(live, (["0".to_owned(), "0".to_owned()], [13., 13.], true));
}

#[test]
fn saved_site_order() {
    reapply_sites(&["Wood East", "Wood, East"]);
}

#[test]
fn saved_site_code() {
    reapply_sites(&["Plot_X2025_North", "Plot_x2025_North"]);
}

#[test]
fn fill_spilled_count() {
    let fill = |spill, ctrl| {
        let (host, s) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut commit = edits(&host, &port);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
            at: at(r, c), text: text.into(), over: false,
        });
        commit(vec![
            if spill { put(1, 1, "=SEQUENCE(1,2,11,18)") } else { put(1, 2, "29") },
            put(2, 2, "11"), put(3, 2, "97"), put(1, 4, "=SUM(B3:B4)"),
        ]).unwrap();
        let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |book| {
            let id = book.host().sheets()[0].id();
            let cells = (1..=4).map(|r| CellKey::new(id, r, 2).unwrap()).collect();
            let page = calc_host::project(book.host(), &calc_host::ProjectionRequest { cells }).unwrap();
            let counts = page.cells().iter().map(|c| c.value().shown().and_then(|v| v.as_number())).collect::<Vec<_>>();
            assert_eq!(counts[..2], [Some(29.), Some(11.)]);
            assert_eq!(page.cells()[0].spill().is_some(), spill);
            (counts[2], counts[3], calculated(book, CellKey::new(id, 1, 4).unwrap()))
        });
        let before = (Some(97.), None, 97.);
        assert_eq!(read(&host), before);
        let from = Area(at(1, 2), at(2, 2));
        let to = Area(at(3, 2), at(4, 2));
        commit(vec![Change::Model(if ctrl {
            ModelChange::ExtendFill { from, to, invert_series: true, lists: vec![] }
        } else {
            ModelChange::ExtendFillWithChoice { from, to, choice: FillHandleChoice::Copy, lists: vec![] }
        })]).unwrap();
        let result = read(&host);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), before);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(read(&host), result);
        assert_eq!(read(&reopen_survey(&host)), result);
        println!("spill={spill} Ctrl={ctrl}, B3 B4 and D1 after reopening: {result:?}");
        result
    };
    let expected = (Some(29.), Some(11.), 40.);
    assert_eq!(fill(false, false), expected);
    assert_eq!(fill(false, true), expected);
    assert_eq!(fill(true, false), expected);
    assert_eq!(fill(true, true), expected);
}

#[test]
fn switched_error_length() {
    let results = [false, true].map(|full| {
        let (host, s) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |c| Key(s.0, s.1, 1, c);
        let put = |c, text: &str| Change::Model(ModelChange::Enter {
            at: at(c), text: text.into(), over: false,
        });
        edit(vec![
            put(1, "0"), put(2, "=IF(A1,REGEXEXTRACT(\"Owl\",\"[0-9]+\"),NA())"),
            put(3, "=LEN(VALUETOTEXT(B1,1))"),
        ]).unwrap();
        let length = |h: &SkinHost| h.with_session(SelectionCause::Open, |book| {
            assert!(!book.has_unfinished_calculation());
            calculated(book, CellKey::new(book.host().sheets()[0].id(), 1, 3).unwrap())
        });
        assert_eq!(length(&host), 4.);
        edit(vec![put(1, "1")]).unwrap();
        if full {
            port.run(Operation::CalculateFull).unwrap();
            while host.advance() {}
        }
        let live = length(&host);
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CopyCells { workbook, copy: 1, from: Area(at(3), at(3)) }).unwrap();
        edit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(at(4), at(4)),
            contents: PasteContents::Special { part: PastePart::Values, transpose: false, skip_blanks: false, arithmetic: None },
        })]).unwrap();
        let back = reopen_survey(&host);
        let copy = back.with_session(SelectionCause::Open, |book| {
            let cell = CellKey::new(book.host().sheets()[0].id(), 1, 4).unwrap();
            let page = calc_host::project(book.host(), &calc_host::ProjectionRequest { cells: vec![cell] }).unwrap();
            let calc_host::ProjectedValue::Literal(value) = page.cells()[0].value() else { panic!("Expected a number in D1") };
            value.as_number().unwrap()
        });
        assert_eq!(copy, live);
        (live, length(&back), copy)
    });
    println!("Length before copying, reopened formula and copy, without and with full calculation: {results:?}");
    assert_eq!(results[1], (6., 6., 6.));
    assert_eq!(results[0], results[1]);
}

// The cut adds Sheet1! to the inner name. Neither the offsets nor the calling row move.
#[test]
fn cut_named_offset() {
    let mut results = Vec::new();
    for offsets in ["@StepsHere", "Sheet1!StepsHere", "StepsHere"] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: sheet })]).unwrap();
        let other = host.with_session(SelectionCause::Open, |b| Sheet::of(b.host().sheets()[1].id()));
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
            at: Key(sheet.0, sheet.1, r, c), text: text.into(), over: false,
        });
        edit(vec![put(1, 1, "0"), put(2, 1, "1"), put(1, 2, "11"), put(2, 2, "29"), put(3, 2, "53")]).unwrap();
        let define = |name: &str, formula: &str| Change::Model(ModelChange::Name {
            scope: NameScope::Sheet(sheet),
            change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
        });
        edit(vec![define("StepsHere", "=Sheet1!$A$1:$A$2")]).unwrap();
        edit(vec![define("BirdArea", &format!("=OFFSET(Sheet1!$B$1,{offsets},0,2)"))]).unwrap();
        edit(vec![put(2, 4, "=SUM(BirdArea)"), put(2, 5, "=SUM(BirdArea)")]).unwrap();
        let pair = |h: &SkinHost, moved: bool| h.with_session(SelectionCause::Open, |b| {
            assert!(!b.has_unfinished_calculation());
            [(0, 5), (usize::from(moved), 4)].map(|(i, c)| {
                let cell = CellKey::new(b.host().sheets()[i].id(), 2, c).unwrap();
                assert_eq!(b.host().shown_formula(cell).as_deref(), Some("=SUM(BirdArea)"));
                calculated(b, cell)
            })
        });
        let before = pair(&host, false);
        assert_eq!(before[0], before[1]);
        let d2 = |s: Sheet| Key(s.0, s.1, 2, 4);
        let from = Area(d2(sheet), d2(sheet));
        let to = Area(d2(other), d2(other));
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CutCells { workbook, copy: 1, from }).unwrap();
        edit(vec![Change::Model(ModelChange::MoveRange { from, to, alert_before_overwriting: true })]).unwrap();
        let after = pair(&host, true);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(pair(&host, false), before);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(pair(&host, true), after);
        let back = pair(&reopen_survey(&host), true);
        println!("{offsets}: E2 and D2 before {before:?}, after Cut {after:?}, reopened {back:?}");
        assert_eq!(back, after);
        results.push((before, after));
    }
    assert_eq!(results[0], ([82., 82.], [82., 82.]));
    for (before, after) in results { assert_eq!(after, before); }
}

// Compare the grid's clock entry with the same date or time typed in a second General cell.
fn clock_entry(region: &str, time: bool, control: &str) -> [f64; 2] {
    use calc_skin::query::Query;
    let open = |bytes| {
        let options = calc_host::HostOptions {
            locale: Some(calc_host::FormatProfile::for_culture(region).unwrap()),
            ..Default::default()
        };
        SkinHost::new(HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), options).unwrap())
    };
    let host = open(blank_package());
    host.set_wall_clock(|| Some(46812. + 43170. / 86400.)); // 29 February 2028, 11:59:30
    let sheet = host.with_session(SelectionCause::Open, |b| Sheet::of(b.host().sheets()[0].id()));
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(sheet.0, sheet.1, r, c), text: text.into(), over: false,
    });
    let readers = if time { ["=A1*1440", "=B1*1440"] } else { ["=COUNT(A1)", "=COUNT(B1)"] };
    edit(vec![put(1, 2, control), put(2, 1, readers[0]), put(2, 2, readers[1])]).unwrap();
    let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
        let key = |c| CellKey::new(b.host().sheets()[0].id(), 2, c).unwrap();
        [1, 2].map(|c| calculated(b, key(c)))
    });
    let before = read(&host);
    let query = query::NowTextOf { time };
    let typed = query::NowTextOf::decode(port.ask(query.request(), BUDGET).unwrap()).unwrap().body;
    edit(vec![put(1, 1, &typed)]).unwrap();
    let live = read(&host);
    port.run(Operation::Undo).unwrap();
    while host.advance() {}
    assert_eq!(read(&host), before);
    port.run(Operation::Redo).unwrap();
    while host.advance() {}
    assert_eq!(read(&host), live);
    let mut bytes = vec![];
    host.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());
    let back = open(bytes);
    back.with_session(SelectionCause::Open, |b| {
        assert!(b.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while b.has_pending_calculation() { b.advance_calculation(); }
    });
    let saved = read(&back);
    println!("{region}: {typed:?} and {control:?}, A2 and B2 live {live:?}, reopened {saved:?}");
    assert_eq!(saved, live);
    saved
}

#[test]
fn shortcut_time() {
    assert_eq!(clock_entry("sv-SE", true, "11:59"), [719.; 2]);
    assert_eq!(clock_entry("fi-FI", true, "11:59"), [719.; 2]);
}

#[test]
fn shortcut_date() {
    assert_eq!(clock_entry("de-DE", false, "29.02.2028"), [1.; 2]);
    let counts = [("hr-HR", "29.02.2028"), ("hu-HU", "2028. 02. 29"), ("ko-KR", "2028/2/29")]
        .map(|(region, control)| clock_entry(region, false, control));
    assert_eq!(counts, [[1.; 2]; 3]);
}

// Select Current Array should give the same two counts from either cell, regardless of the saved height.
#[test]
fn current_array_counts() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut results = Vec::new();
    for saved in [Some("2"), None, Some("3")] {
        let (start, sheet) = blank();
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        edits(&start, &connect(&start))(vec![
            put(1, 1, saved.unwrap_or("2")), put(2, 2, "=SEQUENCE(A1,1,13,7)"),
            put(1, 2, "=SUM(B2#)"), put(1, 4, "=SUM(D2:D4)"),
        ]).unwrap();
        let host = if saved.is_some() { reopen_survey(&start) } else { start };
        let port = connect(&host);
        let mut edit = edits(&host, &port);
        if saved == Some("3") { edit(vec![put(1, 1, "2")]).unwrap(); }
        edit(vec![put(4, 2, "97")]).unwrap();
        let current = Area(at(2, 2), at(3, 2));
        let q = query::Cells { interest: Interest::Area(current) };
        let cells = query::Cells::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
        let picks = [2, 3].map(|row| {
            let active = at(row, 2);
            let cell = cells.iter().find(|c| c.at == active).unwrap();
            assert_eq!(cell.spill, Some(SpillExtent::Filled(current)));
            let q = query::SpecialCellsOf { areas: vec![Area(active, active)], active, kind: SpecialCells::CurrentArray };
            let found = query::SpecialCellsOf::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body;
            assert_eq!(found.active, active);
            let [area] = found.areas.as_slice() else { panic!("Expected one array") };
            *area
        });
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CopyCells { workbook, copy: 1, from: picks[0] }).unwrap();
        edit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(at(2, 4), at(2, 4)), contents: PasteContents::Values,
        })]).unwrap();
        let sums = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            [2, 4].map(|c| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, c).unwrap()))
        });
        let totals = sums(&host);
        assert_eq!(sums(&reopen_survey(&host)), totals);
        println!("Saved height {saved:?}, selections from B2 and B3 {picks:?}, source and pasted sums {totals:?}");
        results.push((picks, totals));
        assert_eq!(totals[0], 33.);
        if saved == Some("2") { assert_eq!((picks, totals), ([current; 2], [33.; 2])); }
    }
    for result in &results[1..] { assert_eq!(result, &results[0]); }
}

// A2 holds 20. It cannot be a blank row between 11 and 29.
#[test]
fn region_counts() {
    use calc_skin::query::Query;
    let mut results = Vec::new();
    for (spill, direct) in [(false, false), (true, true), (true, false)] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let mut cells = vec![put(3, 1, "29"), put(1, 5, "=COUNTBLANK(A1:A3)"), put(2, 5, "=SUM(A1:A3)"), put(3, 5, "=SUM(C1:C3)")];
        if spill { cells.push(put(1, 1, "=SEQUENCE(2,1,11,9)")); }
        else { cells.extend([put(1, 1, "11"), put(2, 1, "20")]); }
        edit(cells).unwrap();
        let full = Area(at(1, 1), at(3, 1));
        let picks = [1, 2, 3].map(|row| {
            let active = at(row, 1);
            let q = query::SpecialCellsOf { areas: vec![Area(active, active)], active, kind: SpecialCells::CurrentRegion };
            let found = query::SpecialCellsOf::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body;
            let [area] = found.areas.as_slice() else { panic!("Expected one region") };
            *area
        });
        let from = if direct { full } else { picks[0] };
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CopyCells { workbook, copy: 1, from }).unwrap();
        edit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(at(1, 3), at(1, 3)), contents: PasteContents::Values,
        })]).unwrap();
        let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            [1, 2, 3].map(|r| calculated(b, CellKey::new(b.host().sheets()[0].id(), r, 5).unwrap()))
        });
        let counts = read(&host);
        assert_eq!(read(&reopen_survey(&host)), counts);
        println!("Spill {spill}, direct {direct}, regions {picks:?}, blanks, original and copied totals {counts:?}");
        assert_eq!(&counts[..2], &[0., 60.]);
        if !spill { assert_eq!(picks, [full; 3]); }
        if !spill || direct { assert_eq!(counts[2], 60.); }
        results.push((picks, counts));
    }
    assert_eq!(results[2], results[0]);
}

// Select A2:A3 explicitly. In both books A1 ends up filling those cells with 20 and 29.
#[test]
fn chart_spilled_counts() {
    let results = [true, false].map(|chart_first| {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, text: &str| Change::Model(ModelChange::Enter { at: at(r, 1), text: text.into(), over: false });
        let counts = || put(1, "=SEQUENCE(3,1,11,9)");
        if chart_first { edit(vec![put(1, "11"), put(2, "20"), put(3, "29")]).unwrap(); }
        else { edit(vec![counts()]).unwrap(); }
        edit(vec![Change::Model(ModelChange::InsertChart {
            selected: Area(at(2, 1), at(3, 1)), chart: ChartChoice::Column,
            shown: Area(at(1, 1), at(26, 15)), by_rows: None,
        })]).unwrap();
        if chart_first {
            edit(vec![Change::Model(ModelChange::ClearContents { areas: vec![Area(at(1, 1), at(3, 1))] })]).unwrap();
            edit(vec![counts()]).unwrap();
        }
        let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            assert_eq!([2, 3].map(|r| calculated(b, CellKey::new(id, r, 1).unwrap())), [20., 29.]);
            let charts = b.host().charts(id).0;
            assert_eq!(charts.len(), 1);
            charts[0].plots.iter().flat_map(|p| p.series.iter().map(|s| s.values.clone())).collect::<Vec<_>>()
        });
        let series = read(&host);
        assert_eq!(read(&reopen_survey(&host)), series);
        println!("Chart before SEQUENCE: {chart_first}, A2:A3 live and reopened series: {series:?}");
        series
    });
    assert_eq!(results[0], [vec![Some(20.), Some(29.)]]);
    assert_eq!(results[1], results[0]);
}

// The chart has its complete series. Compare the numbers stored with that reference in the file.
#[test]
fn saved_chart_counts() {
    let caches = [true, false].map(|open_chart| {
        let (start, sheet) = blank();
        let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, text: &str| Change::Model(ModelChange::Enter { at: at(r, 1), text: text.into(), over: false });
        let selected = Area(at(1, 1), at(2, 1));
        {
            let port = connect(&start);
            let mut edit = edits(&start, &port);
            edit(vec![put(1, "71"), put(2, "74")]).unwrap();
            edit(vec![Change::Model(ModelChange::InsertChart {
                selected, chart: ChartChoice::Column, shown: Area(at(1, 1), at(26, 15)), by_rows: None,
            })]).unwrap();
        }
        let host = if open_chart { reopen_survey(&start) } else { start };
        let port = connect(&host);
        let mut edit = edits(&host, &port);
        edit(vec![Change::Model(ModelChange::ClearContents { areas: vec![selected] })]).unwrap();
        edit(vec![put(1, "=SEQUENCE(2,1,11,9)")]).unwrap();
        let live = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            assert_eq!([1, 2].map(|r| calculated(b, CellKey::new(id, r, 1).unwrap())), [11., 20.]);
            assert_eq!(b.host().charts(id).0[0].plots[0].series[0].values, [Some(11.), Some(20.)]);
        });
        live(&host);
        let back = reopen_survey(&host);
        live(&back);
        let cache = back.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            let series = &b.host().model().definitions().charts(id)[0].plots[0].series[0];
            let data = series.values.as_ref().unwrap();
            assert_eq!(data.formula.as_deref(), Some("Sheet1!$A$1:$A$2"));
            data.cache.clone()
        });
        println!("Reopened before changing counts: {open_chart}, live 11 and 20, saved points {cache:?}");
        cache
    });
    assert_eq!(caches[0], [Some("11".into()), Some("20".into())]);
    assert_eq!(caches[1], caches[0]);
}

// Change Sum to Count from the Total Row list. Recreating that row should not change the count.
#[test]
fn count_after_sum() {
    use calc_skin::query::Query;
    let (host, sheet) = blank();
    host.with_session(SelectionCause::Open, |book| {
        assert!(book.dispatch(calc_host::SkinIntent::SetDisplayedPrecision).accepted());
    });
    while host.advance() {}
    let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&host, &port);
    let at = |r| Key(sheet.0, sheet.1, r, 1);
    let put = |r, text: &str| Change::Model(ModelChange::Enter { at: at(r), text: text.into(), over: false });
    let show = |on| Change::Model(ModelChange::ChangeTable {
        at: at(2), change: TableEdit::Set { option: TableOption::TotalRow, on },
    });
    edit(vec![put(1, "North"), put(2, "11000"), put(3, "14000")]).unwrap();
    edit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(at(1), at(3)), headers: true, style: None, name: Some("Birds".into()),
    })]).unwrap();
    edit(vec![Change::Model(ModelChange::FormatCells {
        areas: vec![Area(at(2), at(3))],
        format: Box::new(CellFormatting { number_format: Some("0,".into()), ..Default::default() }),
    })]).unwrap();
    edit(vec![show(true)]).unwrap();
    let choices = || {
        let q = query::ColumnEntries { at: at(4), use_validation: true };
        query::ColumnEntries::decode(port.ask(q.request(), BUDGET).unwrap()).unwrap().body.totals.unwrap()
    };
    let menu = choices();
    assert_eq!(menu.functions[menu.chosen.unwrap() as usize].0, "Sum");
    let i = menu.functions.iter().position(|(name, _)| name == "Count").unwrap();
    edit(vec![put(4, &menu.functions[i].1)]).unwrap();
    let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |book| {
        assert!(book.host().precision_as_displayed());
        let cell = CellKey::new(book.host().sheets()[0].id(), 4, 1).unwrap();
        let format = book.host().number_format(cell).unwrap_or("General").to_owned();
        (book.host().shown_formula(cell).unwrap(), format, calculated(book, cell))
    });
    assert_eq!(choices().chosen, Some(i as u32));
    let first = read(&host);
    assert_eq!(read(&reopen_survey(&host)), first);
    edit(vec![show(false)]).unwrap();
    edit(vec![show(true)]).unwrap();
    assert_eq!(choices().chosen, Some(i as u32));
    let again = read(&host);
    println!("Count live and reopened: {first:?}, after hiding and showing the row: {again:?}");
    assert_eq!((again.1.as_str(), again.2), ("General", 2.));
    assert_eq!(first, again);
}

// Filter by Selected Cell's Value should find the same heading above four nonblank counts.
#[test]
fn filter_region_counts() {
    let results = [(false, false), (true, true), (true, false)].map(|(spill, select_list)| {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |r| Key(sheet.0, sheet.1, r, 1);
        let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
        let mut cells = vec![put(at(1), "Birds"), put(at(4), "29"), put(at(5), "38"),
            put(Key(sheet.0, sheet.1, 1, 3), "=SUBTOTAL(109,A2:A5)"),
            put(Key(sheet.0, sheet.1, 2, 3), "=COUNTBLANK(A2:A5)"),
        ];
        if spill {
            cells.push(put(at(2), "=SEQUENCE(2,1,11,9)"));
        } else {
            cells.extend([put(at(2), "11"), put(at(3), "20")]);
        }
        edit(cells).unwrap();
        if select_list {
            edit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: Area(at(1), at(5)) })]).unwrap();
        }
        edit(vec![Change::Model(ModelChange::FilterByCell { at: at(5), by: CellFilter::Value })]).unwrap();
        let read = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            assert_eq!(calculated(b, CellKey::new(id, 2, 3).unwrap()), 0.);
            let f = b.host().model().definitions().auto_filter(id).unwrap();
            assert_eq!(f.area.last().row(), 5);
            (f.area.first().row(), f.filtered_rows.iter().copied().collect::<Vec<_>>(), calculated(b, CellKey::new(id, 1, 3).unwrap()))
        });
        let live = read(&host);
        assert_eq!(read(&reopen_survey(&host)), live);
        println!("Spill {spill}, explicit list {select_list}: header row, hidden rows, subtotal {live:?}");
        live
    });
    assert_eq!(results[0], (1, vec![2, 3, 4], 38.));
    assert_eq!(results[1], results[0]);
    assert_eq!(results[2], results[0]);
}

// A shift must move the new entry below a shortened SEQUENCE, even when the file once had a spill there.
#[test]
fn shifted_bird_count() {
    let mut results = Vec::new();
    for table in [false, true] {
        let first = if table { 4 } else { 1 };
        for (saved, reopen_again, entry) in [("1", false, "29"), ("2", true, "29"), ("2", false, "=13+16"), ("2", false, "29")] {
            let (start, sheet) = blank();
            let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
            let at = |r, c| Key(sheet.0, sheet.1, r, c);
            let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
            let mut cells = vec![put(1, 4, saved), put(first, 1, "=SEQUENCE(D1,1,11,9)"),
                put(2, 4, &format!("=SUM(A{first}:A{})", first + 1))];
            if table { cells.extend([put(1, 1, "13"), put(2, 1, "17")]); }
            edits(&start, &connect(&start))(cells).unwrap();
            let host = reopen_survey(&start);
            {
                let port = connect(&host);
                let mut edit = edits(&host, &port);
                if saved == "2" { edit(vec![put(1, 4, "1")]).unwrap(); }
                edit(vec![put(first + 1, 1, entry)]).unwrap();
            }
            let host = if reopen_again { reopen_survey(&host) } else { host };
            let read = |h: &SkinHost, row| h.with_session(SelectionCause::Open, |b| {
                let id = b.host().sheets()[0].id();
                let next = CellKey::new(id, row + 1, 1).unwrap();
                let page = calc_host::project(b.host(), &calc_host::ProjectionRequest { cells: vec![next] }).unwrap();
                assert_eq!(calculated(b, CellKey::new(id, row, 1).unwrap()), 11.);
                (page.cells()[0].value().shown().and_then(|v| v.as_number()), calculated(b, CellKey::new(id, 2, 4).unwrap()))
            });
            let before = read(&host, first);
            assert_eq!(before, (Some(29.), 40.));
            let port = connect(&host);
            let change = if table {
                ModelChange::CreateTable { selected: Area(at(1, 1), at(2, 1)), headers: false, style: None, name: Some("Birds".into()) }
            } else {
                ModelChange::InsertCells { selected: Area(at(1, 1), at(1, 1)), shift: InsertShift::Down }
            };
            edits(&host, &port)(vec![Change::Model(change)]).unwrap();
            let after = read(&host, first + 1);
            assert_eq!(read(&reopen_survey(&host), first + 1), after);
            port.run(Operation::Undo).unwrap();
            while host.advance() {}
            assert_eq!(read(&host, first), before);
            port.run(Operation::Redo).unwrap();
            while host.advance() {}
            assert_eq!(read(&host, first + 1), after);
            println!("Table {table}, saved height {saved}, reopened again {reopen_again}, entry {entry}: moved cell and sum {after:?}");
            results.push(after);
        }
    }
    for result in results { assert_eq!(result, (Some(29.), 40.)); }
}

// None of the selected numbers belongs to a multi-cell result any more.
#[test]
fn table_after_shrink() {
    let (start, sheet) = blank();
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    edits(&start, &connect(&start))(vec![put(1, 4, "2"), put(1, 1, "=SEQUENCE(D1,1,11,9)"), put(2, 4, "=SUM(A1:A3)")]).unwrap();
    let total = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| calculated(b, CellKey::new(b.host().sheets()[0].id(), 2, 4).unwrap()));
    let mut accepted = Vec::new();
    for first in [1, 2] {
        for again in [true, false] {
            let host = reopen_survey(&start);
            assert_eq!(total(&host), 31.);
            {
                let port = connect(&host);
                let mut edit = edits(&host, &port);
                edit(vec![put(1, 4, "1")]).unwrap();
                assert_eq!(total(&host), 11.);
                edit(vec![put(2, 1, "29"), put(3, 1, "38")]).unwrap();
            }
            let host = if again { reopen_survey(&host) } else { host };
            assert_eq!(total(&host), 78.);
            let result = edits(&host, &connect(&host))(vec![Change::Model(ModelChange::CreateTable {
                selected: Area(at(first, 1), at(first + 1, 1)), headers: false, style: None, name: Some("Birds".into()),
            })]);
            println!("Starting row {first}, reopened again {again}: {result:?}");
            assert_eq!(total(&host), 78.);
            assert_eq!(total(&reopen_survey(&host)), 78.);
            accepted.push(result.is_ok());
        }
    }
    assert_eq!(accepted, [true; 4]);
}

// Remove Duplicates must remove a whole record or leave the sheet alone if it cannot split a spill.
#[test]
fn duplicate_bird_counts() {
    use calc_skin::query::Query;
    let mut finished = Vec::new();
    for spill in [None, Some(1), Some(2)] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let mut entries = vec![put(1, 4, "=SUM(A1:A2)"), put(2, 4, "=SUM(B1:B2)")];
        if spill == Some(1) {
            entries.push(put(1, 1, "=SEQUENCE(2,1,11,0)"));
        } else {
            entries.extend([put(1, 1, "11"), put(2, 1, "11")]);
        }
        if spill == Some(2) {
            entries.push(put(1, 2, "=SEQUENCE(2,1,29,9)"));
        } else {
            entries.extend([put(1, 2, "29"), put(2, 2, "38")]);
        }
        edit(entries).unwrap();
        let sums = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            [1, 2].map(|r| calculated(b, CellKey::new(b.host().sheets()[0].id(), r, 4).unwrap()))
        });
        let selected = Area(at(1, 1), at(2, 2));
        let q = query::DuplicatesIn { selected, columns: vec![0], header: Some(false) };
        let before = sums(&host);
        assert_eq!(before, [22., 67.]);
        let result = port.ask(q.request(), BUDGET).and_then(|reply| {
            let found = query::DuplicatesIn::decode(reply).unwrap().body;
            assert_eq!((found.area, found.removed, found.remaining), (selected, 1, 1));
            edit(vec![Change::Model(ModelChange::RemoveDuplicates { selected, columns: vec![0], header: Some(false) })])
        });
        let after = sums(&host);
        println!("Spill column {spill:?}: {result:?}, sums {before:?} to {after:?}");
        assert_eq!(sums(&reopen_survey(&host)), after);
        if spill.is_some() && matches!(result, Err(Refusal::Excel { .. })) {
            assert_eq!(after, before);
            continue;
        }
        result.unwrap();
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(sums(&host), before);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(sums(&host), after);
        finished.push(after);
    }
    for sums in finished { assert_eq!(sums, [11., 29.]); }
}

// The series name is text. Compare the file's copy with the live name, independently of its numeric point.
#[test]
fn saved_chart_code() {
    let results = [(false, "7"), (true, "009"), (true, "7")].map(|(opened, code)| {
        let (start, sheet) = blank();
        let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, text: &str| Change::Model(ModelChange::Enter { at: at(r, 1), text: text.into(), over: false });
        {
            let port = connect(&start);
            let mut edit = edits(&start, &port);
            edit(vec![put(1, "'007"), put(2, "29")]).unwrap();
            edit(vec![Change::Model(ModelChange::InsertChart {
                selected: Area(at(1, 1), at(2, 1)), chart: ChartChoice::Column,
                shown: Area(at(1, 1), at(26, 15)), by_rows: None,
            })]).unwrap();
        }
        let saved = |h: &SkinHost, expected: &str| reopen_survey(h).with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            let live = &b.host().charts(id).0[0].plots[0].series[0];
            assert_eq!(live.name, expected);
            assert_eq!(live.values, [Some(29.)]);
            let name = b.host().model().definitions().charts(id)[0].plots[0].series[0].name.as_ref().unwrap();
            assert!(!name.numeric);
            assert_eq!(name.formula.as_deref(), Some("Sheet1!$A$1"));
            name.cache.clone()
        });
        let host = if opened { reopen_survey(&start) } else { start };
        let port = connect(&host);
        edits(&host, &port)(vec![put(1, &format!("'{code}"))]).unwrap();
        let after = saved(&host, code);
        port.run(Operation::Undo).unwrap();
        while host.advance() {}
        assert_eq!(saved(&host, "007"), [Some("007".into())]);
        port.run(Operation::Redo).unwrap();
        while host.advance() {}
        assert_eq!(saved(&host, code), after);
        println!("Opened chart: {opened}, series name: {code}, saved text: {after:?}");
        (after, code)
    });
    for (cache, code) in results { assert_eq!(cache, [Some(code.to_owned())]); }
}

mod handoff;

#[test]
fn linked_trial_after_undo() {
    check_linked_trial(false);
}

fn trial_name(replace: bool) -> Change {
    let name = "Birds".into();
    let change = if replace {
        NameChange::SetFormula { name, formula: "=47".into(), comment: None }
    } else {
        NameChange::Define { name, formula: "=19".into(), comment: None }
    };
    Change::Model(ModelChange::Name { scope: NameScope::Workbook, change })
}

#[test]
fn linked_trial_name() {
    check_linked_trial(true);
}

// Every Calculate Now applies to both copies of the same one-cell workbook.
#[test]
fn calculate_both_copies() {
    use calc_host::CalcEvent;

    let (base, sheet) = blank();
    let classic = |host: &SkinHost| host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let port = classic(&base);
    let mut edit = edits(&base, &port);
    edit(vec![Change::Model(ModelChange::Iteration(IterationChoice {
        enabled: true, max_iterations: 100, max_change_bits: 0.5f64.to_bits(),
    }))]).unwrap();
    edit(vec![Change::Model(ModelChange::Enter {
        at: Key(sheet.0, sheet.1, 1, 1), text: "=A1+1".into(), over: false,
    })]).unwrap();
    let mut bytes = Vec::new();
    base.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut bytes).unwrap());

    let results = [(0, true), (1, true), (0, false), (1, false)].map(|(active, wait)| {
        let window = WireSession::open_blank(Default::default()).unwrap();
        let host = window.host();
        host.follow_active_workbook();
        let p = classic(host);
        p.welcome().unwrap();
        let request = |id, op, bytes| {
            let reply = p.handle(Packet { envelope: Envelope::new(id, Message::WorkbookRequest(op)), bytes });
            assert_eq!(reply.envelope.request, id);
            let Message::WorkbookReply(WorkbookReply::Stamp(stamp)) = reply.envelope.message else {
                panic!("request {id}: {:?}", reply.envelope.message);
            };
            stamp.workbook
        };
        let books = [(1, "Finch.xlsx"), (2, "Robin.xlsx")].map(|(id, name)| {
            let book = request(id, WorkbookRequest::Open { name: name.into() }, Some(bytes.clone()));
            settle(&window);
            (book, host.runtime().session_of(host.shown_workbook().unwrap()).unwrap())
        });
        assert_ne!(books[0].0, books[1].0);
        let show = |to| {
            if host.workbook_id() != Some(to) { p.run(Operation::SwitchWorkbook { to }).unwrap(); }
            settle(&window);
            assert_eq!(host.workbook_id(), Some(to));
        };
        show(books[active].0);
        p.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
        settle(&window);
        let calculate = |id| {
            let op = Operation::Calculate { scope: SourceRef::Workbook };
            assert_eq!(request(id, WorkbookRequest::Run(op), None), books[active].0);
        };
        calculate(3);
        settle(&window);
        let read = || books.each_ref().map(|(_, session)| {
            let book = session.borrow();
            assert!(!book.has_unfinished_calculation());
            calculated(&book, CellKey::new(book.host().sheets()[0].id(), 1, 1).unwrap())
        });
        let start = read();
        assert_eq!(start[0], start[1]);
        for (_, session) in &books { session.borrow_mut().take_calculation_events(); }
        for id in 4..=6 {
            calculate(id);
            if wait { settle(&window); }
        }
        settle(&window);
        let end = read();
        let counts = books.each_ref().map(|(_, session)| {
            let events = session.borrow_mut().take_calculation_events();
            let mut starts = Vec::new();
            let mut ends = Vec::new();
            for event in events {
                match event {
                    CalcEvent::Admitted(a) => starts.push(a.command),
                    CalcEvent::Completed(c) => ends.push(c.command),
                    _ => (),
                }
            }
            assert_eq!(starts, ends);
            ends.len()
        });
        show(books[active].0);
        let sheet = Sheet::of(books[active].1.borrow().host().sheets()[0].id());
        let one = |c| { let k = Key(sheet.0, sheet.1, 1, c); Area(k, k) };
        p.run(Operation::CopyCells { workbook: books[active].0, copy: 1, from: one(1) }).unwrap();
        edits(host, &p)(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: one(2), contents: PasteContents::Values,
        })]).unwrap();
        let copied = reopen_survey(host).read_session(|b| {
            b.host().model().cell(CellKey::new(b.host().sheets()[0].id(), 1, 2).unwrap()).cloned()
        }).unwrap();
        println!("active {active}, wait {wait}: {start:?} -> {end:?}, commands {counts:?}, reopened B1 {copied:?}");
        assert_eq!(copied, calc_host::interpret_entry(&end[active].to_string()).unwrap());
        (counts, [end[0] - start[0], end[1] - start[1]])
    });
    assert_eq!(results, [([3, 3], [300., 300.]); 4]);
}

// A narrower calculation must not discard the only request to refresh the other sheet.
#[test]
fn calculate_other_sheet() {
    use calc_host::{CalcEvent, CalcScope, CompletionOutcome, ProjectedValue, ProjectionRequest};

    let results = [(64, false), (65, true), (65, false)].map(|(rows, wait)| {
        let window = WireSession::open_blank(Default::default()).unwrap();
        window.welcome().unwrap();
        let host = window.host();
        host.follow_active_workbook();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        port.welcome().unwrap();
        let sheet = |i: usize| host.read_session(|b| Sheet::of(b.host().sheets()[i].id())).unwrap();
        let first = sheet(0);
        let mut edit = edits(host, &port);
        edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: first })]).unwrap();
        let other = sheet(1);
        let at = |s: Sheet, r, c| Key(s.0, s.1, r, c);
        let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
        let mut cells: Vec<_> = (1..=rows).map(|r| put(at(first, r, 1), "=ROW()")).collect();
        cells.extend([put(at(other, 1, 1), "11"), put(at(other, 1, 2), "=A1+29")]);
        edit(cells).unwrap();
        port.run(Operation::SetCalculation(CalculationMode::Manual)).unwrap();
        port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
        settle(&window);
        let total = CellKey::new(other.id(), 1, 2).unwrap();
        let read = || host.read_session(|book| {
            assert!(!book.has_unfinished_calculation());
            let page = calc_host::project(book.host(), &ProjectionRequest { cells: vec![total] }).unwrap();
            let value = page.cells()[0].value();
            assert!(matches!(value, ProjectedValue::Stale(_) | ProjectedValue::Calculated { .. }));
            (value.shown().unwrap().as_number().unwrap(), matches!(value, ProjectedValue::Stale(_)))
        }).unwrap();
        assert_eq!(read(), (40., false));
        edit(vec![put(at(other, 1, 1), "23")]).unwrap();
        assert_eq!(read(), (40., true));
        let select = |sheet, seq| {
            let a1 = at(sheet, 1, 1);
            let target = SourceRef::Cells { sheet, areas: vec![Area(a1, a1)] };
            port.select(Selection { seq: 0, target, active: Some(a1), grouped: vec![], item: None }, seq).unwrap();
        };
        select(first, 1);
        host.with_session(SelectionCause::Open, |b| b.take_calculation_events());
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        for (id, scope) in [(1, SourceRef::Sheet(first)), (2, SourceRef::Workbook), (3, SourceRef::Sheet(first))] {
            let msg = Message::WorkbookRequest(WorkbookRequest::Run(Operation::Calculate { scope }));
            let reply = port.handle(Packet { envelope: Envelope::new(id, msg), bytes: None }).envelope;
            assert_eq!(reply.request, id);
            assert!(matches!(&reply.message, Message::WorkbookReply(WorkbookReply::Stamp(s)) if s.workbook == workbook), "{reply:?}");
            if wait && id == 2 { settle(&window); }
        }
        settle(&window);
        let mut runs = String::new();
        let mut completed = 0;
        for event in host.with_session(SelectionCause::Open, |b| b.take_calculation_events()) {
            match event {
                CalcEvent::Admitted(a) => runs.push(match a.scope {
                    CalcScope::Sheet(s) if s == first.id() => 'S',
                    CalcScope::Workbook => 'F',
                    _ => panic!("unexpected scope"),
                }),
                CalcEvent::Completed(c) => {
                    assert_eq!(c.outcome, CompletionOutcome::Complete);
                    assert_eq!(c.coverage.refused, 0);
                    completed += 1;
                }
                CalcEvent::Superseded(_) => panic!("unexpected supersession"),
                _ => (),
            }
        }
        assert_eq!(completed, runs.len());
        select(other, 2);
        let shown = read();
        let one = |c| { let k = at(other, 1, c); Area(k, k) };
        port.run(Operation::CopyCells { workbook, copy: 1, from: one(2) }).unwrap();
        edit(vec![Change::Model(ModelChange::PasteCopied { copy: 1, to: one(3), contents: PasteContents::Values })]).unwrap();
        port.run(Operation::Calculate { scope: SourceRef::Workbook }).unwrap();
        settle(&window);
        assert_eq!(read(), (52., false));
        let copied = reopen_survey(host).read_session(|book| {
            let id = book.host().sheets()[1].id();
            assert_eq!(calculated(book, CellKey::new(id, 1, 2).unwrap()), 52.);
            book.host().model().cell(CellKey::new(id, 1, 3).unwrap()).cloned()
        }).unwrap();
        println!("{rows} rows, wait {wait}: runs {runs}, B1 (value, stale) {shown:?}, reopened C1 {copied:?}");
        assert_eq!(copied, calc_host::interpret_entry(&shown.0.to_string()).unwrap());
        shown
    });
    assert_eq!(results, [(52., false); 3]);
}

// Chart the same two counts just before or just after reopening. Both charts still refer to A1:A2.
#[test]
fn shortened_chart_counts() {
    let points = [false, true].map(|chart_before_open| {
        let (start, sheet) = blank();
        let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |c, text: &str| Change::Model(ModelChange::Enter { at: at(1, c), text: text.into(), over: false });
        let chart = || Change::Model(ModelChange::InsertChart {
            selected: Area(at(1, 1), at(2, 1)), chart: ChartChoice::Column,
            shown: Area(at(1, 1), at(26, 15)), by_rows: Some(false),
        });
        {
            let port = connect(&start);
            let mut edit = edits(&start, &port);
            edit(vec![put(2, "2"), put(1, "=SEQUENCE(B1,1,B1)")]).unwrap();
            if chart_before_open { edit(vec![chart()]).unwrap(); }
        }
        let host = reopen_survey(&start);
        let port = connect(&host);
        let mut edit = edits(&host, &port);
        if !chart_before_open { edit(vec![chart()]).unwrap(); }
        let live = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            let charts = b.host().charts(id).0;
            let series = &charts[0].plots[0].series[0];
            assert!(!series.cached);
            series.values.clone()
        });
        assert_eq!(live(&host), [Some(2.), Some(3.)]);
        edit(vec![put(2, "1")]).unwrap();
        let back = reopen_survey(&host);
        for h in [&host, &back] {
            h.with_session(SelectionCause::Open, |b| {
                let id = b.host().sheets()[0].id();
                assert_eq!(calculated(b, CellKey::new(id, 1, 1).unwrap()), 1.);
                let request = calc_host::ProjectionRequest { cells: vec![CellKey::new(id, 2, 1).unwrap()] };
                let page = calc_host::project(b.host(), &request).unwrap();
                assert!(matches!(page.cells()[0].value(), calc_host::ProjectedValue::Empty));
            });
            assert_eq!(live(h), [Some(1.), None]);
        }
        let saved = back.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            let series = &b.host().model().definitions().charts(id)[0].plots[0].series[0];
            let data = series.values.as_ref().unwrap();
            assert_eq!(data.formula.as_deref(), Some("Sheet1!$A$1:$A$2"));
            assert!(data.cache.len() <= 2);
            [0, 1].map(|i| data.cache.get(i).and_then(Option::as_deref).map(|s| s.parse::<f64>().unwrap()))
        });
        println!("Chart before reopening: {chart_before_open}, live [1, blank], saved {saved:?}");
        saved
    });
    assert_eq!(points[0], [Some(1.), None]);
    assert_eq!(points[1], points[0]);
}

// Only the labels spill. The two counts can update even when the file retains both old labels.
#[test]
fn shortened_chart_labels() {
    let (start, sheet) = blank();
    let at = |r, c| Key(sheet.0, sheet.1, r, c);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    {
        let port = connect(&start);
        let mut edit = edits(&start, &port);
        edit(vec![
            put(1, 4, "Wren"), put(1, 5, "29"), put(2, 4, "Robin"), put(2, 5, "37"),
            put(1, 1, "=FILTER(D1:D2,E1:E2>0)"),
            put(1, 2, "=SUMIF(D1:D2,A1,E1:E2)"), put(2, 2, "=SUMIF(D1:D2,A2,E1:E2)"),
        ]).unwrap();
        edit(vec![Change::Model(ModelChange::InsertChart {
            selected: Area(at(1, 1), at(2, 2)), chart: ChartChoice::Column,
            shown: Area(at(7, 1), at(27, 16)), by_rows: Some(false),
        })]).unwrap();
    }
    let saved = |h: &SkinHost| h.with_session(SelectionCause::Open, |b| {
        let id = b.host().sheets()[0].id();
        let series = &b.host().model().definitions().charts(id)[0].plots[0].series[0];
        let labels = series.categories.as_ref().unwrap();
        let counts = series.values.as_ref().unwrap();
        assert_eq!(labels.formula.as_deref(), Some("Sheet1!$A$1:$A$2"));
        assert_eq!(counts.formula.as_deref(), Some("Sheet1!$B$1:$B$2"));
        assert!(labels.cache.len() <= 2);
        assert_eq!(counts.cache.len(), 2);
        let names = [0, 1].map(|i| labels.cache.get(i).cloned().flatten());
        let values = [0, 1].map(|i| counts.cache[i].as_ref().unwrap().parse::<f64>().unwrap());
        (names, values)
    });
    let host = reopen_survey(&start);
    assert_eq!(saved(&host), ([Some("Wren".into()), Some("Robin".into())], [29., 37.]));
    edits(&host, &connect(&host))(vec![put(1, 5, "0")]).unwrap();
    let back = reopen_survey(&host);
    for h in [&host, &back] {
        h.with_session(SelectionCause::Open, |b| {
            let id = b.host().sheets()[0].id();
            assert_eq!(calculated(b, CellKey::new(id, 1, 2).unwrap()), 37.);
            assert_eq!(calculated(b, CellKey::new(id, 2, 2).unwrap()), 0.);
            let charts = b.host().charts(id).0;
            let live = &charts[0].plots[0].series[0];
            assert!(!live.cached);
            assert_eq!(live.values, [Some(37.), Some(0.)]);
            assert_eq!(calc_host::chart::text_of(live.categories[0].as_ref().unwrap()), "Robin");
            assert!(live.categories[1].is_none());
        });
    }
    let (labels, counts) = saved(&back);
    assert_eq!(counts, [37., 0.]);
    assert_eq!(labels, [Some("Robin".into()), None]);
}

// Renaming the first site must not redirect a reference to the second site's exact name.
#[test]
fn two_site_tabs() {
    let results = ["Kïr", "Kır"].map(|name| {
        let (host, first) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: first })]).unwrap();
        let other = host.read_session(|b| Sheet::of(b.host().sheets()[1].id())).unwrap();
        let rename = |sheet, text: &str| Change::Model(ModelChange::RenameSheet { sheet, name: text.into() });
        let put = |s: Sheet, c, text: &str| Change::Model(ModelChange::Enter {
            at: Key(s.0, s.1, 1, c), text: text.into(), over: false,
        });
        edit(vec![rename(other, "Kir")]).unwrap();
        edit(vec![put(first, 1, "11"), put(other, 1, "29")]).unwrap();
        edit(vec![put(first, 2, "=A1+Kir!A1")]).unwrap();
        let read = |h: &SkinHost, label: &str| h.read_session(|b| {
            let tabs = b.host().sheets();
            for (tab, text, count) in [(&tabs[0], label, "11"), (&tabs[1], "Kir", "29")] {
                assert_eq!(tab.name().text().to_string_lossy(), text);
                let key = CellKey::new(tab.id(), 1, 1).unwrap();
                assert_eq!(b.host().model().cell(key).cloned(), calc_host::interpret_entry(count).unwrap());
            }
            let total = CellKey::new(tabs[0].id(), 1, 2).unwrap();
            (b.host().shown_formula(total).unwrap(), calculated(b, total))
        }).unwrap();
        let original = read(&host, "Sheet1");
        assert_eq!(original, ("=A1+Kir!A1".into(), 40.));
        edit(vec![rename(first, name)]).unwrap();
        let renamed = read(&host, name);
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        run(Operation::Undo);
        assert_eq!(read(&host, "Sheet1"), original);
        run(Operation::Redo);
        assert_eq!(read(&host, name), renamed);
        run(Operation::CalculateFull);
        assert_eq!(read(&host, name), renamed);
        assert_eq!(read(&reopen_survey(&host), name), renamed);
        // Restore the original spelling by hand instead of undoing the rename.
        edit(vec![rename(first, "Sheet1")]).unwrap();
        let restored = read(&host, "Sheet1");
        assert_eq!(read(&reopen_survey(&host), "Sheet1"), restored);
        println!("{name} and Kir: after rename {renamed:?}, after restoring Sheet1 {restored:?}");
        (original, renamed, restored)
    });
    for (original, renamed, restored) in results {
        assert_eq!(restored, original);
        assert_eq!(renamed, original);
    }
}

// The tab both formulas name survives. Neither formula should change.
#[test]
fn surviving_site() {
    for name in ["Kïr", "Kır"] {
        let (host, first) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let tab = |i: usize| host.read_session(|b| Sheet::of(b.host().sheets()[i].id())).unwrap();
        let put = |s: Sheet, c, text: &str| Change::Model(ModelChange::Enter {
            at: Key(s.0, s.1, 1, c), text: text.into(), over: false,
        });
        edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: first })]).unwrap();
        let second = tab(1);
        edit(vec![Change::Model(ModelChange::RenameSheet { sheet: second, name: "Kir".into() })]).unwrap();
        let formula = "=IFERROR(Kir!A1,0)+1";
        edit(vec![put(first, 1, "11"), put(second, 1, "29")]).unwrap();
        edit(vec![put(first, 2, formula), put(second, 2, formula)]).unwrap();
        let read = |h: &SkinHost| h.read_session(|b| [0, 1].map(|i| {
            let at = CellKey::new(b.host().sheets()[i].id(), 1, 2).unwrap();
            (b.host().shown_formula(at).unwrap(), calculated(b, at))
        })).unwrap();
        assert_eq!(read(&host), [(formula.into(), 30.), (formula.into(), 30.)]);
        edit(vec![Change::Model(ModelChange::RenameSheet { sheet: first, name: name.into() })]).unwrap();
        edit(vec![Change::Model(ModelChange::CopySheet { sheet: first, before: None })]).unwrap();
        let copy = tab(2);
        edit(vec![Change::Model(ModelChange::DeleteSheet { sheet: first, confirmed: true })]).unwrap();
        assert_eq!([tab(0), tab(1)], [second, copy]);
        edit(vec![put(second, 1, "53"), put(copy, 1, "7")]).unwrap();
        let live = read(&host);
        let opened = read(&reopen_survey(&host));
        println!("Removed {name}, Kir and the copy: live {live:?}, reopened {opened:?}");
        let expected = [(formula.into(), 54.), (formula.into(), 54.)];
        assert_eq!(opened, expected);
        assert_eq!(live, expected);
    }
}

// A sheet-local constant must survive a copy even when another spelling resolves to it.
#[test]
fn copied_local_name() {
    for (global, refers_to) in [("Æther", "=Sheet1!$A$1"), ("Aether", "=11"), ("Aether", "=Sheet1!$A$1")] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let put = |s: Sheet, col, text: &str| Change::Model(ModelChange::Enter {
            at: Key(s.0, s.1, 1, col), text: text.into(), over: false,
        });
        let define = |scope, name: &str, formula: &str| Change::Model(ModelChange::Name {
            scope, change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
        });
        edit(vec![put(sheet, 1, "11")]).unwrap();
        edit(vec![define(NameScope::Workbook, global, refers_to)]).unwrap();
        edit(vec![define(NameScope::Sheet(sheet), "Æther", "=29")]).unwrap();
        edit(vec![put(sheet, 2, "=Æther")]).unwrap();
        let read = |h: &SkinHost, i: usize| h.read_session(|b| {
            let at = CellKey::new(b.host().sheets()[i].id(), 1, 2).unwrap();
            assert_eq!(b.host().shown_formula(at).as_deref(), Some("=Æther"));
            calculated(b, at)
        }).unwrap();
        assert_eq!(read(&host, 0), 29.);
        edit(vec![Change::Model(ModelChange::CopySheet { sheet, before: None })]).unwrap();
        let copied = read(&host, 1);
        let copy = host.read_session(|b| Sheet::of(b.host().sheets()[1].id())).unwrap();
        edit(vec![put(copy, 1, "47")]).unwrap();
        let edited = read(&host, 1);
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        run(Operation::Undo);
        assert_eq!(read(&host, 1), copied);
        run(Operation::Redo);
        assert_eq!(read(&host, 1), edited);
        let back = reopen_survey(&host);
        assert_eq!(read(&back, 0), 29.);
        let reopened = read(&back, 1);
        println!("Workbook {global} {refers_to}: copied {copied}, edited {edited}, reopened {reopened}");
        assert_eq!([copied, edited, reopened], [29.; 3]);
    }
}

// Excel set 32: with no local name at entry, this stays bound to the workbook after either rename.
#[test]
fn name_qualifier() {
    let results = [false, true].map(|rename| [false, true].map(|on_second| {
        let (host, first) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let put = |s: Sheet, row, col, text: &str| Change::Model(ModelChange::Enter {
            at: Key(s.0, s.1, row, col), text: text.into(), over: false,
        });
        let define = |scope, formula: &str| Change::Model(ModelChange::Name {
            scope, change: NameChange::Define { name: "Robins".into(), formula: formula.into(), comment: None },
        });
        edit(vec![Change::Model(ModelChange::InsertWorksheetAfter { after: first })]).unwrap();
        let second = host.read_session(|b| Sheet::of(b.host().sheets()[1].id())).unwrap();
        edit(vec![put(first, 1, 1, "11"), put(first, 2, 1, "29")]).unwrap();
        edit(vec![define(NameScope::Workbook, "=Sheet1!$A$1")]).unwrap();
        edit(vec![put(second, 1, 2, "=Sheet1!Robins")]).unwrap();
        let read = |h: &SkinHost| h.read_session(|b| {
            let at = CellKey::new(b.host().sheets()[1].id(), 1, 2).unwrap();
            (b.host().shown_formula(at).unwrap(), calculated(b, at))
        }).unwrap();
        let before = read(&host);
        assert_eq!(before, ("=[0]!Robins".into(), 11.)); // No file name supplied to this session.
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        if rename {
            for (name, to) in [("Robins", "ROBINS"), ("ROBINS", "Robins")] {
                edit(vec![Change::Model(ModelChange::Name {
                    scope: NameScope::Workbook, change: NameChange::Rename { name: name.into(), to: to.into() },
                })]).unwrap();
                assert_eq!(read(&host), (format!("=[0]!{to}"), 11.));
            }
        }
        let prior = read(&host);
        let scope = NameScope::Sheet(if on_second { second } else { first });
        edit(vec![define(scope, "=Sheet1!$A$2")]).unwrap();
        let live = read(&host);
        run(Operation::Undo);
        assert_eq!(read(&host), prior);
        run(Operation::Redo);
        assert_eq!(read(&host), live);
        edit(vec![put(first, 2, 1, "47")]).unwrap();
        run(Operation::CalculateFull);
        let opened = read(&reopen_survey(&host));
        assert_eq!(opened, read(&host));
        println!("Case changed and restored: {rename}, local on Sheet2: {on_second}, before {prior:?}, local {live:?}, reopened {opened:?}");
        if rename {
            edit(vec![put(second, 1, 2, "=Sheet1!Robins")]).unwrap();
            assert_eq!(read(&reopen_survey(&host)).1, if on_second { 11. } else { 47. });
        }
        (live.1, opened.1)
    }));
    assert_eq!(results[0], [(11., 11.); 2]);
    assert_eq!(results[1], results[0]);
}

// Saving a change to Birds while its readers wait must not resurrect their old file results.
#[test]
fn saving_birds() {
    saving_counts(false);
}

// A filter changes the answer without changing any of the source cells either.
#[test]
fn saving_subtotals() {
    saving_counts(true);
}

fn saving_counts(filter: bool) {
    use calc_host::{CalcMode, ProjectedValue, ProjectionRequest, SpreadsheetFormat};

    let classic = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let (start, s) = blank();
    let port = classic(&start);
    let mut edit = edits(&start, &port);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(s.0, s.1, r, c), text: text.into(), over: false,
    });
    let (formula, before) = if filter {
        edit(vec![put(1, 3, "7"), put(1, 4, "Bird"), put(1, 5, "Seen"), put(2, 4, "Robin"),
            put(2, 5, "11"), put(3, 4, "Wren"), put(3, 5, "29")]).unwrap();
        edit(vec![Change::Model(ModelChange::ToggleAutoFilter {
            selected: Area(Key(s.0, s.1, 1, 4), Key(s.0, s.1, 3, 5)),
        })]).unwrap();
        ("=SUBTOTAL(9,E$2:E$3)", 40.)
    } else {
        edit(vec![put(1, 1, "11"), put(2, 1, "29"), put(1, 3, "7")]).unwrap();
        edit(vec![Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: "Birds".into(), formula: "=Sheet1!$A$1".into(), comment: None },
        })]).unwrap();
        ("=Birds", 11.)
    };
    edit((1..=65).map(|r| put(r, 2, formula)).collect()).unwrap();
    let mut base = Vec::new();
    start.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut base).unwrap());

    let mut old = Vec::new();
    for extra in [true, false] {
        let window = WireSession::open_blank(Default::default()).unwrap();
        let host = window.host();
        host.follow_active_workbook();
        let p = classic(host);
        p.welcome().unwrap();
        let open = WorkbookRequest::Open { name: "Survey.xlsx".into() };
        let reply = p.handle(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(open)), bytes: Some(base.clone()) });
        assert!(matches!(reply.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))));
        host.set_file_location("Survey.xlsx".into());
        settle(&window);
        let sheet = host.read_session(|b| b.host().sheets()[0].id()).unwrap();
        let cells = (1..=65).map(|r| CellKey::new(sheet, r, 2).unwrap()).collect::<Vec<_>>();
        let s = Sheet::of(sheet);
        if extra {
            edits(host, &p)(vec![Change::Model(ModelChange::Enter {
                at: Key(s.0, s.1, 1, 3), text: "13".into(), over: false,
            })]).unwrap();
        }
        host.read_session(|b| {
            assert_eq!(b.calc_mode(), CalcMode::Automatic);
            for &at in &cells { assert_eq!(calculated(b, at), before); }
        }).unwrap();
        let change = if filter {
            ModelChange::SetColumnFilter {
                at: Key(s.0, s.1, 1, 4), values: vec!["Wren".into()], blank: false, clear: false,
            }
        } else {
            ModelChange::Name {
                scope: NameScope::Workbook,
                change: NameChange::SetFormula { name: "Birds".into(), formula: "=Sheet1!$A$2".into(), comment: None },
            }
        };
        let stamp = p.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        // Do not advance the second calculation turn before Save.
        p.commit(Batch {
            id: "2".into(), workbook: Some(stamp.workbook), base: Some(stamp.model),
            expects: vec![], selection_seq: None, label: None,
            changes: vec![Change::Model(change)],
        }).unwrap();
        assert!(host.has_pending_calculation());
        host.read_session(|b| {
            let page = calc_host::project(b.host(), &ProjectionRequest { cells: cells.clone() }).unwrap();
            assert!(page.cells().iter().all(|c| matches!(c.value(), ProjectedValue::Stale(_))));
        }).unwrap();
        let save = || {
            let mut bytes = Vec::new();
            assert!(host.save_as("Survey.xlsx", SpreadsheetFormat::Xlsx, |data| {
                bytes = data.to_vec(); Ok(())
            }).unwrap());
            let mut b = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
            let id = b.host().sheets()[0].id();
            let sheet = b.host().loaded().sheet(id).unwrap();
            let saved = (1..=65).map(|r| {
                sheet.formula(r, 2).unwrap().cache().map(|c| c.value().to_value().as_number().unwrap())
            }).collect::<Vec<_>>();
            assert!(b.dispatch(calc_host::SkinIntent::Rebuild).accepted());
            while b.has_pending_calculation() { b.advance_calculation(); }
            for r in 1..=65 { assert_eq!(calculated(&b, CellKey::new(id, r, 2).unwrap()), 29.); }
            saved
        };
        let first = save();
        settle(&window);
        host.read_session(|b| for &at in &cells { assert_eq!(calculated(b, at), 29.); }).unwrap();
        let stale = first.iter().filter(|v| v.is_some_and(|x| x != 29.)).count();
        println!("C1 changed: {extra}, first save: {stale} old, {} absent, now unsaved: {}",
            first.iter().filter(|v| v.is_none()).count(), host.file().unwrap().unsaved);
        assert_eq!(save(), vec![Some(29.); 65]);
        old.push(stale);
    }
    assert_eq!(old, [0, 0]);
}

// A local Größe does not hide the workbook's GRÖSSE. Excel 16.0.20326, dc-cpr.
#[test]
fn let_workbook_name() {
    use calc_host::{ProjectedValue, ProjectionRequest};

    let mut results = Vec::new();
    for route in ["entry", "apply", "rename"] {
        let (host, sheet) = blank();
        let port = host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&host, &port);
        let at = |col| Key(sheet.0, sheet.1, 1, col);
        let put = |col, text: &str| Change::Model(ModelChange::Enter { at: at(col), text: text.into(), over: false });
        let name = |change| Change::Model(ModelChange::Name { scope: NameScope::Workbook, change });
        let (defined, target) = match route {
            "entry" => ("Größe", "GRÖSSE"),
            "apply" => ("GRÖSSE", "A1"),
            _ => ("Seen", "Seen"),
        };
        edit(vec![put(1, "99")]).unwrap();
        edit(vec![name(NameChange::Define {
            name: defined.into(), formula: if route == "entry" { "=99" } else { "=Sheet1!$A$1" }.into(), comment: None,
        })]).unwrap();
        edit(vec![
            put(2, &format!("=LET(Größe,21,{target}*2)")),
            put(3, &format!("=IFERROR(LET(Größe,2,{target}*Größe),0)")),
            put(4, &format!("={defined}*2")),
            put(5, "=LET(Größe,21,GRÖßE*2)"),
            put(6, &format!("=LET(Größe,21,Sheet1!{defined}*2)")),
        ]).unwrap();
        let read = |h: &SkinHost, expected| h.read_session(|b| {
            let cell = |col| CellKey::new(b.host().sheets()[0].id(), 1, col).unwrap();
            assert_eq!(calculated(b, cell(4)), expected);
            assert_eq!(calculated(b, cell(5)), 42.);
            assert_eq!(calculated(b, cell(6)), expected);
            let page = calc_host::project(b.host(), &ProjectionRequest { cells: vec![cell(2)] }).unwrap();
            let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else { panic!("no fresh answer") };
            (b.host().shown_formula(cell(2)).unwrap(), value.as_number(), value.as_error(), calculated(b, cell(3)))
        }).unwrap();
        let before = read(&host, 198.);
        let run = |op| { port.run(op).unwrap(); while host.advance() {} };
        if route != "entry" {
            assert_eq!((before.1, before.2, before.3), (Some(198.), None, 198.));
            let change = if route == "apply" {
                Change::Model(ModelChange::ApplyNames {
                    areas: vec![Area(at(2), at(3))], names: vec!["GRÖSSE".into()], absolute_only: false,
                })
            } else {
                name(NameChange::Rename { name: "Seen".into(), to: "GRÖSSE".into() })
            };
            edit(vec![change]).unwrap();
            let changed = read(&host, 198.);
            run(Operation::Undo);
            assert_eq!(read(&host, 198.), before);
            run(Operation::Redo);
            assert_eq!(read(&host, 198.), changed);
        }
        let live = read(&host, 198.);
        let expected = if route == "entry" { 198. } else { 94. };
        edit(vec![put(1, "47")]).unwrap();
        run(Operation::CalculateFull);
        let opened = read(&reopen_survey(&host), expected);
        assert_eq!(opened, read(&host, expected));
        println!("{route}: before {before:?}, now {live:?}, reopened {opened:?}, expected {expected}");
        results.push((live.1, live.3, opened.1, opened.3));
    }
    assert_eq!(results, [198., 94., 94.].map(|n| (Some(198.), 198., Some(n), n)));
}

// Reapply should follow site 2 when the formula moves it up and leaves a blank below.
#[test]
fn reapply_shorter_list() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut results = Vec::new();
    for route in ["fresh", "reopen after shrinking", "reopen before shrinking"] {
        let (start, s) = blank();
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let read = |h: &SkinHost| h.read_session(|b| {
            let id = b.host().sheets()[0].id();
            let hidden = &b.host().model().definitions().auto_filter(id).unwrap().filtered_rows;
            let values = [5, 6, 7].map(|c| calculated(b, CellKey::new(id, 1, c).unwrap()));
            (hidden.iter().copied().collect::<Vec<_>>(), values)
        }).unwrap();
        {
            let port = connect(&start);
            let mut edit = edits(&start, &port);
            edit(vec![put(1, 1, "Site"), put(1, 2, "Birds"), put(2, 2, "11"), put(3, 2, "29"),
                put(1, 4, "2"), put(2, 1, "=SEQUENCE(D1,1,3-D1)"), put(1, 5, "=SUBTOTAL(109,B2:B3)"),
                put(1, 6, "=COUNTBLANK(A2:A3)"), put(1, 7, "=SUMIF(A2:A3,2,B2:B3)")]).unwrap();
            edit(vec![Change::Model(ModelChange::ToggleAutoFilter { selected: Area(at(1, 1), at(3, 2)) })]).unwrap();
            edit(vec![Change::Model(ModelChange::SetColumnFilter {
                at: at(1, 1), values: vec!["2".into()], blank: false, clear: false,
            })]).unwrap();
        }
        let h = if route == "fresh" { start } else { reopen_survey(&start) };
        assert_eq!(read(&h), (vec![2], [29., 0., 29.]));
        edits(&h, &connect(&h))(vec![put(1, 4, "1")]).unwrap();
        let h = if route == "reopen after shrinking" { reopen_survey(&h) } else { h };
        let p = connect(&h);
        let run = |op| { p.run(op).unwrap(); while h.advance() {} };
        run(Operation::CalculateFull);
        let before = read(&h);
        assert_eq!(before, (vec![2], [29., 1., 11.]));
        let q = query::ColumnEntries { at: at(1, 1), use_validation: true };
        let choices = p.ask(q.request(), BUDGET).map(|reply| {
            let menu = query::ColumnEntries::decode(reply).unwrap().body.filter.unwrap();
            (menu.values, menu.blank)
        });
        let apply = || vec![Change::Model(ModelChange::ReapplyFilter { at: at(1, 1) })];
        let result = edits(&h, &p)(apply());
        let live = read(&h);
        if result.is_ok() {
            run(Operation::Undo);
            assert_eq!(read(&h), before);
            run(Operation::Redo);
            assert_eq!(read(&h), live);
        }
        let back = reopen_survey(&h);
        assert_eq!(read(&back), live);
        edits(&back, &connect(&back))(apply()).unwrap();
        assert_eq!(read(&back), (vec![3], [11., 1., 11.]));
        println!("{route}: choices {choices:?}, Reapply {result:?}, hidden rows and counts {live:?}, retry {:?}", read(&back));
        results.push((choices.ok(), result.is_ok(), live));
    }
    let choices = Some((vec![("2".into(), true)], Some(false)));
    assert_eq!(results, vec![(choices, true, (vec![3], [11., 1., 11.])); 3]);
}

// In a named file FORMULATEXT must give the same text as the Formula Bar.
#[test]
fn formula_bar_text() {
    use calc_host::{ProjectedValue, ProjectionRequest};
    let file = "Birds.xlsx";
    let open = |data| {
        let mut b = HostSession::open_named(Arc::new(MemorySource::new(data)), &Default::default(), Default::default(), file).unwrap();
        assert!(b.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while b.has_pending_calculation() { b.advance_calculation(); }
        SkinHost::new(b)
    };
    let h = open(blank_package());
    let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&h, &p);
    let sheet = h.read_session(|b| Sheet::of(b.host().sheets()[0].id())).unwrap();
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(sheet.0, sheet.1, r, c), text: text.into(), over: false,
    });
    edit(vec![put(1, 1, "11")]).unwrap();
    edit(vec![Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: "Robins".into(), formula: "=Sheet1!$A$1".into(), comment: None },
    })]).unwrap();
    edit(vec![put(1, 2, "=Robins"), put(2, 2, "=Sheet1!Robins")]).unwrap();
    let bar = |host: &SkinHost, r| host.read_session(|b| {
        b.host().shown_formula(CellKey::new(b.host().sheets()[0].id(), r, 2).unwrap()).unwrap()
    }).unwrap();
    for r in 1..=2 {
        let shown = bar(&h, r);
        edit(vec![put(r, 3, &format!("=FORMULATEXT(B{r})")),
            put(r, 4, &format!("=IF(EXACT(C{r},\"{shown}\"),B{r},0)"))]).unwrap();
    }
    let read = |host: &SkinHost, expected| [1, 2].map(|r| {
        let shown = bar(host, r);
        host.read_session(|b| {
            let cell = |c| CellKey::new(b.host().sheets()[0].id(), r, c).unwrap();
            assert_eq!(calculated(b, cell(2)), expected);
            let page = calc_host::project(b.host(), &ProjectionRequest { cells: vec![cell(3)] }).unwrap();
            let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else { panic!("no fresh text") };
            let text = value.as_text().unwrap().to_string_lossy();
            let audit = calculated(b, cell(4));
            println!("B{r}: bar {shown}, FORMULATEXT {text}, result {expected}, audit {audit}");
            (shown, text, audit)
        }).unwrap()
    });
    let before = read(&h, 11.);
    edit(vec![put(1, 1, "47")]).unwrap();
    let live = read(&h, 47.);
    p.run(Operation::Undo).unwrap(); while h.advance() {}
    assert_eq!(read(&h, 11.), before);
    p.run(Operation::Redo).unwrap(); while h.advance() {}
    assert_eq!(read(&h, 47.), live);
    let mut bytes = Vec::new();
    assert!(h.save_as(file, calc_host::SpreadsheetFormat::Xlsx, |data| { bytes = data.to_vec(); Ok(()) }).unwrap());
    assert_eq!(read(&open(bytes), 47.), live);
    for (rows, value) in [(before, 11.), (live, 47.)] {
        for (shown, text, audit) in rows { assert_eq!((text, audit), (shown, value)); }
    }
}

// The name being assigned by LET is not yet in scope in its own value.
// Renaming a table must not turn that value into an earlier local name.
#[test]
fn table_scope() {
    table_scope_trial(false);
}

#[test]
fn copied_table_scope() {
    table_scope_trial(true);
}

fn table_scope_trial(copy: bool) {
    let (h, s) = blank();
    let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&h, &p);
    let at = |r, c| Key(s.0, s.1, r, c);
    let put = |at, text: &str| Change::Model(ModelChange::Enter { at, text: text.into(), over: false });
    let rename = |name: &str| Change::Model(ModelChange::ChangeTable {
        at: at(2, 3), change: TableEdit::Rename(name.into()),
    });
    edit(vec![put(at(1, 3), "Count"), put(at(2, 3), "7"), put(at(3, 3), "22")]).unwrap();
    edit(vec![Change::Model(ModelChange::CreateTable {
        selected: Area(at(1, 3), at(3, 3)), headers: true, style: None, name: Some("Birds".into()),
    })]).unwrap();
    let local = if copy { "Birds3" } else { "Finch" };
    let formula = |source| format!("=LET({local},11,Birds,SUM({source}),Birds+{local})");
    edit(vec![put(at(1, 5), &formula("Birds")), put(at(2, 5), &formula("Birds[]"))]).unwrap();
    let read = |host: &SkinHost, index: usize| host.read_session(|b| {
        let id = b.host().sheets()[index].id();
        let table = b.host().model().definitions().tables().iter().find(|t| t.sheet == id).unwrap();
        [1, 2].map(|r| {
            let key = CellKey::new(id, r, 5).unwrap();
            let value = calculated(b, key);
            println!("{} E{r}: {} gives {value}", table.display_name, b.host().shown_formula(key).unwrap());
            value
        })
    }).unwrap();
    let run = |op| { p.run(op).unwrap(); while h.advance() {} };
    assert_eq!(read(&h, 0), [40., 40.]);
    let target = usize::from(copy);
    edit(vec![if copy { Change::Model(ModelChange::CopySheet { sheet: s, before: None }) } else { rename(local) }]).unwrap();
    let renamed = read(&h, target);
    run(Operation::Undo);
    assert_eq!(read(&h, 0), [40., 40.]);
    run(Operation::Redo);
    assert_eq!(read(&h, target), renamed);
    let sheet = h.read_session(|b| {
        let id = b.host().sheets()[target].id();
        let table = b.host().model().definitions().tables().iter().find(|t| t.sheet == id).unwrap();
        if copy { assert_ne!(table.display_name, "Birds"); } else { assert_eq!(table.display_name, local); }
        Sheet::of(id)
    }).unwrap();
    edit(vec![put(Key(sheet.0, sheet.1, 2, 3), "15")]).unwrap();
    run(Operation::CalculateFull);
    let edited = read(&h, target);
    let back = reopen_survey(&h);
    assert_eq!(read(&back, target), edited);
    if copy {
        assert_eq!(read(&back, 0), [40., 40.]);
    } else {
        edit(vec![rename("Birds")]).unwrap();
        assert_eq!(read(&reopen_survey(&h), 0), edited);
    }
    assert_eq!([renamed, edited], [[40., 40.], [48., 48.]]);
}

// The original G1 already reads cell K3 before any copy exists.
#[test]
fn copied_table_address() {
    let mut results = Vec::new();
    for name in ["K_", "K"] {
        for remove in [true, false] {
            let (h, s) = blank();
            let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
            let mut edit = edits(&h, &p);
            let at = |r, c| Key(s.0, s.1, r, c);
            let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
            let run = |op| { p.run(op).unwrap(); while h.advance() {} };
            let read = |host: &SkinHost, expected| host.read_session(|b| {
                let key = |r| CellKey::new(b.host().sheets()[0].id(), r, 7).unwrap();
                assert_eq!(calculated(b, key(2)), expected);
                let value = calculated(b, key(1));
                println!("{name} delete={remove}: {} gives {value}, fixed reference gives {expected}", b.host().shown_formula(key(1)).unwrap());
                value
            }).unwrap();
            edit(vec![put(1, 1, "Count"), put(2, 1, "11"), put(3, 11, "47"),
                      put(1, 7, "=IFERROR(K3,0)"), put(2, 7, "=IFERROR($K$3,0)")]).unwrap();
            let from = Area(at(1, 1), at(2, 1));
            edit(vec![Change::Model(ModelChange::CreateTable {
                selected: from, headers: true, style: None, name: Some(name.into()),
            })]).unwrap();
            assert_eq!(read(&h, 47.), 47.);
            let change = if remove {
                edit(vec![Change::Model(ModelChange::CopySheet { sheet: s, before: None })]).unwrap();
                let copy = h.read_session(|b| Sheet::of(b.host().sheets()[1].id())).unwrap();
                ModelChange::DeleteSheet { sheet: copy, confirmed: true }
            } else {
                let workbook = p.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
                p.run(Operation::CopyCells { workbook, copy: 1, from }).unwrap();
                edit(vec![Change::Model(ModelChange::PasteCopied {
                    copy: 1, to: Area(at(1, 4), at(1, 4)),
                    contents: PasteContents::Special { part: PastePart::All, transpose: false, skip_blanks: false, arithmetic: None },
                })]).unwrap();
                ModelChange::ChangeTable { at: at(2, 4), change: TableEdit::Rename("Robins".into()) }
            };
            assert_eq!(read(&h, 47.), 47.);
            edit(vec![Change::Model(change)]).unwrap();
            let changed = read(&h, 47.);
            run(Operation::Undo);
            assert_eq!(read(&h, 47.), 47.);
            run(Operation::Redo);
            assert_eq!(read(&h, 47.), changed);
            if !remove { edit(vec![put(2, 4, "29")]).unwrap(); }
            let copied = read(&h, 47.);
            edit(vec![put(3, 11, "53")]).unwrap();
            run(Operation::CalculateFull);
            let last = read(&h, 53.);
            assert_eq!(read(&reopen_survey(&h), 53.), last);
            results.push([changed, copied, last]);
        }
    }
    assert_eq!(results, [[47., 47., 53.]; 4]);
}

// The space before ] resolves to Count before B joins the table. A never leaves it.
#[test]
fn resize_count() {
    let mut results = Vec::new();
    for heading_first in [false, true] {
        let (h, s) = blank();
        let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let resize = |last| Change::Model(ModelChange::ChangeTable {
            at: at(2, 1), change: TableEdit::Resize(Area(at(1, 1), at(2, last))),
        });
        let run = |op| { p.run(op).unwrap(); while h.advance() {} };
        let read = |host: &SkinHost, wide, expected| host.read_session(|b| {
            let table = &b.host().model().definitions().tables()[0];
            assert_eq!(table.columns, if wide { vec!["Count", "Count "] } else { vec!["Count"] });
            let key = |r| CellKey::new(b.host().sheets()[0].id(), r, 6).unwrap();
            assert_eq!(calculated(b, key(2)), expected);
            let value = calculated(b, key(1));
            println!("heading first={heading_first}, wide={wide}: {} gives {value}, Count gives {expected}", b.host().shown_formula(key(1)).unwrap());
            value
        }).unwrap();
        edit(vec![put(1, 1, "Count"), put(1, 2, "Other"), put(2, 1, "11"), put(2, 2, "29")]).unwrap();
        edit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(at(1, 1), at(2, 1)), headers: true, style: None, name: Some("Birds".into()),
        })]).unwrap();
        edit(vec![put(1, 6, "=IFERROR(SUM(Birds[Count ]),0)"), put(2, 6, "=SUM(Birds[Count])")]).unwrap();
        assert_eq!(read(&h, false, 11.), 11.);
        let heading = put(1, 2, "Count ");
        for change in if heading_first { [heading, resize(2)] } else { [resize(2), heading] } {
            edit(vec![change]).unwrap();
        }
        let joined = read(&h, true, 11.);
        edit(vec![resize(1)]).unwrap();
        let restored = read(&h, false, 11.);
        run(Operation::Undo);
        assert_eq!(read(&h, true, 11.), joined);
        run(Operation::Redo);
        assert_eq!(read(&h, false, 11.), restored);
        edit(vec![put(2, 1, "47")]).unwrap();
        run(Operation::CalculateFull);
        let last = read(&h, false, 47.);
        assert_eq!(read(&reopen_survey(&h), false, 47.), last);
        results.push([joined, restored, last]);
    }
    assert_eq!(results, [[11., 11., 47.]; 2]);
}

// A lost reference in the column rule can reach rows added after the resize.
#[test]
fn resize_count_column() {
    let mut results = Vec::new();
    for field in ["Count", "Count "] {
        let (h, s) = blank();
        let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let read = |host: &SkinHost, r| host.read_session(|b| {
            let key = CellKey::new(b.host().sheets()[0].id(), r, 2).unwrap();
            let count = calculated(b, key);
            println!("B{r}: {} gives {count}", b.host().shown_formula(key).unwrap());
            count
        }).unwrap();
        edit(vec![put(1, 1, "Count"), put(1, 2, "Double"), put(1, 3, "Count "), put(2, 1, "11"), put(2, 3, "29")]).unwrap();
        edit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(at(1, 1), at(2, 2)), headers: true, style: None, name: Some("Birds".into()),
        })]).unwrap();
        edit(vec![put(2, 2, &format!("=IFERROR(Birds[[#This Row],[{field}]]*2,0)"))]).unwrap();
        assert_eq!(read(&h, 2), 22.);
        for last in [3, 2] {
            edit(vec![Change::Model(ModelChange::ChangeTable {
                at: at(2, 1), change: TableEdit::Resize(Area(at(1, 1), at(2, last))),
            })]).unwrap();
        }
        let back = reopen_survey(&h);
        let sheet = back.read_session(|b| Sheet::of(b.host().sheets()[0].id())).unwrap();
        let port = back.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        edits(&back, &port)(vec![Change::Model(ModelChange::Enter {
            at: Key(sheet.0, sheet.1, 3, 1), text: "47".into(), over: false,
        })]).unwrap();
        let pair = [read(&back, 2), read(&back, 3)];
        let again = reopen_survey(&back);
        assert_eq!([read(&again, 2), read(&again, 3)], pair);
        results.push(pair);
    }
    assert_eq!(results, [[22., 94.]; 2]);
}

// A3 totals Robin in column B. Renaming B and restoring its name should never move that reference to A.
#[test]
fn total_heading() {
    let mut results = Vec::new();
    for hide in [true, false] {
        let (h, s) = blank();
        let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let show = |on| Change::Model(ModelChange::ChangeTable {
            at: at(2, 1), change: TableEdit::Set { option: TableOption::TotalRow, on },
        });
        let run = |op| { p.run(op).unwrap(); while h.advance() {} };
        let read = |host: &SkinHost, heading: &str, expected| host.read_session(|b| {
            let table = &b.host().model().definitions().tables()[0];
            assert_eq!(table.columns, ["Count ", heading]);
            let cell = |r, c| CellKey::new(b.host().sheets()[0].id(), r, c).unwrap();
            assert_eq!(calculated(b, cell(1, 6)), expected);
            assert_eq!(calculated(b, cell(3, 2)), expected);
            let value = calculated(b, cell(3, 1));
            println!("Hidden during rename: {hide}, B1={heading}, A3: {} gives {value}, B3 and F1 give {expected}",
                b.host().shown_formula(cell(3, 1)).unwrap());
            value
        }).unwrap();
        edit(vec![put(1, 1, "Count "), put(1, 2, "Robin"), put(2, 1, "11"), put(2, 2, "29")]).unwrap();
        edit(vec![Change::Model(ModelChange::CreateTable {
            selected: Area(at(1, 1), at(2, 2)), headers: true, style: None, name: Some("Birds".into()),
        })]).unwrap();
        edit(vec![show(true)]).unwrap();
        let formula = "=SUBTOTAL(109,Birds[Robin])";
        edit(vec![put(3, 1, formula), put(1, 6, formula)]).unwrap();
        assert_eq!(read(&h, "Robin", 29.), 29.);
        if hide { edit(vec![show(false)]).unwrap(); }
        edit(vec![put(1, 2, "Count")]).unwrap();
        if hide { edit(vec![show(true)]).unwrap(); }
        let renamed = read(&h, "Count", 29.);
        if !hide {
            run(Operation::Undo);
            assert_eq!(read(&h, "Robin", 29.), 29.);
            run(Operation::Redo);
            assert_eq!(read(&h, "Count", 29.), renamed);
        }
        edit(vec![put(1, 2, "Robin")]).unwrap();
        let restored = read(&h, "Robin", 29.);
        edit(vec![put(2, 2, "47")]).unwrap();
        run(Operation::CalculateFull);
        let last = read(&h, "Robin", 47.);
        assert_eq!(read(&reopen_survey(&h), "Robin", 47.), last);
        results.push([renamed, restored, last]);
    }
    assert_eq!(results, [[29., 29., 47.]; 2]);
}

// A reader of the saved results must not get the previous file's check after Save As.
#[test]
fn saved_file_name() {
    use calc_host::{CalcMode, ProjectedValue, ProjectionRequest, SpreadsheetFormat};
    let [window] = open_books([("Birds.xlsx", blank_package())]);
    let h = window.host();
    h.set_file_location("Birds.xlsx".into());
    settle(&window);
    let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(h, &p);
    let s = h.read_session(|b| Sheet::of(b.host().sheets()[0].id())).unwrap();
    let put = |c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(s.0, s.1, 1, c), text: text.into(), over: false,
    });
    edit(vec![put(1, "11")]).unwrap();
    edit(vec![Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: "Robins".into(), formula: "=Sheet1!$A$1".into(), comment: None },
    })]).unwrap();
    edit(vec![put(2, "=Sheet1!Robins"), put(3, "=FORMULATEXT(B1)"),
        put(4, "=IF(EXACT(C1,\"=Wren.xlsx!Robins\"),B1,0)")]).unwrap();
    let read = |b: &HostSession, file: &str, check| {
        assert_eq!(b.calc_mode(), CalcMode::Automatic);
        assert!(!b.has_pending_calculation());
        let key = |c| CellKey::new(b.host().sheets()[0].id(), 1, c).unwrap();
        let text = format!("={file}!Robins");
        assert_eq!(b.host().shown_formula(key(2)).unwrap(), text);
        assert_eq!(calculated(b, key(2)), 11.);
        let page = calc_host::project(b.host(), &ProjectionRequest { cells: vec![key(3)] }).unwrap();
        let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else { panic!("no fresh text") };
        assert_eq!(value.as_text().unwrap().to_string_lossy(), text);
        assert_eq!(calculated(b, key(4)), check);
    };
    let save = |file: &str, check| {
        let mut bytes = Vec::new();
        assert!(h.save_as(file, SpreadsheetFormat::Xlsx, |data| { bytes = data.to_vec(); Ok(()) }).unwrap());
        settle(&window);
        assert!(!h.file().unwrap().unsaved);
        h.read_session(|b| read(b, file, check)).unwrap();
        let mut b = HostSession::open_named(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default(), file).unwrap();
        let sheet = b.host().loaded().sheet(b.host().sheets()[0].id()).unwrap();
        let saved = |c| sheet.formula(1, c).unwrap().cache().map(|v| v.value().to_value());
        let text = saved(3).map(|v| v.as_text().unwrap().to_string_lossy());
        let number = saved(4).map(|v| v.as_number().unwrap());
        println!("{file}: live D1 {check}, saved C1 {text:?}, D1 {number:?}");
        assert!(b.dispatch(calc_host::SkinIntent::Rebuild).accepted());
        while b.has_pending_calculation() { b.advance_calculation(); }
        read(&b, file, check);
        (text, number)
    };
    assert_eq!(save("Birds.xlsx", 0.), (Some("=Birds.xlsx!Robins".into()), Some(0.)));
    let first = save("Wren.xlsx", 11.);
    assert_eq!(save("Wren.xlsx", 11.), (Some("=Wren.xlsx!Robins".into()), Some(11.)));
    assert!(first.0.is_none_or(|text| text == "=Wren.xlsx!Robins") && first.1.is_none_or(|n| n == 11.));
}

// A single paste across neighbouring tables must preserve both fields in names and arrays too.
#[test]
fn paired_headings() {
    let mut results = Vec::new();
    let want = |n| [n, n, n + 1., n, n + 1.];
    for split in [true, false] {
        let (h, s) = blank();
        let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let run = |op| { p.run(op).unwrap(); while h.advance() {} };
        let read = |host: &SkinHost, expected| host.read_session(|b| {
            let value = |r| calculated(b, CellKey::new(b.host().sheets()[0].id(), r, 7).unwrap());
            assert_eq!([value(1), value(3)], [expected; 2]);
            let name = b.host().model().definitions().names().iter().find(|n| n.name == "Flock").unwrap();
            let got = [2, 4, 5, 6, 7].map(value);
            println!("split={split}: G1 and G3 give {expected}, Flock={}, name and arrays {got:?}", name.formula);
            got
        }).unwrap();
        edit(vec![put(1, 1, "Robin"), put(1, 2, "Robin"), put(1, 3, "Finch"),
            put(2, 1, "11"), put(2, 2, "29"), put(2, 3, "47")]).unwrap();
        for (name, left, right) in [("Woods", 1, 1), ("Marsh", 2, 3)] {
            edit(vec![Change::Model(ModelChange::CreateTable {
                selected: Area(at(1, left), at(2, right)), headers: true, style: None, name: Some(name.into()),
            })]).unwrap();
        }
        let formula = "=SUM(Woods[Robin],Marsh[Robin])";
        edit(vec![Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Define { name: "Flock".into(), formula: formula.into(), comment: None },
        })]).unwrap();
        let array = format!("{formula}+{{0;1}}");
        edit(vec![put(1, 7, formula), put(2, 7, "=Flock"), put(3, 7, "=A2+B2"), put(4, 7, &array)]).unwrap();
        edit(vec![Change::Model(ModelChange::EnterLegacyArray {
            area: Area(at(6, 7), at(7, 7)), text: array,
        })]).unwrap();
        assert_eq!(read(&h, 40.), want(40.));
        let paste = |c, text: &str| Change::Model(ModelChange::PasteText { at: at(1, c), text: text.into() });
        let mut cells = vec![paste(1, "Wren"), paste(2, "Finch"), paste(3, "Robin")];
        if split { edit(vec![cells.remove(0)]).unwrap(); }
        edit(cells).unwrap();
        let pasted = read(&h, 40.);
        run(Operation::Undo);
        assert_eq!(read(&h, 40.), want(40.));
        run(Operation::Redo);
        let redone = read(&h, 40.);
        edit(vec![put(2, 2, "73")]).unwrap();
        run(Operation::CalculateFull);
        results.push([pasted, redone, read(&h, 84.), read(&reopen_survey(&h), 84.)]);
    }
    assert_eq!(results, [[want(40.), want(40.), want(84.), want(84.)]; 2]);
}

// A blank next to the copied number should affect only the cell under that blank.
#[test]
fn skip_line() {
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut results = Vec::new();
    for wide in [false, true] {
        let (h, s) = blank();
        let p = connect(&h);
        let mut edit = edits(&h, &p);
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let mut data = vec![put(2, 4, "47"), put(5, 4, "17"), put(5, 5, "31"), put(5, 7, "=SUM(D5:E5)")];
        for r in [2, 5, 6] {
            data.extend([put(r, 1, "29"), put(r, 2, "29"), put(r, 3, "47")]);
        }
        edit(data).unwrap();
        for (row, series) in [(2, 2), (5, 6)] {
            edit(vec![Change::Model(ModelChange::InsertSparklines {
                data: Area(at(series, 1), at(series, 3)), cells: Area(at(row, 4), at(row, 4)), kind: SparklineKind::Line,
            })]).unwrap();
        }
        let read = |host: &SkinHost| host.read_session(|b| {
            let sheet = b.host().sheets()[0].id();
            assert_eq!(calculated(b, CellKey::new(sheet, 5, 7).unwrap()), 78.);
            b.host().sparklines(sheet).into_iter().flat_map(|(_, lines)| lines)
                .find(|line| line.cell == CellKey::new(sheet, 5, 4).unwrap()).unwrap().values
        }).unwrap();
        let workbook = p.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        let from = Area(at(2, 4), at(2, if wide { 5 } else { 4 }));
        p.run(Operation::CopyCells { workbook, copy: 1, from }).unwrap();
        edit(vec![Change::Model(ModelChange::PasteCopied {
            copy: 1, to: Area(at(5, 4), at(5, 4)),
            contents: PasteContents::Special { part: PastePart::All, transpose: false, skip_blanks: true, arithmetic: None },
        })]).unwrap();
        assert_eq!(read(&h), [29., 29., 47.].map(Some));
        let back = reopen_survey(&h);
        let port = connect(&back);
        edits(&back, &port)(vec![put(5, 3, "11")]).unwrap();
        let line = read(&back);
        println!("Include blank E2: {wide}. After changing C5, D5 shows {line:?}");
        assert_eq!(read(&reopen_survey(&back)), line);
        results.push(line);
    }
    assert_eq!(results, vec![vec![Some(29.), Some(29.), Some(11.)]; 2]);
}

// Excel set 37: Text to Columns asks about a separate formula but refuses part of an array.
#[test]
fn split_guard() {
    let mut results = Vec::new();
    for (spill, expected) in [(false, SPLIT_REPLACES), (true, "You can't change part of an array.")] {
        for count in [29, 76] {
            let (h, s) = blank();
            let p = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
            let mut edit = edits(&h, &p);
            let at = |r, c| Key(s.0, s.1, r, c);
            let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
                at: at(r, c), text: text.into(), over: false,
            });
            let mut data = vec![put(1, 1, &format!("Lake;{count}")), put(1, 5, "=SUM(C2:C3)"), put(2, 5, "=COUNT(C2:C3)")];
            if spill {
                data.push(put(1, 3, "=SEQUENCE(3,1,11,18)"));
            } else {
                data.extend([put(1, 3, "=11"), put(2, 3, "=29"), put(3, 3, "=47")]);
            }
            edit(data).unwrap();
            let read = |book: &SkinHost| book.read_session(|b| {
                let key = |r, c| CellKey::new(b.host().sheets()[0].id(), r, c).unwrap();
                (calculated(b, key(1, 5)), calculated(b, key(2, 5)), b.host().blocked_spill_area(key(1, 3)).is_some())
            }).unwrap();
            let original = (76., 2., false);
            assert_eq!(read(&h), original);
            let result = edit(vec![Change::Model(ModelChange::SplitText {
                column: Area(at(1, 1), at(1, 1)), to: at(2, 2), replace: false,
                split: TextSplit::Delimited { delimiters: ";".into(), join: false, qualifier: Some('"') },
                reads: vec![],
            })]);
            let stopped = matches!(&result, Err(Refusal::Excel { reason }) if reason == expected);
            let after = read(&h);
            println!("spill={spill} Lake;{count}: {result:?}, sum, count and blocked {after:?}");
            if result.is_ok() {
                p.run(Operation::Undo).unwrap(); while h.advance() {}
                assert_eq!(read(&h), original);
                p.run(Operation::Redo).unwrap(); while h.advance() {}
                assert_eq!(read(&h), after);
            }
            assert_eq!(read(&reopen_survey(&h)), after);
            results.push((stopped, after));
        }
    }
    assert_eq!(results, vec![(true, (76., 2., false)); 4]);
}

// A second Save must preserve what was typed below a spill that has already shrunk.
#[test]
fn released_rows() {
    use calc_host::{CalcMode, SkinIntent, SpreadsheetFormat};
    let classic = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let put = |s: Sheet, r, c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(s.0, s.1, r, c), text: text.into(), over: false,
    });
    let (start, s) = blank();
    let mut entries = vec![put(s, 1, 1, "4"), put(s, 2, 1, "11"),
        put(s, 1, 2, "=SEQUENCE(A1,1,A2,18)"), put(s, 1, 3, "=SUM(B1:B4)")];
    entries.extend((1..=63).map(|r| put(s, r, 4, &format!("=A2+{r}"))));
    edits(&start, &classic(&start))(entries).unwrap();
    let mut base = Vec::new();
    start.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut base).unwrap());
    let sum = |b: &HostSession| calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 3).unwrap());
    let reopen = |bytes: Vec<u8>| {
        let mut b = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default())
            .map_err(|e| format!("{e:?}"))?;
        assert!(b.dispatch(SkinIntent::Rebuild).accepted());
        while b.has_pending_calculation() { b.advance_calculation(); }
        Ok::<_, String>(sum(&b))
    };
    let early = ["97", "=97"].map(|entry| {
        let window = WireSession::open_blank(Default::default()).unwrap();
        let h = window.host();
        h.follow_active_workbook();
        let p = classic(h);
        p.welcome().unwrap();
        let open = WorkbookRequest::Open { name: "Birds.xlsx".into() };
        let reply = p.handle(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(open)), bytes: Some(base.clone()) });
        assert!(matches!(reply.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))));
        h.set_file_location("Birds.xlsx".into());
        settle(&window);
        let s = h.read_session(|b| {
            assert_eq!(b.calc_mode(), CalcMode::Automatic);
            assert_eq!(sum(b), 152.);
            Sheet::of(b.host().sheets()[0].id())
        }).unwrap();
        let save = || {
            let mut bytes = Vec::new();
            assert!(h.save_as("Birds.xlsx", SpreadsheetFormat::Xlsx, |data| { bytes = data.to_vec(); Ok(()) }).unwrap());
            bytes
        };
        let mut edit = edits(h, &p);
        edit(vec![put(s, 1, 1, "2")]).unwrap();
        assert_eq!(h.read_session(sum).unwrap(), 40.);
        edit(vec![put(s, 3, 2, entry)]).unwrap();
        assert_eq!(reopen(save()), Ok(137.));
        let stamp = p.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        p.commit(Batch {
            id: "3".into(), workbook: Some(stamp.workbook), base: Some(stamp.model),
            expects: vec![], selection_seq: None, label: None, changes: vec![put(s, 2, 1, "13")],
        }).unwrap();
        // Save between calculation turns. Do not finish the calculation until we have the bytes.
        assert!(h.has_pending_calculation());
        let first = save();
        settle(&window);
        assert_eq!(h.read_session(sum).unwrap(), 141.);
        assert!(!h.file().unwrap().unsaved);
        assert_eq!(reopen(save()), Ok(141.));
        let result = reopen(first);
        println!("B3 {entry}: first save 137, second save {result:?}, after completion 141");
        result
    });
    assert_eq!(early, [Ok(141.), Ok(141.)]);
}

// The names describe the same relative column, once in full and once as H:H.
#[test]
fn relative_band() {
    let (h, s) = blank();
    let port = h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut edit = edits(&h, &port);
    let put = |r, c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(s.0, s.1, r, c), text: text.into(), over: false,
    });
    let define = |name: &str, formula: &str| Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change: NameChange::Define { name: name.into(), formula: formula.into(), comment: None },
    });
    edit(vec![put(1, 8, "29"), put(1, 9, "29"), put(1, 10, "29"), put(1, 11, "29"), put(6, 6, "BirdFull")]).unwrap();
    edit(vec![define("BirdBand", "=Sheet1!H:H"), define("BirdFull", "=Sheet1!H$1:H$1048576")]).unwrap();
    let mut formulas = vec![put(1, 5, "=SUM(A1:D1)"), put(2, 5, "=SUM(A2:D2)")];
    for c in 1..=4 {
        formulas.push(put(1, c, "=SUM(BirdBand)"));
        formulas.push(put(2, c, "=SUM(INDIRECT($F$6))"));
    }
    edit(formulas).unwrap();
    let rows = |h: &SkinHost| h.read_session(|b| {
        let sheet = b.host().sheets()[0].id();
        [1, 2].map(|r| [1, 2, 3, 4, 5].map(|c| calculated(b, CellKey::new(sheet, r, c).unwrap())))
    }).unwrap();
    let initial = [[29., 29., 29., 29., 116.]; 2];
    assert_eq!(rows(&h), initial);
    edit(vec![put(6, 6, "BirdBand")]).unwrap();
    assert_eq!(rows(&h), initial);
    edit(vec![put(1, 9, "11")]).unwrap();
    edit(vec![put(1, 10, "47")]).unwrap();
    let first = rows(&h);
    assert_eq!(first[0], [29., 11., 47., 29., 116.]);
    assert_eq!(rows(&reopen_survey(&h)), first);
    edit(vec![put(1, 8, "41")]).unwrap();
    port.run(Operation::CalculateFull).unwrap();
    while h.advance() {}
    let next = rows(&h);
    assert_eq!(next[0], [41., 11., 47., 29., 128.]);
    assert_eq!(rows(&reopen_survey(&h)), next);
    edit(vec![put(6, 6, "BirdFull")]).unwrap();
    assert_eq!(rows(&reopen_survey(&h)), [next[0]; 2]);
    println!("Direct and INDIRECT, with totals: {first:?}; after editing H1: {next:?}");
    assert_eq!([first[1], next[1]], [first[0], next[0]]);
}

// Delete may refuse to move a sparkline. It must not separate it from the formula in its cell.
#[test]
fn shift_line() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut results = Vec::new();
    for reopen in [true, false] {
        let (base, s) = blank();
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        {
            let p = connect(&base);
            let mut edit = edits(&base, &p);
            for row in [10, 11] {
                let cell = at(row - 8, 5);
                edit(vec![put(row, 1, "29"), put(row, 2, "29"), put(row, 3, "47"), put(row - 8, 5, &format!("=C{row}"))]).unwrap();
                edit(vec![Change::Model(ModelChange::InsertSparklines {
                    data: Area(at(row, 1), at(row, 3)), cells: Area(cell, cell), kind: SparklineKind::Line,
                })]).unwrap();
            }
        }
        let book = if reopen { reopen_survey(&base) } else { base };
        let p = connect(&book);
        let command = edits(&book, &p)(vec![Change::Model(ModelChange::DeleteCells {
            selected: Area(at(2, 5), at(2, 5)), shift: DeleteShift::Up,
        })]);
        let back = reopen_survey(&book);
        edits(&back, &connect(&back))(vec![put(11, 3, "11")]).unwrap();
        let saved = reopen_survey(&back);
        let q = query::Cells { interest: Interest::Area(Area(at(2, 5), at(3, 5))) };
        let cells = query::Cells::decode(connect(&saved).ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
        let ends = [2, 3].map(|r| {
            let cell = cells.iter().find(|c| c.at == at(r, 5))?;
            cell.mark.as_ref()?.sparkline.as_ref()?.values[2]
        });
        let moved = command.is_ok();
        let expected = if moved { [Some(11.), None] } else { [Some(47.), Some(11.)] };
        assert_eq!(cells[0].input, if moved { "=C11" } else { "=C10" });
        assert_eq!(cells.get(1).map_or("", |cell| cell.input.as_str()), if moved { "" } else { "=C11" });
        assert_eq!(cells[0].shown.value.display(), if moved { "11" } else { "47" });
        println!("Reopen first: {reopen}. Delete: {command:?}. E2: {}, E2 and E3 endpoints: {ends:?}", cells[0].input);
        results.push((ends, expected));
    }
    for (ends, expected) in results { assert_eq!(ends, expected); }
}

// A new entry blocks an active spill. Save between turns, then again after publication.
#[test]
fn blocked_save() {
    let classic = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let open = |bytes| {
        let w = WireSession::open_blank(Default::default()).unwrap();
        w.host().follow_active_workbook();
        let p = classic(w.host());
        p.welcome().unwrap();
        let request = WorkbookRequest::Open { name: "Birds.xlsx".into() };
        let reply = p.handle(Packet { envelope: Envelope::new(1, Message::WorkbookRequest(request)), bytes: Some(bytes) });
        if !matches!(reply.envelope.message, Message::WorkbookReply(WorkbookReply::Stamp(_))) {
            return Err(format!("{:?}", reply.envelope.message));
        }
        w.host().set_file_location("Birds.xlsx".into());
        settle(&w);
        Ok(w)
    };
    let total = |w: &WireSession| w.host().read_session(|b| {
        calculated(b, CellKey::new(b.host().sheets()[0].id(), 1, 6).unwrap())
    }).unwrap();
    let put = |s: Sheet, r, c, text: &str| Change::Model(ModelChange::Enter {
        at: Key(s.0, s.1, r, c), text: text.into(), over: false,
    });
    let (start, s) = blank();
    let mut entries = vec![put(s, 1, 2, "=SEQUENCE(3,1,11)"), put(s, 1, 6, "=IFERROR(SUM(B1#),B3)")];
    entries.extend((1..=63).map(|r| put(s, r, 7, &format!("=B3+{r}"))));
    edits(&start, &classic(&start))(entries).unwrap();
    let mut base = Vec::new();
    start.with_session(SelectionCause::Open, |b| b.save_copy(&Default::default(), &mut base).unwrap());
    let early = ["97", "=97"].map(|text| {
        let w = open(base.clone()).unwrap();
        let h = w.host();
        let p = classic(h);
        let s = h.read_session(|b| {
            assert_eq!(b.calc_mode(), calc_host::CalcMode::Automatic);
            Sheet::of(b.host().sheets()[0].id())
        }).unwrap();
        assert_eq!(total(&w), 36.);
        let save = || {
            let mut bytes = Vec::new();
            assert!(h.save_as("Birds.xlsx", calc_host::SpreadsheetFormat::Xlsx, |data| { bytes = data.to_vec(); Ok(()) }).unwrap());
            bytes
        };
        let stamp = p.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp;
        p.commit(Batch {
            id: "1".into(), workbook: Some(stamp.workbook), base: Some(stamp.model),
            expects: vec![], selection_seq: None, label: None, changes: vec![put(s, 3, 2, text)],
        }).unwrap();
        assert!(h.has_pending_calculation());
        let first = save();
        settle(&w);
        assert_eq!(total(&w), 97.);
        assert!(!h.file().unwrap().unsaved);
        assert_eq!(total(&open(save()).unwrap()), 97.);
        p.run(Operation::Undo).unwrap(); settle(&w); assert_eq!(total(&w), 36.);
        p.run(Operation::Redo).unwrap(); settle(&w); assert_eq!(total(&w), 97.);
        let result = open(first).map(|copy| total(&copy));
        println!("B3 {text}: original 97, saved between turns {result:?}, saved after calculation 97");
        result
    });
    assert_eq!(early, [Ok(97.), Ok(97.)]);
}

// Move two cells through a blank one. A formula gives the last change on its own line.
#[test]
fn cut_line() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut results = Vec::new();
    for moves in [0, 1, 3] {
        let (book, s) = blank();
        let at = |r, c| Key(s.0, s.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let port = connect(&book);
        let mut edit = edits(&book, &port);
        for r in [10, 11] {
            let k = at(r - 8, 5);
            edit(vec![put(r, 1, "29"), put(r, 2, "29"), put(r, 3, "29"), put(r - 8, 5, &format!("=C{r}-B{r}"))]).unwrap();
            edit(vec![Change::Model(ModelChange::InsertSparklines {
                data: Area(at(r, 1), at(r, 3)), cells: Area(k, k), kind: SparklineKind::Line,
            })]).unwrap();
        }
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        for (src, dst) in [(2, 4), (3, 2), (4, 3)].into_iter().take(moves) {
            let from = Area(at(src, 5), at(src, 5));
            let to = Area(at(dst, 5), at(dst, 5));
            port.run(Operation::CutCells { workbook, copy: src.into(), from }).unwrap();
            edit(vec![Change::Model(ModelChange::MoveRange { from, to, alert_before_overwriting: true })]).unwrap();
        }
        let back = reopen_survey(&book);
        edits(&back, &connect(&back))(vec![put(10, 1, "11"), put(10, 2, "47"), put(11, 1, "47"), put(11, 2, "11")]).unwrap();
        let saved = reopen_survey(&back);
        let q = query::Cells { interest: Interest::Area(Area(at(2, 5), at(4, 5))) };
        let cells = query::Cells::decode(connect(&saved).ask(q.request(), BUDGET).unwrap()).unwrap().body.cells;
        let changes = [2, 3, 4].map(|r| {
            let c = cells.iter().find(|c| c.at == at(r, 5))?;
            if c.input.is_empty() { return None; }
            assert!(matches!(c.shown.provenance, Provenance::Calculated { .. }));
            Some(c.shown.value.display().parse::<f64>().unwrap())
        });
        let trends = [2, 3, 4].map(|r| {
            let c = cells.iter().find(|c| c.at == at(r, 5))?;
            let points = &c.mark.as_ref()?.sparkline.as_ref()?.values;
            Some(points[2]? - points[1]?)
        });
        println!("Moves: {moves}. E2:E4 changes {changes:?}, final changes on the lines {trends:?}");
        results.push((changes, trends));
    }
    assert_eq!(results[0], ([Some(-18.), Some(18.), None], [Some(-18.), Some(18.), None]));
    assert_eq!(results[1].0, [None, Some(18.), Some(-18.)]);
    assert_eq!(results[2].0, [Some(18.), Some(-18.), None]);
    for (changes, trends) in results { assert_eq!(changes, trends); }
}

// Leave the sparkline in F2. Move just its counts or just its dates, then reuse the old cells.
#[test]
fn cut_readings() {
    use calc_skin::query::Query;
    let connect = |h: &SkinHost| h.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut results = Vec::new();
    for dates in [false, true] {
        let (base, sheet) = blank();
        let at = |r, c| Key(sheet.0, sheet.1, r, c);
        let put = |r, c, text: &str| Change::Model(ModelChange::Enter { at: at(r, c), text: text.into(), over: false });
        let col = |c| Area(at(2, c), at(4, c));
        let cells = Area(at(2, 6), at(2, 6));
        let start = connect(&base);
        let mut enter = edits(&base, &start);
        let (original, other, formula) = if dates {
            enter(vec![put(2, 1, "11"), put(3, 1, "47"), put(4, 1, "29")]).unwrap();
            (["45658", "45659", "45666"], ["45658", "45665", "45666"], "=(B3-B2)/(B4-B2)")
        } else {
            (["11", "29", "47"], ["47", "29", "11"], "=B4-B2")
        };
        enter(vec![put(2, 2, original[0]), put(3, 2, original[1]), put(4, 2, original[2]), put(2, 7, formula)]).unwrap();
        enter(vec![Change::Model(ModelChange::InsertSparklines {
            data: col(if dates { 1 } else { 2 }), cells, kind: SparklineKind::Line,
        })]).unwrap();
        if dates {
            enter(vec![Change::Model(ModelChange::EditSparklines {
                active: cells.0, selected: vec![cells], change: SparklineEdit::Dates("B2:B4".into()),
            })]).unwrap();
        }
        let read = |book: &SkinHost| {
            let port = connect(book);
            let line = |w: CellWindow| w.cells.into_iter().find(|c| c.at == cells.0)?.mark?.sparkline;
            let grid = query::Cells { interest: Interest::Area(cells) };
            let shown = line(query::Cells::decode(port.ask(grid.request(), BUDGET).unwrap()).unwrap().body);
            let print = query::PrintPreviewOf { sheet };
            assert_eq!(shown, line(query::PrintPreviewOf::decode(port.ask(print.request(), BUDGET).unwrap()).unwrap().body.cells));
            let value = book.with_session(SelectionCause::Open, |b| {
                calculated(b, CellKey::new(b.host().sheets()[0].id(), 2, 7).unwrap())
            });
            let plotted = shown.and_then(|s| if dates {
                assert_eq!(s.values, [11., 47., 29.].map(Some));
                s.positions.get(1).copied().flatten()
            } else { Some(s.values[2]? - s.values[0]?) });
            (value, plotted)
        };
        let book = reopen_survey(&base);
        let control = read(&book);
        let value = if dates { 0.125 } else { 36. };
        assert_eq!(control, (value, Some(value)));
        let port = connect(&book);
        let mut edit = edits(&book, &port);
        let workbook = port.ask(WorkbookQuery::Summary, BUDGET).unwrap().stamp.workbook;
        port.run(Operation::CutCells { workbook, copy: 1, from: col(2) }).unwrap();
        edit(vec![Change::Model(ModelChange::MoveRange { from: col(2), to: col(4), alert_before_overwriting: true })]).unwrap();
        let moved = read(&book);
        port.run(Operation::Undo).unwrap();
        while book.advance() {}
        assert_eq!(read(&book), control);
        port.run(Operation::Redo).unwrap();
        while book.advance() {}
        assert_eq!(read(&book), moved);
        edit(vec![put(2, 2, other[0]), put(3, 2, other[1]), put(4, 2, other[2])]).unwrap();
        let reused = read(&book);
        let saved = reopen_survey(&book);
        assert_eq!(read(&saved), reused);
        if reused != control {
            let range = "D2:D4".into();
            let change = if dates { SparklineEdit::Dates(range) } else { SparklineEdit::Data(range) };
            edits(&saved, &connect(&saved))(vec![Change::Model(ModelChange::EditSparklines {
                active: cells.0, selected: vec![cells], change,
            })]).unwrap();
            assert_eq!(read(&reopen_survey(&saved)), control);
        }
        println!("{formula} (formula, line): start {control:?}, after Cut {moved:?}, after reuse and reopen {reused:?}");
        results.push((control, moved, reused));
    }
    for (control, moved, reused) in results {
        assert_eq!((moved, reused), (control, control));
    }
}
