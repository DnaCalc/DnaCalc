//! The shared application frame in its level-zero configuration.

pub mod workbook;

/// The page's tests name the shell as an outside program would.
#[cfg(all(test, not(target_arch = "wasm32")))]
extern crate self as dna_shell;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../tests/page/mod.rs"]
mod page;

use calc_skin::{FormulaPort, Trial};
use dna_kit::{FormulaContext, Registry};
use leptos::prelude::*;
use std::rc::Rc;

/// What the formula-only frame opens with.
pub struct FormulaStart {
    pub draft: Trial,
    pub auto_preview: bool,
    pub persist: Option<fn(Trial)>,
    pub clock: fn() -> Option<f64>,
    /// The link the page opened with, if any.
    pub link: Option<calc_skin::ExplorerLink>,
    /// Mounted in a site page, which has its own title, `<main>` and footer.
    pub site: bool,
    /// The small box of a page about something else.
    pub compact: bool,
}

pub fn formula(
    registry: &Registry,
    port: Rc<dyn FormulaPort>,
    start: FormulaStart,
) -> impl IntoView + use<> {
    let FormulaStart {
        draft,
        auto_preview,
        persist,
        clock,
        link,
        site,
        compact,
    } = start;
    let status = RwSignal::new("Ready");
    let stage = registry.mount_formula(FormulaContext {
        port,
        draft,
        auto_preview,
        persist,
        clock,
        status,
        apply: None,
        link,
        site,
        compact,
        workbook_functions: None,
    });
    if site {
        // The site page has the h1, the <main> landmark and the footer: one of each (fxi1 pick 22).
        return view! {
            <div class="dna-fe-frame dna-fe-site" data-skin0="frame">
                <div class="dna-fe-stage">{stage}</div>
            </div>
        }
        .into_any();
    }
    view! {
        <div class="dna-fe-frame" data-skin0="frame">
            <header class="dna-fe-mast">
                <span class="dna-fe-mark" aria-hidden="true"><i></i><i></i></span>
                <span>{calc_identity::THIS.name}</span>
                <h1 class="dna-fe-mast-title">"Formula Explorer"</h1>
            </header>
            <main class="dna-fe-stage">{stage}</main>
            <footer class="dna-fe-strip" role="status">{move || status.get()}</footer>
        </div>
    }
    .into_any()
}
