use calc_host::{ChartDesign, ChartPiece, HostSession, MemorySource, PartLook, SkinIntent, value::{CellKey, GridArea}};
use std::sync::Arc;

fn open(bytes: Vec<u8>) -> HostSession {
    let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
    assert!(book.dispatch(SkinIntent::Recalculate).accepted());
    book
}

fn save(book: &mut HostSession) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.save_copy(&Default::default(), &mut bytes).unwrap();
    bytes
}

fn lines(book: &HostSession) -> [usize; 2] {
    let chart = &book.host().charts(book.host().sheets()[0].id()).0[0];
    let svg = calc_chart_render::chart_svg(chart, 480., 288.);
    ["chart-drop-line", "chart-high-low"].map(|kind| {
        let marks: Vec<_> = svg.split('<').filter(|s| s.contains(kind)).collect();
        assert_eq!(marks.len(), 2);
        marks.iter().filter(|tag| tag.contains("stroke-dasharray")).count()
    })
}

fn main() {
    let mut wrong = 0;
    for reopen_first in [true, false] {
        let mut book = open(calc_host::blank_package());
        let sheet = book.host().sheets()[0].id();
        let at = |r, c| CellKey::new(sheet, r, c).unwrap();
        for (row, line) in ["Site,East,West", "Plan,10,80", "Actual,90,30"].iter().enumerate() {
            for (col, text) in line.split(',').enumerate() {
                assert!(book.dispatch(SkinIntent::EnterCell { at: at(row as u32 + 1, col as u32 + 1), text: text.into() }).accepted());
            }
        }
        let area = |r, c| GridArea::new(at(1, 1), at(r, c)).unwrap();
        let edits = book.prepare_new_chart(area(3, 3), "line", area(30, 12)).unwrap();
        assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
        let change = |book: &mut HostSession, design| {
            let sheet = book.host().sheets()[0].id();
            let name = &book.host().charts(sheet).0[0].name;
            let edits = book.prepare_chart_design(sheet, name, &design).unwrap();
            assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
        };
        change(&mut book, ChartDesign::Lines { drop: true, high_low: true });
        if reopen_first { book = open(save(&mut book)); }
        assert_eq!(lines(&book), [0, 0]);
        for piece in [ChartPiece::DropLines, ChartPiece::HighLowLines] {
            let looks = vec![PartLook::Dash("dash".into())];
            change(&mut book, ChartDesign::PartFormat { piece: Some(piece), looks, legend: None });
        }
        assert_eq!(lines(&book), [2, 2]);
        assert!(book.dispatch(SkinIntent::Undo).accepted());
        assert_eq!(lines(&book), [2, 0]);
        assert!(book.dispatch(SkinIntent::Redo).accepted());
        let before = lines(&book);
        assert_eq!(before, [2, 2]);
        let after = lines(&open(save(&mut book)));
        println!("reopen before formatting: {reopen_first}, dashed drop and high-low lines: {before:?} -> {after:?}");
        wrong += usize::from(before != after);
    }
    assert_eq!(wrong, 0, "reopening must retain the dashed strokes");
}
