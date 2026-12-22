//! dc-56ph3: the preview page receives its initial selection from the worker's host, on the page's first frames and
//! after an Open. (The regression itself was a render panic, tachys' 26-attribute limit on the grid cell; the
//! Classic preview smoke case "Classic draws the workbook and follows a click" is its witness. These cases keep the
//! worker side of the same route.)
#![allow(non_snake_case)]

/// dc-56ph3: the page must receive the workbook's initial selection (A1) as a Selection event on its first frames;
/// the quiet default selection of dc-jvf75 raises no workbook event but still reaches the page.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_56ph3__the_page_receives_the_initial_selection() {
    use calc_skin::{Event, ViewId, WorkbookPort, WritePolicy};
    let hosted = dna_calc_preview_worker::build(None).unwrap();
    let page = hosted.host.connect(calc_skin::Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    let mut events = Vec::new();
    while let Some(frame) = page.next_frame().unwrap() {
        events.extend(frame.events);
    }
    let a1 = events.iter().find_map(|e| match e {
        Event::Selection { selection, .. } => Some(selection.active),
        _ => None,
    });
    assert!(matches!(a1, Some(Some(_))), "no initial selection reached the page: {events:?}");
}

/// dc-56ph3: opening a workbook file on the page's connection also delivers its initial selection.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_56ph3__an_opened_workbook_delivers_its_initial_selection() {
    use calc_skin::{Envelope, Message, Packet, WorkbookRequest};
    use calc_skin::{Event, ViewId, WorkbookPort, WritePolicy};
    let hosted = dna_calc_preview_worker::build(None).unwrap();
    let page = hosted.host.connect(calc_skin::Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.welcome().unwrap();
    while page.next_frame().unwrap().is_some() {}
    let _ = page.handle(Packet {
        envelope: Envelope::new(1, Message::WorkbookRequest(WorkbookRequest::Open { name: "Example.xlsx".into() })),
        bytes: Some(calc_host::blank_package()),
    });
    let mut events = Vec::new();
    while let Some(frame) = page.next_frame().unwrap() {
        events.extend(frame.events);
    }
    let a1 = events.iter().find_map(|e| match e {
        Event::Selection { selection, .. } => Some(selection.active),
        _ => None,
    });
    assert!(matches!(a1, Some(Some(_))), "no selection reached the page after Open: {events:?}");
}
