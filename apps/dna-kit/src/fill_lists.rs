//! The user's own fill lists, kept with their other personal worksheet settings and not in a workbook, as in Excel.
use crate::Session;
use leptos::prelude::*;

/// The lists every program has. The workbook's fill knows them itself (calc-host's copy.rs).
pub const BUILT_IN: [&[&str]; 4] = [
    &["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    &[
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ],
    &[
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ],
    &[
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
];

#[cfg(target_arch = "wasm32")]
const KEY: &str = "dnacalc.classic.fill-lists";

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[derive(Clone, Copy)]
struct Own(RwSignal<Vec<Vec<String>>>);

impl Default for Own {
    fn default() -> Self {
        #[cfg(target_arch = "wasm32")]
        let kept = storage()
            .and_then(|storage| storage.get_item(KEY).ok().flatten())
            .and_then(|text| serde_json::from_str::<Vec<Vec<String>>>(&text).ok())
            .unwrap_or_default();
        #[cfg(not(target_arch = "wasm32"))]
        let kept = Vec::new();
        Self(RwSignal::new(kept))
    }
}

/// The user's lists, in the order they were added.
pub fn own(session: Session) -> Vec<Vec<String>> {
    session.local::<Own>().0.get_untracked()
}

pub fn set(session: Session, lists: Vec<Vec<String>>) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage() {
        let _ = match serde_json::to_string(&lists) {
            Ok(text) if !lists.is_empty() => storage.set_item(KEY, &text),
            _ => storage.remove_item(KEY),
        };
    }
    session.local::<Own>().0.set(lists);
}
