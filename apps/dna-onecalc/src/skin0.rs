//! Formula-only composition for standalone and embedded pages.

use crate::port::{Link, Reply, Request};
use calc_skin::{
    ExplorerLink, FormulaOperation, FormulaPort, FormulaQuery, FormulaReply, Refusal, Trial,
};
use dna_formula_ui::web::serial_clock;
use leptos::prelude::*;
use std::{cell::RefCell, rc::Rc};
use web_sys::{HtmlElement, Storage};

const DRAFT: &str = "dna-formula-explorer:1";

struct Local(RefCell<calc_formula_host::FormulaHost>);

impl FormulaPort for Local {
    fn ask(&self, query: FormulaQuery, complete: FormulaReply) {
        let answer = self.0.borrow_mut().handle(query);
        complete(answer);
    }

    fn operate(&self, operation: FormulaOperation, complete: FormulaReply) {
        let answer = self.0.borrow_mut().operate(operation);
        complete(answer);
    }
}

struct Native(Box<dyn Link>);

impl Native {
    fn request(&self, request: Request, complete: FormulaReply) {
        self.0.call(
            request,
            Box::new(move |reply| {
                complete(match reply {
                    Reply::SkinFormula(answer) => answer,
                    Reply::Refused { message } => Err(Refusal::Transport(message)),
                    _ => Err(Refusal::Transport("Unexpected formula reply".into())),
                });
            }),
        );
    }
}

impl FormulaPort for Native {
    fn ask(&self, query: FormulaQuery, complete: FormulaReply) {
        self.request(Request::SkinFormula(query), complete);
    }

    fn operate(&self, operation: FormulaOperation, complete: FormulaReply) {
        self.request(Request::SkinOperation(operation), complete);
    }
}

/// The link the page opened with: the host element's `data-link`, else the address's fragment.
fn fragment(parent: &HtmlElement) -> Option<ExplorerLink> {
    let location = web_sys::window()?.location();
    let fragment = parent
        .get_attribute("data-link")
        .or_else(|| location.hash().ok())?;
    ExplorerLink::parse(&fragment).filter(|link| link.formula.is_some() || link.function.is_some())
}

fn storage() -> Option<Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn restore() -> Option<Trial> {
    let contents = storage()?.get_item(DRAFT).ok().flatten()?;
    let mut draft: Trial = serde_json::from_str(&contents).ok()?;
    draft.caller = None;
    draft.now = None;
    Some(draft)
}

fn persist(mut draft: Trial) {
    draft.caller = None;
    draft.now = None;
    if let (Some(storage), Ok(text)) = (storage(), serde_json::to_string(&draft)) {
        let _ = storage.set_item(DRAFT, &text);
    }
}

/// What the visitor typed into the page shell's cold-start field before the engine arrived
/// (`web/index.html`, `web/boot.js`): its text, selection and focus. Only a field the visitor
/// changed is adopted; an untouched one holds what the app opens anyway.
struct Cold {
    text: String,
    selection: (u32, u32),
    focused: bool,
}

/// Takes the cold-start field out of the page, returning what the visitor typed into it.
fn adopt_cold() -> Option<Cold> {
    use wasm_bindgen::JsCast;
    let document = web_sys::window()?.document()?;
    let field = document
        .get_element_by_id("onecalc-cold")
        .and_then(|element| element.dyn_into::<web_sys::HtmlTextAreaElement>().ok());
    let cold = field.as_ref().and_then(|field| {
        field.has_attribute("data-touched").then(|| Cold {
            text: field.value(),
            selection: (
                field.selection_start().ok().flatten().unwrap_or(0),
                field.selection_end().ok().flatten().unwrap_or(0),
            ),
            focused: document
                .active_element()
                .is_some_and(|active| field.is_same_node(Some(&active))),
        })
    });
    if let Some(loading) = document.get_element_by_id("onecalc-loading") {
        loading.remove();
    }
    cold
}

/// Puts the caret where it was in the cold-start field, in the mounted editor.
fn restore_caret(parent: &HtmlElement, cold: &Cold) {
    use wasm_bindgen::JsCast;
    if !cold.focused {
        return;
    }
    if let Some(field) = parent
        .query_selector("[data-onecalc=formula]")
        .ok()
        .flatten()
        .and_then(|element| element.dyn_into::<web_sys::HtmlTextAreaElement>().ok())
    {
        let _ = field.focus();
        let _ = field.set_selection_range(cold.selection.0, cold.selection.1);
    }
}

pub fn mount(parent: HtmlElement) {
    let port: Rc<dyn FormulaPort> = match crate::bridge::connect() {
        Some(link) => Rc::new(Native(Box::new(link))),
        None => Rc::new(Local(RefCell::default())),
    };
    let standalone = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.body())
        .is_some_and(|body| body.has_attribute("data-onecalc-standalone"));
    let link = fragment(&parent);
    let linked = link.is_some();
    let cold = adopt_cold();
    let restored = match link {
        None if standalone => restore(),
        _ => None,
    };
    // A first visit opens on a formula with its answer (fxi1 pick 4).
    let auto_preview = link.is_some() || restored.is_none();
    let mut draft = match (&link, restored) {
        (Some(link), _) => link.trial(),
        (None, Some(restored)) => restored,
        (None, None) => Trial {
            formula: dna_view_explorer::COLD_START.to_owned(),
            ..Trial::default()
        },
    };
    if let Some(cold) = &cold {
        draft.formula = cold.text.clone();
    }
    // A linked example should leave a saved scratchpad available on returning to the bare URL.
    let save = (standalone && !linked).then_some(persist as fn(Trial));
    let mut registry = dna_kit::Registry::default();
    dna_view_explorer::install(&mut registry);
    let site = parent.has_attribute("data-onecalc-site");
    let compact = parent.has_attribute("data-onecalc-box");
    let host = parent.clone();
    let handle = mount_to(parent, move || {
        dna_shell::formula(
            &registry,
            port,
            dna_shell::FormulaStart {
                draft,
                auto_preview,
                persist: save,
                clock: serial_clock,
                link,
                site,
                compact,
            },
        )
    });
    if let Some(cold) = &cold {
        restore_caret(&host, cold);
    }
    std::mem::forget(handle);
}
