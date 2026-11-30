//! Classic's personal worksheet preferences.

use dna_kit::Session;
use leptos::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct Flag {
    #[cfg(target_arch = "wasm32")]
    key: &'static str,
    state: RwSignal<bool>,
}

impl Flag {
    fn new(key: &'static str) -> Self {
        #[cfg(target_arch = "wasm32")]
        let enabled = storage()
            .and_then(|storage| storage.get_item(key).ok().flatten())
            .as_deref()
            != Some("off");
        #[cfg(not(target_arch = "wasm32"))]
        let enabled = {
            let _ = key;
            true
        };
        Self {
            #[cfg(target_arch = "wasm32")]
            key,
            state: RwSignal::new(enabled),
        }
    }

    pub(super) fn enabled(self) -> bool {
        self.state.get_untracked()
    }

    pub(super) fn observe(self) -> bool {
        self.state.get()
    }

    pub(super) fn set(self, enabled: bool) {
        self.state.set(enabled);
        #[cfg(target_arch = "wasm32")]
        if let Some(storage) = storage() {
            if enabled {
                let _ = storage.remove_item(self.key);
            } else {
                let _ = storage.set_item(self.key, "off");
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[derive(Clone, Copy)]
struct Preferences {
    cell_dragging: Flag,
    overwrite_alert: Flag,
    direct_editing: Flag,
    table_names: Flag,
    generate_getpivotdata: Flag,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            cell_dragging: Flag::new("dnacalc.classic.cell-dragging"),
            overwrite_alert: Flag::new("dnacalc.classic.alert-before-overwriting"),
            direct_editing: Flag::new("dnacalc.classic.edit-directly-in-cells"),
            table_names: Flag::new("dnacalc.classic.table-names-in-formulas"),
            generate_getpivotdata: Flag::new("dnacalc.classic.generate-getpivotdata"),
        }
    }
}

pub(super) fn cell_dragging(session: Session) -> Flag {
    session.local::<Preferences>().cell_dragging
}

pub(super) fn overwrite_alert(session: Session) -> Flag {
    session.local::<Preferences>().overwrite_alert
}

pub(super) fn direct_editing(session: Session) -> Flag {
    session.local::<Preferences>().direct_editing
}

pub(super) fn table_names(session: Session) -> Flag {
    session.local::<Preferences>().table_names
}

pub(super) fn generate_getpivotdata(session: Session) -> Flag {
    session.local::<Preferences>().generate_getpivotdata
}
