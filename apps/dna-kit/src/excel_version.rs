//! Which version of Excel the workbooks answer as: the person's own choice, kept where the processor's is
//! ([`crate::processor`]).
use crate::Session;
use calc_skin::Operation;
use leptos::prelude::*;

#[cfg(target_arch = "wasm32")]
const KEY: &str = "dnacalc.excel-version";

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn kept() -> Option<u32> {
    #[cfg(target_arch = "wasm32")]
    return storage()?.get_item(KEY).ok()??.parse().ok();
    #[cfg(not(target_arch = "wasm32"))]
    None
}

/// Answer as this version from now on. Nothing is kept for the newest, so that who has it gets the next one too.
pub fn choose(session: Session, version: u32) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage() {
        let known = untrack(|| session.summary()).and_then(|summary| summary.excel_version).map(|facts| facts.known);
        let newest = known.is_some_and(|known| known.first() == Some(&version));
        let _ = if newest { storage.remove_item(KEY) } else { storage.set_item(KEY, &version.to_string()) };
    }
    session.operate(Operation::SetExcelVersion(version), None);
}

/// Brings the choice of an earlier day back when the first workbook is there, and once: a program may choose
/// another afterwards.
pub fn restore(session: Session) {
    let Some(kept) = kept() else { return };
    Effect::new(move |done: Option<bool>| {
        if done == Some(true) {
            return true;
        }
        let Some(facts) = session.summary().and_then(|summary| summary.excel_version) else { return false };
        if facts.in_use != kept && facts.known.contains(&kept) {
            session.operate(Operation::SetExcelVersion(kept), None);
        }
        true
    });
}
