//! dc-9vhnj: the Formula Explorer mounted in a browser page: editing a formula or toggling an
//! option clears the second formula's Compare verdict. The port is a scripted stand-in that
//! answers a sum of decimal constants, so the test exercises the page's reactivity, not the
//! engine (dna-onecalc's tests run the page over the real FormulaHost).
//!
//! The page is mounted and driven through dispatched DOM events; the tests run in Chrome and
//! Firefox (`wasm-bindgen-test-runner`) and are empty on other targets.
#![cfg(target_arch = "wasm32")]
#![allow(non_snake_case)]

use calc_skin::{
    FormulaAnswer, FormulaOperation, FormulaPort, FormulaQuery, FormulaReply, Provenance,
    RawValue, Refusal, Shown, Trial, TrialCell, TrialValue,
};
use dna_kit::{FormulaContext, Registry};
use leptos::prelude::*;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// Answers `=a+b+…` with the sum of the decimal constants, as a Number.
struct Sums;

impl FormulaPort for Sums {
    fn ask(&self, query: FormulaQuery, complete: FormulaReply) {
        let (FormulaQuery::Evaluate(trial) | FormulaQuery::EvaluateUnpinned(trial)) = query else {
            return complete(Err(Refusal::Invalid { reason: "not scripted".into() }));
        };
        let sum: f64 = trial
            .formula
            .trim_start_matches('=')
            .split('+')
            .filter_map(|part| part.trim().parse::<f64>().ok())
            .fold(0.0, |a, b| a + b);
        let cell = TrialCell {
            raw: RawValue::Number { bits: sum.to_bits() },
            formatted: format!("{sum}"),
            conditional_match: false,
        };
        complete(Ok(FormulaAnswer::Evaluated(Shown {
            value: TrialValue::Scalar(cell),
            provenance: Provenance::Literal,
        })));
    }

    fn operate(&self, _: FormulaOperation, complete: FormulaReply) {
        complete(Err(Refusal::Invalid { reason: "not scripted".into() }));
    }
}

fn page() -> web_sys::Element {
    page_with(None)
}

fn page_with(link: Option<calc_skin::ExplorerLink>) -> web_sys::Element {
    let document = web_sys::window().unwrap().document().unwrap();
    let parent = document.create_element("div").unwrap();
    document.body().unwrap().append_child(&parent).unwrap();
    let mount = parent.clone().unchecked_into::<web_sys::HtmlElement>();
    let mut registry = Registry::default();
    dna_view_explorer::install(&mut registry);
    // The host opens a link's own trial as the draft (dna-onecalc's skin0), else its last one.
    let draft = link.as_ref().map(calc_skin::ExplorerLink::trial).unwrap_or(Trial { formula: "=0.3".into(), ..Trial::default() });
    let handle = leptos::mount::mount_to(mount, move || {
        let context = FormulaContext {
            port: Rc::new(Sums),
            draft,
            auto_preview: false,
            persist: None,
            clock: || None,
            status: RwSignal::new("Ready"),
            apply: None,
            link,
            site: false,
            compact: false,
        };
        registry.mount_formula(context).expect("the Explorer is installed")
    });
    std::mem::forget(handle);
    parent
}

fn find(page: &web_sys::Element, selector: &str) -> Option<web_sys::Element> {
    page.query_selector(selector).unwrap()
}

fn must(page: &web_sys::Element, selector: &str) -> web_sys::Element {
    find(page, selector).unwrap_or_else(|| panic!("{selector} is on the page"))
}

fn fire(element: &web_sys::Element, kind: &str) {
    let event = web_sys::Event::new_with_event_init_dict(kind, &{
        let init = web_sys::EventInit::new();
        init.set_bubbles(true);
        init
    })
    .unwrap();
    element.dispatch_event(&event).unwrap();
}

fn type_into(page: &web_sys::Element, selector: &str, text: &str) {
    let element = must(page, selector);
    if let Some(input) = element.dyn_ref::<web_sys::HtmlInputElement>() {
        input.set_value(text);
    } else {
        element.unchecked_ref::<web_sys::HtmlTextAreaElement>().set_value(text);
    }
    fire(&element, "input");
}

fn toggle(page: &web_sys::Element, selector: &str) {
    let input = must(page, selector).unchecked_into::<web_sys::HtmlInputElement>();
    input.set_checked(!input.checked());
    fire(&input, "change");
}

async fn settle() {
    for _ in 0..3 {
        leptos::task::tick().await;
    }
}

const VERDICT: &str = "[data-skin0=compare-verdict]";

async fn compared() -> web_sys::Element {
    let page = page();
    type_into(&page, "[data-skin0=compare-formula]", "=0.1+0.2");
    // The page's effects run between a person's keystroke and click.
    settle().await;
    must(&page, "[data-skin0=compare]").unchecked_into::<web_sys::HtmlElement>().click();
    settle().await;
    let verdict = must(&page, VERDICT).text_content().unwrap_or_default();
    assert_eq!(verdict, "Different: 1 ulp apart");
    page
}

/// dc-9vhnj: editing the first formula clears the verdict.
#[wasm_bindgen_test]
async fn dc_9vhnj__editing_the_formula_clears_the_second_verdict() {
    let page = compared().await;
    type_into(&page, "textarea[data-onecalc=formula]", "=0.31");
    settle().await;
    assert!(find(&page, VERDICT).is_none(), "the verdict outlived an edit of the formula");
}

/// dc-9vhnj: editing the second formula clears the verdict.
#[wasm_bindgen_test]
async fn dc_9vhnj__editing_the_second_formula_clears_the_verdict() {
    let page = compared().await;
    type_into(&page, "[data-skin0=compare-formula]", "=0.1+0.3");
    settle().await;
    assert!(find(&page, VERDICT).is_none(), "the verdict outlived an edit of the second formula");
}

/// dc-9vhnj: toggling the date system or the legacy form clears the verdict.
#[wasm_bindgen_test]
async fn dc_9vhnj__toggling_an_option_clears_the_verdict() {
    for toggle_selector in ["[data-skin0=date-1904]", "[data-skin0=legacy-form]"] {
        let page = compared().await;
        toggle(&page, toggle_selector);
        settle().await;
        assert!(find(&page, VERDICT).is_none(), "the verdict outlived {toggle_selector}");
    }
}

fn count(page: &web_sys::Element, selector: &str) -> u32 {
    page.query_selector_all(selector).unwrap().length()
}

/// fxi1 pick 16: the gallery leaves the Explorer for its room pages; the content stays one file.
/// Every plate is in a room, the Hall of Shame is one, and the Start here steps sit apart.
#[wasm_bindgen_test]
async fn fxi1__the_gallery_rooms_hold_every_plate_and_start_here_sits_apart() {
    use dna_view_explorer::gallery;
    let plates = gallery::plates();
    let rooms = gallery::categories();
    assert_eq!(plates.len(), 60);
    assert_eq!(rooms.len(), 7);
    assert_eq!(plates.iter().filter(|p| p.category == "hall-of-shame").count(), 19);
    assert_eq!(plates.iter().filter(|p| gallery::is_art(p)).count(), 6);
    assert!(plates.iter().all(|p| rooms.iter().any(|room| room.id == p.category)));
    assert_eq!(gallery::starters().len(), 5);
    assert_eq!(gallery::room_route("recursion"), "/onecalc/gallery/recursion/");
    // The bench no longer lists the plates.
    let page = page();
    settle().await;
    assert_eq!(count(&page, "[data-gallery-plate]"), 0);
}

/// fxi1 pick 16: a plate opened from its room says where it came from and what Excel recorded.
#[wasm_bindgen_test]
async fn fxi1__a_plate_link_shows_its_room_and_excels_recorded_answer() {
    let link = calc_skin::ExplorerLink::parse("#f=%3D1&from=plate:lambda-factorial").unwrap();
    let page = page_with(Some(link));
    settle().await;
    let bar = must(&page, "[data-skin0=context-plate]");
    let back = bar.query_selector("a").unwrap().unwrap();
    assert_eq!(back.get_attribute("href").as_deref(), Some("/onecalc/gallery/recursion/"));
    assert!(bar.text_content().unwrap().contains("Excel recorded 3628800"), "{}", bar.text_content().unwrap());
}

const PLATE_BAR: &str = "[data-skin0=context-plate]";
const PLATE_EDITED: &str = "[data-skin0=plate-edited]";

/// dc-hmmmg: Excel's value belongs to the plate's own formula. A hand-made link that carries the
/// plate but another formula names the plate's formula with Excel's value and says the answer
/// below is calculated, never "for this formula".
#[wasm_bindgen_test]
async fn dc_hmmmg__a_plate_link_with_another_formula_names_the_plates_formula() {
    let link = calc_skin::ExplorerLink::parse("#f=%3D0.1%2B0.2%3D0.3&from=plate:point-one-plus-point-two").unwrap();
    let page = page_with(Some(link));
    settle().await;
    let text = must(&page, PLATE_BAR).text_content().unwrap();
    assert!(text.contains("Excel recorded 0.30000000000000004 for the plate's formula =0.1+0.2."), "{text}");
    assert!(!text.contains("for this formula"), "{text}");
    let edited = must(&page, PLATE_EDITED).text_content().unwrap();
    assert!(edited.contains("calculated by DNA Calc for your formula"), "{edited}");
}

/// dc-hmmmg: after a real plate link the bar says "for this formula"; an edit names the plate's
/// formula instead, and Restore plate brings the plate's formula and the first wording back.
#[wasm_bindgen_test]
async fn dc_hmmmg__an_edit_after_a_plate_link_names_the_plates_formula() {
    let link = calc_skin::ExplorerLink::parse("#f=%3D0.1%2B0.2&from=plate:point-one-plus-point-two").unwrap();
    let page = page_with(Some(link));
    settle().await;
    let text = must(&page, PLATE_BAR).text_content().unwrap();
    assert!(text.contains("Excel recorded 0.30000000000000004 for this formula."), "{text}");
    assert!(find(&page, PLATE_EDITED).is_none(), "the plate's own formula is not an edit");
    type_into(&page, "[data-onecalc=formula]", "=0.1+0.2=0.3");
    settle().await;
    let text = must(&page, PLATE_BAR).text_content().unwrap();
    assert!(text.contains("Excel recorded 0.30000000000000004 for the plate's formula =0.1+0.2."), "{text}");
    assert!(find(&page, PLATE_EDITED).is_some(), "the edit is labelled");
    must(&page, "[data-skin0=restore-plate]").unchecked_into::<web_sys::HtmlElement>().click();
    settle().await;
    let text = must(&page, PLATE_BAR).text_content().unwrap();
    assert!(text.contains("for this formula."), "{text}");
    assert!(find(&page, PLATE_EDITED).is_none(), "restored");
}

const INPUTS_NONE: &str = "[data-skin0=inputs-none]";
const INPUT_ROW: &str = "[data-skin0=input-row]";

/// dc-5z659: on a cold visit the Inputs panel is one line, 'Inputs · none', with its Add control;
/// Add opens the form on an empty row with its Name field focused.
#[wasm_bindgen_test]
async fn dc_5z659__a_cold_visit_shows_inputs_as_one_line_until_add() {
    let page = page();
    settle().await;
    let panel = must(&page, "[data-panel=inputs]");
    assert_eq!(panel.query_selector("h2").unwrap().unwrap().text_content().unwrap(), "Inputs · none");
    assert!(find(&page, INPUTS_NONE).is_some());
    assert_eq!(count(&page, INPUT_ROW), 0, "no empty form on a cold visit");
    must(&page, "[data-skin0=add-input]").unchecked_into::<web_sys::HtmlElement>().click();
    settle().await;
    assert!(find(&page, INPUTS_NONE).is_none());
    assert_eq!(count(&page, INPUT_ROW), 1, "Add opens one empty row");
    must(&page, "[data-skin0=add-input]").unchecked_into::<web_sys::HtmlElement>().click();
    settle().await;
    assert_eq!(count(&page, INPUT_ROW), 2, "Add on the open form adds a row");
}

/// dc-5z659: the form opens when the formula uses a name, not while a function name is typed.
#[wasm_bindgen_test]
async fn dc_5z659__a_name_in_the_formula_opens_the_inputs_form() {
    let page = page();
    settle().await;
    for typing in ["=SU", "=SUM(1,2)", "=1+TRUE", "=A1*2"] {
        type_into(&page, "[data-onecalc=formula]", typing);
        settle().await;
        assert!(find(&page, INPUTS_NONE).is_some(), "{typing} uses no name");
    }
    type_into(&page, "[data-onecalc=formula]", "=TaxRate*2");
    settle().await;
    assert!(find(&page, INPUTS_NONE).is_none(), "TaxRate is a name");
    assert_eq!(count(&page, INPUT_ROW), 1);
}

/// dc-5z659: a link that carries an input (`in.<name>`) opens on the form with that input.
#[wasm_bindgen_test]
async fn dc_5z659__a_link_with_an_input_opens_the_form() {
    let link = calc_skin::ExplorerLink::parse("#f=%3DRate%2A2&in.Rate=0.05").unwrap();
    let page = page_with(Some(link));
    settle().await;
    assert!(find(&page, INPUTS_NONE).is_none());
    assert_eq!(count(&page, INPUT_ROW), 1);
    let name = must(&page, "[data-skin0=input-row] input").unchecked_into::<web_sys::HtmlInputElement>();
    assert_eq!(name.value(), "Rate");
}
