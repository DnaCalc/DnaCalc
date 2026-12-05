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
    let document = web_sys::window().unwrap().document().unwrap();
    let parent = document.create_element("div").unwrap();
    document.body().unwrap().append_child(&parent).unwrap();
    let mount = parent.clone().unchecked_into::<web_sys::HtmlElement>();
    let mut registry = Registry::default();
    dna_view_explorer::install(&mut registry);
    let handle = leptos::mount::mount_to(mount, move || {
        let context = FormulaContext {
            port: Rc::new(Sums),
            draft: Trial { formula: "=0.3".into(), ..Trial::default() },
            auto_preview: false,
            persist: None,
            clock: || None,
            status: RwSignal::new("Ready"),
            apply: None,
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

/// dc-z5s6h: the Gallery lists every plate in its categories, the Hall of Shame is its own section
/// with its blurb, and the art plates are fixed-width.
#[wasm_bindgen_test]
async fn dc_z5s6h__the_gallery_lists_every_plate_and_the_hall_of_shame() {
    let page = page();
    settle().await;
    assert_eq!(count(&page, "[data-gallery-plate]"), 60);
    assert_eq!(count(&page, "[data-gallery-category]"), 7);
    let shame = must(&page, "[data-gallery-category=hall-of-shame]");
    assert_eq!(shame.query_selector_all("[data-gallery-plate]").unwrap().length(), 19);
    assert!(shame.text_content().unwrap().contains("DNA Calc reproduces every one of these"));
    assert_eq!(count(&page, ".dna-fe-gallery-art"), 6, "the six art plates show Excel's answer fixed-width");
}

/// dc-z5s6h: a plate shows the answer the port gave beside Excel's recorded one, and a plate the
/// port does not answer as Excel does says so (this scripted port only adds constants, so the
/// factorial plate differs: counted, never hidden). Run it loads the formula, Break it asks.
#[wasm_bindgen_test]
async fn dc_z5s6h__a_plate_shows_the_engine_answer_beside_excels_and_loads_into_the_editor() {
    let page = page();
    let plate = must(&page, "[data-gallery-plate=lambda-factorial]");
    plate.query_selector("[data-gallery=show]").unwrap().unwrap().unchecked_into::<web_sys::HtmlElement>().click();
    settle().await;
    let verdict = plate.query_selector("[data-gallery=verdict]").unwrap().expect("a verdict line").text_content().unwrap();
    assert!(verdict.starts_with("Differs from Excel"), "{verdict}");
    assert_eq!(plate.query_selector("[data-gallery=excel]").unwrap().unwrap().text_content().unwrap(), "3628800");
    assert!(must(&page, "[data-gallery=summary]").text_content().unwrap().contains("0 of 1 shown match Excel"));
    plate.query_selector("[data-gallery=break]").unwrap().unwrap().unchecked_into::<web_sys::HtmlElement>().click();
    settle().await;
    let editor = must(&page, "textarea[data-onecalc=formula]").unchecked_into::<web_sys::HtmlTextAreaElement>();
    assert!(editor.value().starts_with("=LET(factorial,"), "{}", editor.value());
    assert!(must(&page, "[data-gallery=prompt]").text_content().unwrap().contains("170"));
}
