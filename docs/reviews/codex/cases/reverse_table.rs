use calc_host::value::{CellKey, GridArea};
use calc_host::{
    HostOptions, HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest,
    SavePolicy, SkinIntent, TableChange, WorkbookCommand, blank_package, project,
};
use std::sync::Arc;
fn command(book: &mut HostSession, change: TableChange) {
    let revision = book.host().revision().get();
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::Table {
        revision,
        change,
    }));
    assert!(receipt.accepted(), "{receipt:?}");
}
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let create = args[1] == "create";
    let bytes = if create {
        blank_package()
    } else {
        std::fs::read(&args[1]).unwrap()
    };
    let mut book = HostSession::open(
        Arc::new(MemorySource::new(bytes)),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let s = book.host().sheets()[0].id();
    let cell = |r, c| CellKey::new(s, r, c).unwrap();
    let area = |n| GridArea::new(cell(1, 1), cell(n, 1)).unwrap();
    if create {
        for (r, c, v) in [
            (1, 1, "Cost"),
            (2, 1, "1"),
            (3, 1, "2"),
            (4, 1, "4"),
            (1, 4, "=SUM(A2:A3)"),
        ] {
            assert!(
                book.dispatch(SkinIntent::EnterCell {
                    at: cell(r, c),
                    text: v.into()
                })
                .accepted()
            );
        }
        command(
            &mut book,
            TableChange::Create {
                area: area(3),
                name: "Sales".into(),
            },
        );
        let mut bytes = Vec::new();
        book.save(&SavePolicy::default(), &mut bytes).unwrap();
        std::fs::write(&args[2], bytes).unwrap();
        return;
    }
    let read = |book: &mut HostSession| {
        for _ in 0..100 {
            if !book.has_pending_calculation() {
                break;
            }
            book.advance_calculation();
        }
        assert!(!book.has_pending_calculation());
        let at = cell(1, 4);
        let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
        let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else {
            panic!("no calculated value")
        };
        let n = value.as_number().unwrap();
        println!("{} = {}", book.host().shown_formula(at).unwrap(), n);
        n
    };
    assert_eq!(read(&mut book), 3.);
    let part = book.host().model().definitions().tables()[0].part.clone();
    command(
        &mut book,
        TableChange::Resize {
            part,
            area: area(4),
        },
    );
    let after = read(&mut book);
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(read(&mut book), 3.);
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    assert_eq!(read(&mut book), after);
    assert_eq!(after, 7.);
}
