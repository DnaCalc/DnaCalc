//! What tables do by themselves after an entry: the person's own choice, kept in this browser as their other personal
//! settings are and never in a workbook (dc-p1ef1.14).
use crate::Session;
use calc_skin::{Operation, TableTyping};
use leptos::prelude::*;

#[cfg(target_arch = "wasm32")]
const KEYS: [&str; 2] = ["dnacalc.table-growth", "dnacalc.table-formulas"];

/// Both are on until the person turns one off.
fn kept() -> TableTyping {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = window().local_storage().ok().flatten() {
        let [grow, fill] = KEYS.map(|key| storage.get_item(key).ok().flatten().as_deref() != Some("off"));
        return TableTyping { grow, fill };
    }
    TableTyping { grow: true, fill: true }
}

pub fn choose(session: Session, typing: TableTyping) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = window().local_storage().ok().flatten() {
        for (key, on) in KEYS.into_iter().zip([typing.grow, typing.fill]) {
            let _ = if on { storage.remove_item(key) } else { storage.set_item(key, "off") };
        }
    }
    session.operate(Operation::SetTableTyping(typing), None);
}

/// Brings the choice of an earlier day back when the first workbook is there, and once: a program may choose
/// otherwise afterwards.
pub fn restore(session: Session) {
    let kept = kept();
    if kept.grow && kept.fill {
        return;
    }
    Effect::new(move |done: Option<bool>| {
        if done == Some(true) {
            return true;
        }
        let Some(now) = session.summary().and_then(|summary| summary.table_typing) else { return false };
        if now != kept {
            session.operate(Operation::SetTableTyping(kept), None);
        }
        true
    });
}
