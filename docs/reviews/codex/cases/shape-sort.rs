use calc_host::value::{CellKey, GridArea};
use calc_host::{
    CellEdit, ChartAnchor, HostOptions, HostSession, MemorySource, OpenPolicy, SavePolicy, Shape,
    ShapeKind, SkinIntent, SortKey, WorkbookCommand, blank_package, interpret_entry,
};
use std::sync::Arc;

fn open(bytes: Vec<u8>) -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(bytes)),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap()
}

fn send(book: &mut HostSession, action: SkinIntent) {
    let result = book.dispatch(action);
    assert!(result.accepted(), "{result:?}");
}

fn reopen(book: &mut HostSession) -> HostSession {
    let mut bytes = Vec::new();
    book.save_copy(&SavePolicy::default(), &mut bytes).unwrap();
    open(bytes)
}

fn run(height: i64, sized: bool) -> [f64; 5] {
    let mut book = open(blank_package());
    let sheet = book.host().sheets()[0].id();
    let a = |row| CellKey::new(sheet, row, 1).unwrap();
    for (row, text) in [(1, "2"), (2, "1")] {
        send(
            &mut book,
            SkinIntent::EnterCell {
                at: a(row),
                text: text.into(),
            },
        );
    }
    let rect = (2., 2., 8., height as f64);
    let corners = book.host().rectangle_anchor(sheet, rect.into());
    let ChartAnchor::TwoCell { from, to } = corners else {
        unreachable!()
    };
    assert_eq!((from.row, to.row), (0, u32::from(height == 20)));
    let mut shape = Shape::new(2, "Box".into(), ShapeKind::Shape, corners);
    shape.geometry = Some("rect".into());
    shape.made = true;
    if sized {
        shape.anchor = ChartAnchor::OneCell {
            from,
            width: 8 * 12700,
            height: height * 12700,
        };
    } else {
        shape.edit_as = Some("oneCell".into());
    }
    send(
        &mut book,
        SkinIntent::Edit {
            edits: vec![CellEdit::Shapes {
                sheet,
                shapes: vec![shape],
            }],
        },
    );
    let mut book = reopen(&mut book);
    let top = |b: &HostSession, sorted| {
        let host = b.host();
        let [shape] = host.shapes(sheet) else {
            panic!("expected one rectangle")
        };
        assert!(match shape.anchor {
            ChartAnchor::OneCell { .. } => sized,
            ChartAnchor::TwoCell { .. } => !sized && shape.edit_as.as_deref() == Some("oneCell"),
            _ => false,
        });
        let (left, y, w, h) = host.shape_rectangle(sheet, shape);
        assert_eq!((left, w, h), (rect.0, rect.2, rect.3));
        for (row, value) in if sorted {
            [(1, "1"), (2, "2")]
        } else {
            [(1, "2"), (2, "1")]
        } {
            assert_eq!(
                host.model().cell(a(row)),
                interpret_entry(value).unwrap().as_ref()
            );
        }
        y
    };
    let before = top(&book, false);
    assert_eq!(before, rect.1);
    let revision = book.host().revision().get();
    send(
        &mut book,
        SkinIntent::Command(WorkbookCommand::SortRows {
            area: GridArea::new(a(1), a(2)).unwrap(),
            keys: vec![SortKey {
                column: 1,
                descending: false,
            }],
            header: false,
            revision,
        }),
    );
    let sorted = top(&book, true);
    send(&mut book, SkinIntent::Undo);
    let undone = top(&book, false);
    send(&mut book, SkinIntent::Redo);
    [
        before,
        sorted,
        undone,
        top(&book, true),
        top(&reopen(&mut book), true),
    ]
}

fn main() {
    for height in [8, 20] {
        let corners = run(height, false);
        let sized = run(height, true);
        println!("{height} pt: corners {corners:?}, origin and size {sized:?}");
        assert_eq!(corners, sized, "same rectangle and move-only placement");
    }
}
