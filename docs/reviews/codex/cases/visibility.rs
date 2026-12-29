// One accepted command should take one Undo, even when a removed name goes with a sheet.
use calc_host::{
    HostOptions, HostSession, MemorySource, OpenPolicy, SheetChange, SkinIntent, WorkbookCommand, blank_package,
};
use calc_skin::{grid::Sheet, query::Query, *};
use calc_skin_host::SkinHost;
use std::sync::Arc;

fn main() {
    let mut book = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let add = WorkbookCommand::Sheet {
        sheet: None,
        change: SheetChange::Add { name: "Away".into() },
    };
    assert!(book.dispatch(SkinIntent::Command(add)).accepted());
    let sheet = Sheet::of(book.host().sheets()[1].id());
    let host = SkinHost::new(book);
    let port = host.connect(
        Origin::User {
            view: ViewId("classic".into()),
        },
        WritePolicy::Commit,
    );
    port.handle(Packet {
        envelope: Envelope::hello(1),
        bytes: None,
    });
    let budget = Budget {
        cells: 1024,
        nodes: 1024,
        edges: 1024,
        bytes: 1 << 20,
        millis: 10_000,
    };
    let summary = || query::Summary::decode(port.ask(query::Summary.request(), budget).unwrap()).unwrap();
    let commit = |id: &str, changes| {
        let stamp = summary().stamp;
        port.commit(Batch {
            id: id.into(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: vec![],
            selection_seq: None,
            label: None,
            changes,
        })
        .unwrap();
    };
    let state = || {
        let names = query::Inventory {
            kinds: vec![InventoryKind::NamedRanges],
        };
        let count = query::Inventory::decode(port.ask(names.request(), budget).unwrap())
            .unwrap()
            .body
            .len();
        (
            summary().body.sheets[1].visible,
            count,
            host.with_session(SelectionCause::History, |b| b.history_depth()),
        )
    };
    let name = |change| {
        Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change,
        })
    };
    commit(
        "1",
        vec![name(NameChange::Define {
            name: "Flights".into(),
            formula: "=Away!$A$1".into(),
            comment: None,
        })],
    );
    assert_eq!(state(), (true, 1, (2, 0)));
    commit(
        "2",
        vec![
            name(NameChange::Remove { name: "Flights".into() }),
            Change::Model(ModelChange::SetSheetHidden { sheet, hidden: true }),
        ],
    );
    assert_eq!(state(), (false, 0, (3, 0)));
    let undo = port.run(Operation::Undo);
    if let Err(err) = &undo {
        println!("{err:?}  {:?}", state());
        println!("retry {:?}  {:?}", port.run(Operation::Undo).map(|_| ()), state());
    }
    undo.unwrap();
    assert_eq!(state(), (true, 1, (2, 1)));
}
