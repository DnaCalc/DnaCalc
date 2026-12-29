use calc_host::{AxisSettings, ChartDesign, HostSession, MemorySource, SkinIntent, value::{CellKey, GridArea}};
use std::sync::Arc;

fn open(bytes: Vec<u8>) -> HostSession {
    let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
    assert!(book.dispatch(SkinIntent::Recalculate).accepted());
    book
}

fn check(book: &HostSession, reversed: bool) -> usize {
    let chart = &book.host().charts(book.host().sheets()[0].id()).0[0];
    let axis = chart.axes.iter().find(|a| a.kind == "valAx").unwrap();
    assert_eq!(axis.reversed, reversed);
    let series = &chart.plots[0].series;
    assert_eq!(series.len(), 2);
    assert_eq!(series[0].values, [Some(10.), Some(80.)]);
    assert_eq!(series[1].values, [Some(90.), Some(30.)]);
    let svg = calc_chart_render::chart_svg(chart, 480., 288.);
    let attr = |tag: &str, name: &str| -> f64 {
        tag.split_once(&format!(" {name}=\"")).unwrap().1.split('"').next().unwrap().parse().unwrap()
    };
    let mut wrong = 0;
    for j in 0..2 {
        let tag = |name: &str| svg.split('<').find(|tag| tag.contains(name) && tag.contains(&format!("data-point=\"{j}\""))).unwrap();
        let span = tag("chart-high-low");
        let bar = tag("chart-up-down-bar");
        let (y1, y2) = (attr(span, "y1"), attr(span, "y2"));
        let (top, bottom) = (y1.min(y2), y1.max(y2));
        assert!(bottom - top > 10.);
        let (y, h) = (attr(bar, "y"), attr(bar, "height"));
        println!("point {j}: high-low line from {top} to {bottom}, bar at {y}, height {h}");
        // SVG stores each coordinate and length to one decimal place.
        wrong += usize::from((y - top).abs() > 0.11 || (y + h - bottom).abs() > 0.11);
    }
    wrong
}

fn main() {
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
    let chart = &book.host().charts(sheet).0[0];
    let name = chart.name.clone();
    let axis = chart.axes.iter().find(|a| a.kind == "valAx").unwrap().id;
    for design in [ChartDesign::Lines { drop: false, high_low: true }, ChartDesign::UpDownBars(true)] {
        let edits = book.prepare_chart_design(sheet, &name, &design).unwrap();
        assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
    }
    let mut wrong = 0;
    for reversed in [false, true, false] {
        let bounds = ChartDesign::AxisSettings(Box::new(AxisSettings {
            axis, numbers: [Some("0".into()), Some("100".into()), Some("10".into()), None],
            reversed, ..Default::default()
        }));
        let edits = book.prepare_chart_design(sheet, &name, &bounds).unwrap();
        assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
        println!("reversed={reversed}, before and after XLSX reopen");
        wrong += check(&book, reversed);
        let mut saved = Vec::new();
        book.save(&Default::default(), &mut saved).unwrap();
        wrong += check(&open(saved), reversed);
    }
    assert_eq!(wrong, 0, "both bars must span their high-low line");
}
