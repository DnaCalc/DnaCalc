//! A row that an App's form adds to a table, and a heading pasted with a formula, through the workbook port, as the
//! reviewer of docs/reviews/codex found them wrong (entry-relative.md, entry-formula.md, paste-header.md).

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
