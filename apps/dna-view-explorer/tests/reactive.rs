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
    page_with_port(link, Rc::new(Sums))
}

fn page_with_port(
    link: Option<calc_skin::ExplorerLink>,
    port: Rc<dyn FormulaPort>,
) -> web_sys::Element {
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
            port,
            draft,
            auto_preview: false,
            persist: None,
            clock: || None,
            status: RwSignal::new("Ready"),
            apply: None,
            link,
            site: false,
            compact: false,
            workbook_functions: None,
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

#[wasm_bindgen_test]
async fn a_listed_xlam_requires_review_and_confirmation_on_the_page() {
    use calc_skin::{NativeProvider, ProviderCatalog, ProviderOperation};
    use std::cell::RefCell;

    struct Listed(RefCell<Vec<ProviderOperation>>);
    fn candidate() -> NativeProvider {
        NativeProvider {
            path: r"C:\Examples\DnaExamples.xlam".into(),
            sha256: format!("sha256:{}", "a".repeat(64)),
        }
    }
    impl FormulaPort for Listed {
        fn ask(&self, query: FormulaQuery, complete: FormulaReply) {
            if matches!(query, FormulaQuery::Providers) {
                complete(Ok(FormulaAnswer::Providers(ProviderCatalog {
                    native: true,
                    listed_xlams: vec![candidate()],
                    ..Default::default()
                })));
            } else {
                Sums.ask(query, complete);
            }
        }
        fn operate(&self, operation: FormulaOperation, complete: FormulaReply) {
            let FormulaOperation::Provider(op) = operation else {
                return Sums.operate(operation, complete);
            };
            self.0.borrow_mut().push(op.clone());
            complete(Ok(match op {
                ProviderOperation::ReviewListedXlam(_) => {
                    FormulaAnswer::ProviderCandidate(Some(candidate()))
                }
                ProviderOperation::CancelNative => FormulaAnswer::ProviderCandidate(None),
                ProviderOperation::LoadNative => FormulaAnswer::Providers(ProviderCatalog {
                    native: true,
                    ..Default::default()
                }),
                _ => panic!("unexpected provider request"),
            }));
        }
    }

    let port = Rc::new(Listed(RefCell::default()));
    let page = page_with_port(None, port.clone());
    settle().await;
    assert!(text(&page, "[data-skin0=listed-xlam]").contains(&candidate().path));
    assert!(port.0.borrow().is_empty());
    click(&page, "[data-skin0=review-xlam]");
    settle().await;
    let trust = text(&page, ".dna-fe-trust");
    assert!(trust.contains(&candidate().sha256) && trust.contains("VBA"));
    click(&page, "[data-skin0=cancel-native]");
    settle().await;
    assert!(find(&page, ".dna-fe-trust").is_none());
    click(&page, "[data-skin0=review-xlam]");
    settle().await;
    click(&page, "[data-skin0=load-native]");
    settle().await;
    assert!(find(&page, "[data-skin0=listed-xlam]").is_none());
    assert!(find(&page, ".dna-fe-trust").is_none());
    let review = ProviderOperation::ReviewListedXlam(candidate());
    assert_eq!(
        *port.0.borrow(),
        [
            review.clone(),
            ProviderOperation::CancelNative,
            review,
            ProviderOperation::LoadNative,
        ]
    );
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

fn click(page: &web_sys::Element, selector: &str) {
    must(page, selector).unchecked_into::<web_sys::HtmlElement>().click();
}

fn text(page: &web_sys::Element, selector: &str) -> String {
    must(page, selector).text_content().unwrap_or_default()
}

fn inside(outer: &web_sys::Element, inner: &web_sys::Element) -> bool {
    outer.contains(Some(inner.unchecked_ref::<web_sys::Node>()))
}

fn key(element: &web_sys::Element, name: &str) {
    let init = web_sys::KeyboardEventInit::new();
    init.set_key(name);
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init).unwrap();
    element.dispatch_event(&event).unwrap();
}

/// The mode the Explorer remembers in this browser (`MODE_KEY` in the crate).
fn forget_mode() {
    let storage = web_sys::window().unwrap().local_storage().unwrap().unwrap();
    storage.remove_item("dna-formula-explorer:calc").unwrap();
}

/// dc-scfr4 (owner 2026-12-07): the answer band comes straight after the formula; the actions
/// (Calculation Options, Share, Add-ins and tools) follow the band, on the row with Display &
/// settings; the examples heading reads 'Formula Examples - Start Here'.
#[wasm_bindgen_test]
async fn dc_scfr4__the_band_follows_the_formula_and_the_actions_follow_the_band() {
    forget_mode();
    let page = page();
    settle().await;
    let editor = must(&page, ".fx-card .dna-fe-editor");
    let band = must(&page, "[data-skin0=answer]");
    assert_eq!(editor.next_element_sibling().as_ref(), Some(&band), "the band is directly under the formula");
    let row = must(&page, "[data-skin0=action-row]");
    for part in ["[data-skin0=display-toggle]", "[data-skin0=calc-options]", "[data-skin0=share]", "[data-skin0=more]"] {
        assert!(inside(&row, &must(&page, part)), "{part} is on the action row");
    }
    assert!(!inside(&must(&page, ".fx-card"), &row), "the actions are not in the formula card");
    let after = band.compare_document_position(row.unchecked_ref::<web_sys::Node>());
    assert_ne!(after & web_sys::Node::DOCUMENT_POSITION_FOLLOWING, 0, "the action row comes after the band");
    assert!(find(&page, "[data-skin0=calc-mode]").is_none(), "the Calculate select is gone");
    assert!(find(&page, "[data-skin0=evaluate]").is_none(), "Automatic shows no Calculate button");
    assert_eq!(text(&page, "#fx-start-heading"), "Formula Examples - Start Here");
    // The notes line sits in the band: the type, then the state.
    let notes = must(&page, "[data-skin0=answer-notes]");
    assert!(inside(&band, &notes));
    assert!(inside(&notes, &must(&page, "[data-skin0=answer-state]")));
}

/// dc-scfr4: the Calculation Options button opens a menu with Automatic and Manual, the current
/// one checked. Manual adds Calculate Now beside it; an edit leaves the answer out of date until
/// Calculate Now or F9 (in the formula with nothing selected, or anywhere on the bench).
#[wasm_bindgen_test]
async fn dc_scfr4__calculation_options_switch_to_manual_with_calculate_now_and_f9() {
    forget_mode();
    let page = page();
    settle().await;
    let menu = must(&page, "[data-skin0=calc-menu]");
    assert_eq!(menu.get_attribute("role").as_deref(), Some("menu"));
    assert!(menu.has_attribute("hidden"), "the menu starts closed");
    assert_eq!(text(&page, "[data-skin0=calc-options]").trim_end_matches(" ▾"), "Calculation Options");
    click(&page, "[data-skin0=calc-options]");
    settle().await;
    assert!(!menu.has_attribute("hidden"), "the button opens the menu");
    assert_eq!(must(&page, "[data-skin0=calc-options]").get_attribute("aria-expanded").as_deref(), Some("true"));
    assert_eq!(count(&page, "[data-skin0=calc-menu] [role=menuitemradio]"), 2);
    assert_eq!(must(&page, "[data-skin0=calc-auto]").get_attribute("aria-checked").as_deref(), Some("true"));
    assert_eq!(must(&page, "[data-skin0=calc-manual]").get_attribute("aria-checked").as_deref(), Some("false"));
    click(&page, "[data-skin0=calc-manual]");
    settle().await;
    assert!(menu.has_attribute("hidden"), "choosing closes the menu");
    assert_eq!(must(&page, "[data-skin0=calc-manual]").get_attribute("aria-checked").as_deref(), Some("true"));
    assert_eq!(must(&page, "[data-skin0=calc-auto]").get_attribute("aria-checked").as_deref(), Some("false"));
    assert_eq!(text(&page, "[data-skin0=evaluate]"), "Calculate Now");

    click(&page, "[data-skin0=evaluate]");
    settle().await;
    assert_eq!(text(&page, "[data-skin0=raw]"), "0.3");
    assert_eq!(must(&page, "[data-skin0=answer]").get_attribute("data-phase").as_deref(), Some("settled"));

    type_into(&page, "[data-onecalc=formula]", "=1+2");
    settle().await;
    let band = must(&page, "[data-skin0=answer]");
    assert_eq!(band.get_attribute("data-phase").as_deref(), Some("stale"));
    assert_eq!(text(&page, "[data-skin0=answer-state]"), "Out of date: Manual calculation. Press F9 or Calculate Now.");
    assert_eq!(text(&page, "[data-skin0=raw]"), "0.3", "the last answer stays, dimmed");
    assert_eq!(count(&page, "[data-skin0=answer] .fx-dim"), 1);

    // F9 in the formula with nothing selected calculates.
    let field = must(&page, "[data-onecalc=formula]");
    let area = field.unchecked_ref::<web_sys::HtmlTextAreaElement>();
    area.set_selection_range(4, 4).unwrap();
    key(&field, "F9");
    settle().await;
    assert_eq!(text(&page, "[data-skin0=raw]"), "3");
    assert_eq!(band.get_attribute("data-phase").as_deref(), Some("settled"));
    assert_eq!(field.unchecked_ref::<web_sys::HtmlTextAreaElement>().value(), "=1+2", "F9 left the formula alone");

    // F9 elsewhere on the bench calculates too.
    type_into(&page, "[data-onecalc=formula]", "=1+2+4");
    settle().await;
    assert_eq!(band.get_attribute("data-phase").as_deref(), Some("stale"));
    key(&must(&page, "[data-skin0=display-toggle]"), "F9");
    settle().await;
    assert_eq!(text(&page, "[data-skin0=raw]"), "7");

    // Escape closes the menu; Automatic takes Calculate Now away.
    click(&page, "[data-skin0=calc-options]");
    settle().await;
    key(&must(&page, "[data-skin0=calc-manual]"), "Escape");
    settle().await;
    assert!(menu.has_attribute("hidden"), "Escape closes the menu");
    click(&page, "[data-skin0=calc-options]");
    settle().await;
    click(&page, "[data-skin0=calc-auto]");
    settle().await;
    assert!(find(&page, "[data-skin0=evaluate]").is_none(), "Automatic shows no Calculate button");
    forget_mode();
}

fn active(page: &web_sys::Element, selector: &str) -> bool {
    let document = web_sys::window().unwrap().document().unwrap();
    document.active_element().is_some_and(|active| active == must(page, selector))
}

/// dc-1oo1j (owner 2026-12-07): Calculation Options ends, as in Excel, with Format Stale Values, a
/// check on unless turned off. In Manual an out-of-date answer is struck through while it is on;
/// turning it off only stops the drawing (the note still says the answer is out of date), and F9
/// clears it. The arrow keys move over all three items.
#[wasm_bindgen_test]
async fn dc_1oo1j__format_stale_values_strikes_an_out_of_date_answer_through() {
    forget_mode();
    dna_kit::stale_values::set_format_stale_values(true);
    let page = page();
    settle().await;
    click(&page, "[data-skin0=calc-options]");
    settle().await;
    assert_eq!(count(&page, "[data-skin0=calc-menu] [role=separator]"), 1);
    let item = must(&page, "[data-skin0=calc-menu] [role=menuitemcheckbox]");
    assert_eq!(item.get_attribute("data-skin0").as_deref(), Some("calc-format-stale"));
    assert_eq!(item.text_content().unwrap_or_default(), "✓Format Stale Values");
    assert_eq!(item.get_attribute("aria-checked").as_deref(), Some("true"), "on unless turned off");
    // From Automatic, down goes to Manual, then to Format Stale Values, then round again. (Opening
    // the menu focuses the checked item from a later task, which settle() does not wait for.)
    must(&page, "[data-skin0=calc-auto]").unchecked_ref::<web_sys::HtmlElement>().focus().unwrap();
    assert!(active(&page, "[data-skin0=calc-auto]"));
    key(&must(&page, "[data-skin0=calc-auto]"), "ArrowDown");
    assert!(active(&page, "[data-skin0=calc-manual]"));
    key(&must(&page, "[data-skin0=calc-manual]"), "ArrowDown");
    assert!(active(&page, "[data-skin0=calc-format-stale]"));
    key(&must(&page, "[data-skin0=calc-format-stale]"), "ArrowDown");
    assert!(active(&page, "[data-skin0=calc-auto]"));
    key(&must(&page, "[data-skin0=calc-auto]"), "ArrowUp");
    assert!(active(&page, "[data-skin0=calc-format-stale]"));
    click(&page, "[data-skin0=calc-manual]");
    settle().await;
    click(&page, "[data-skin0=evaluate]");
    settle().await;
    let band = must(&page, "[data-skin0=answer]");
    assert_eq!(band.get_attribute("data-struck").as_deref(), Some("false"), "a calculated answer is not struck");

    type_into(&page, "[data-onecalc=formula]", "=1+2");
    settle().await;
    assert_eq!(band.get_attribute("data-phase").as_deref(), Some("stale"));
    assert_eq!(band.get_attribute("data-struck").as_deref(), Some("true"), "the stale answer is struck through");
    assert_eq!(text(&page, "[data-skin0=formatted]"), "0.3");

    // Off: the drawing stops; the answer is still out of date and says so.
    click(&page, "[data-skin0=calc-options]");
    settle().await;
    click(&page, "[data-skin0=calc-format-stale]");
    settle().await;
    assert!(must(&page, "[data-skin0=calc-menu]").has_attribute("hidden"), "choosing closes the menu");
    assert_eq!(must(&page, "[data-skin0=calc-format-stale]").get_attribute("aria-checked").as_deref(), Some("false"));
    assert!(!dna_kit::stale_values::format_stale_values());
    assert_eq!(band.get_attribute("data-phase").as_deref(), Some("stale"));
    assert_eq!(band.get_attribute("data-struck").as_deref(), Some("false"));
    assert_eq!(text(&page, "[data-skin0=answer-state]"), "Out of date: Manual calculation. Press F9 or Calculate Now.");

    // On again, then F9 calculates and clears it.
    click(&page, "[data-skin0=calc-options]");
    settle().await;
    click(&page, "[data-skin0=calc-format-stale]");
    settle().await;
    assert_eq!(band.get_attribute("data-struck").as_deref(), Some("true"));
    key(&must(&page, "[data-skin0=display-toggle]"), "F9");
    settle().await;
    assert_eq!(text(&page, "[data-skin0=raw]"), "3");
    assert_eq!(band.get_attribute("data-struck").as_deref(), Some("false"), "F9 clears it");

    click(&page, "[data-skin0=calc-options]");
    settle().await;
    click(&page, "[data-skin0=calc-auto]");
    settle().await;
    forget_mode();
    dna_kit::stale_values::set_format_stale_values(true);
}
