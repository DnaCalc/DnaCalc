use calc_doc::{MemorySource, OpenPolicy, load, open};
use std::sync::Arc;

fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let doc = open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default()).unwrap();
    let book = load(&doc, &mut calc_doc::model::value::IdAllocator::new()).unwrap();
    let shape = &book.sheets()[0].shapes().shapes[0];
    let drawn = calc_chart_render::drawn::drawn(shape, &[], &[]).unwrap();
    let html = calc_skin::shape_markup(&drawn, 320., 60., 1., "s", &|_| None).unwrap();
    let mut in_tag = false;
    let mut shown = String::new();
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => shown.push(ch),
            _ => {}
        }
    }
    println!("Rendered text {shown}");
    let text = drawn.text.unwrap();
    let runs = &text.paragraphs[0].runs;
    assert!(runs[0].math.is_some());
    assert!(runs.last().unwrap().math.is_none());
    assert_eq!(runs.last().unwrap().text, "▭3");
}
