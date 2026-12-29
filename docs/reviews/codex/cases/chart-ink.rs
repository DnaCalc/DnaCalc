use calc_host::{ChartDesign, ChartPiece, HostSession, MemorySource, PartLook, ShownColor, chart_looks, primary_axis, SkinIntent, value::{CellKey, GridArea}};
use std::sync::Arc;

fn open(bytes: Vec<u8>) -> HostSession {
    let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
    assert!(book.dispatch(SkinIntent::Recalculate).accepted());
    book
}

fn make(kind: &str) -> HostSession {
    let mut book = open(calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    let at = |r, c| CellKey::new(sheet, r, c).unwrap();
    for (r, row) in ["City,Sales", "Rome,13", "York,32", "Lima,26"].iter().enumerate() {
        for (c, text) in row.split(',').enumerate() {
            assert!(book.dispatch(SkinIntent::EnterCell { at: at(r as u32 + 1, c as u32 + 1), text: text.into() }).accepted());
        }
    }
    let area = |r, c| GridArea::new(at(1, 1), at(r, c)).unwrap();
    let edits = book.prepare_new_chart(area(4, 2), kind, area(24, 10)).unwrap();
    assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
    book
}

fn change(book: &mut HostSession, design: ChartDesign) {
    let sheet = book.host().sheets()[0].id();
    let name = &book.host().charts(sheet).0[0].name;
    let edits = book.prepare_chart_design(sheet, name, &design).unwrap();
    assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
}

fn picture(book: &HostSession) -> String {
    let sheet = book.host().sheets()[0].id();
    calc_chart_render::chart_svg(&book.host().charts(sheet).0[0], 520., 340.)
}

const LINE: &str = "CA13DA";
const FILL: &str = "1254EA";

fn painted(book: &mut HostSession, piece: ChartPiece) -> String {
    let original = picture(book);
    let mut looks = vec![PartLook::Line(Some(LINE.into()))];
    if piece == ChartPiece::PlotArea {
        looks.push(PartLook::Fill(Some(FILL.into())));
    }
    change(book, ChartDesign::PartFormat { piece: Some(piece), looks, legend: None });
    let edited = picture(book);
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(picture(book), original);
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    let mut saved = Vec::new();
    book.save_copy(&Default::default(), &mut saved).unwrap();
    for session in [&*book, &open(saved)] {
        let sheet = session.host().sheets()[0].id();
        let looks = chart_looks(&session.host().model().definitions().charts(sheet)[0], &session.host().charts(sheet).0[0]);
        let (_, look) = looks.into_iter().find(|(part, _)| *part == Some(piece)).unwrap();
        assert_eq!(look.line, ShownColor::Solid(LINE.into()));
        if piece == ChartPiece::PlotArea {
            assert_eq!(look.fill, Some(ShownColor::Solid(FILL.into())));
        }
        assert_eq!(picture(session), edited);
    }
    edited
}

#[test]
fn plot_area() {
    let mut missing = 0;
    for kind in ["column", "pie", "doughnut"] {
        let mut book = make(kind);
        let before = picture(&book);
        let svg = painted(&mut book, ChartPiece::PlotArea);
        let (line, fill) = (svg.contains(LINE), svg.contains(FILL));
        println!("{kind}: outline={line} fill={fill} unchanged={}", before == svg);
        missing += usize::from(!line || !fill);
    }
    assert_eq!(missing, 0, "the plot must show its fill and outline");
}

#[test]
fn gridlines() {
    let mut missing = 0;
    for kind in ["column", "bar"] {
        for (category, minor) in [(true, false), (false, true), (true, true)] {
            let mut book = make(kind);
            let vertical = category == (kind == "bar");
            let before = picture(&book);
            change(&mut book, ChartDesign::Gridlines { vertical, minor, shown: true });
            let sheet = book.host().sheets()[0].id();
            let chart = &book.host().model().definitions().charts(sheet)[0];
            let axis = primary_axis(chart, vertical).unwrap().id;
            let svg = painted(&mut book, ChartPiece::Gridlines { axis, minor });
            let marks = svg.split('<').filter(|s| s.contains("chart-gridline") && s.contains(LINE)).count();
            println!("{kind} category={category} minor={minor}: {marks} colored lines, unchanged={}", before == svg);
            missing += usize::from(marks == 0);
        }
    }
    assert_eq!(missing, 0, "every enabled set must draw lines");
}
