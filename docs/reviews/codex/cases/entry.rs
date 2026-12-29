// Submit a table row through the same workbook port as the App entry form.
use calc_host::{HostSession, MemorySource, ValidationStatus, blank_package, value::CellKey};
use calc_skin::{
    grid::{Area, Key, Sheet},
    *,
};
use calc_skin_host::SkinHost;
use std::sync::Arc;

fn accepted(limits: [&str; 2], maximum: &str, text: &str, together: bool) -> bool {
    let session = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &Default::default(),
        Default::default(),
    )
    .unwrap();
    let id = session.host().sheets()[0].id();
    let sheet = Sheet::of(id);
    let host = SkinHost::new(session);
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
    let mut seq = 0;
    let mut commit = |changes| {
        seq += 1;
        let budget = Budget {
            cells: 1024,
            nodes: 1024,
            edges: 1024,
            bytes: 1 << 20,
            millis: 10000,
        };
        let stamp = port.ask(WorkbookQuery::Summary, budget).unwrap().stamp;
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
    };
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
        let key = CellKey::new(id, 3, 1).unwrap();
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
