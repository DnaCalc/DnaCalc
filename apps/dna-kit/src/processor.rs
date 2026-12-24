//! Whose processor's last digits the workbooks have: the person's own choice, kept in this browser as their other
//! personal settings are and never in a workbook (dc-vnkxi).
use crate::Session;
use calc_skin::{Operation, Processor};
use leptos::prelude::*;

#[cfg(target_arch = "wasm32")]
const KEY: &str = "dnacalc.processor";

pub(crate) fn name(processor: Processor) -> &'static str {
    match processor {
        Processor::This => "this",
        Processor::Intel => "intel",
        Processor::Amd => "amd",
    }
}

pub(crate) fn named(name: &str) -> Option<Processor> {
    [Processor::This, Processor::Intel, Processor::Amd].into_iter().find(|&processor| self::name(processor) == name)
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn kept() -> Option<Processor> {
    #[cfg(target_arch = "wasm32")]
    return storage().and_then(|storage| storage.get_item(KEY).ok().flatten()).and_then(|text| named(&text));
    #[cfg(not(target_arch = "wasm32"))]
    None
}

/// Calculate as this processor from now on. "This computer's" is the default, so nothing is kept for it.
pub fn choose(session: Session, processor: Processor) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage() {
        let _ = match processor {
            Processor::This => storage.remove_item(KEY),
            other => storage.set_item(KEY, name(other)),
        };
    }
    session.operate(Operation::SetProcessor(processor), None);
}

/// Brings the choice of an earlier day back when the first workbook is there, and once: a program may choose
/// another afterwards.
pub fn restore(session: Session) {
    let Some(kept) = kept() else { return };
    Effect::new(move |done: Option<bool>| {
        if done == Some(true) {
            return true;
        }
        let Some(facts) = session.summary().and_then(|summary| summary.processor) else { return false };
        if facts.in_use != kept && (kept != Processor::This || facts.this_available) {
            session.operate(Operation::SetProcessor(kept), None);
        }
        true
    });
}
