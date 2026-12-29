use calc_host::{HostSession, MemorySource, SkinIntent, WorkbookCommand, value::CellKey};
use std::sync::Arc;

fn open(bytes: Vec<u8>) -> HostSession {
    let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
    assert!(book.dispatch(SkinIntent::Recalculate).accepted());
    book
}

fn check(book: &HostSession) -> bool {
    let chart = &book.host().charts(book.host().sheets()[0].id()).0[0];
    let axis = chart.axes.iter().find(|a| a.kind == "valAx").unwrap();
    let scale = calc_host::chart::chart_scale(0., 60_000_000., Some(axis)).unwrap();
    assert_eq!(scale.minimum.to_bits(), 0.01_f64.to_bits());
    let svg = calc_chart_render::chart_svg(chart, 840., 440.);
    let id = format!("data-chart-text=\"axis:{}\"", axis.id);
    let labels: Vec<_> = svg.split('<')
        .filter(|tag| tag.contains("\"chart-axis-tick\"") && tag.contains(&id))
        .map(|tag| tag.split_once('>').unwrap().1)
        .collect();
    let first = scale.ticks()[0];
    println!("minimum {}, step {}, first tick {first}, labels {labels:?}", scale.minimum, scale.step);
    first.to_bits() == scale.minimum.to_bits() && labels[0] == "0.01"
}

fn main() {
    let bytes = std::fs::read("crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx").unwrap();
    let mut results = Vec::new();
    for unit in ["5000000", "30000000"] {
        let mut book = open(bytes.clone());
        let sheet = book.host().sheets()[0].id();
        for (row, text) in [(2, "20000000"), (3, "60000000")] {
            let at = CellKey::new(sheet, row, 2).unwrap();
            assert!(book.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
        }
        let chart = &book.host().charts(sheet).0[0];
        let axis = chart.axes.iter().find(|a| a.kind == "valAx").unwrap().id;
        let part = chart.part.clone();
        let bounds = WorkbookCommand::ChartAxis {
            sheet, revision: book.host().revision().get(), part: part.clone(), axis,
            minimum: Some("0.01".into()), maximum: Some("90000000.01".into()),
            major_unit: Some(unit.into()), reversed: false,
        };
        assert!(book.dispatch(SkinIntent::Command(bounds)).accepted());
        let labels = WorkbookCommand::ChartAxisLabels {
            sheet, revision: book.host().revision().get(), part, axis, set_title: false, title: None,
            set_number_format: true, number_format: Some("0.00".into()),
        };
        assert!(book.dispatch(SkinIntent::Command(labels)).accepted());
        results.push(check(&book));
        let mut saved = Vec::new();
        book.save(&Default::default(), &mut saved).unwrap();
        results.push(check(&open(saved)));
    }
    assert_eq!(results, [true; 4]);
}
