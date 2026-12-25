//! Classic's dialog boxes: one model, one frame, and one family per Excel dialog.

pub(crate) mod canvas;
mod controls;
mod file_prompt;
mod frame;
pub mod layout;
pub mod model;
pub mod piece;
mod prompt;
mod question;

pub(crate) use frame::{complete, open_with_target, opening_takes};
pub use frame::{
    ACCEPT, CANCEL, Commit, Family, STANDARD_COLORS, Target, accept, change, close, close_left, commands, is_ready, key,
    mount, mount_docked, open, poll, press, probe, read, say, show, state, target,
};
pub(crate) use prompt::close_with_owner;
pub use prompt::{mount_deletion, mount_prompts, sheet_use, sheet_uses};
pub use model::{Choice, Field, FieldId, Focus, KeyAction, Kind, Own, Spec, State, Tab, Value, caption};

use leptos::prelude::*;

/// Opens a mounted dialog beside the page's content, without taking the page from it.
pub(crate) fn show_docked(element: NodeRef<leptos::html::Dialog>) {
    Effect::new(move |_| {
        if let Some(dialog) = element.get()
            && !dialog.open()
        {
            dialog.show();
        }
    });
}

/// Open a mounted workbook dialog using native focus handling.
pub fn show_modal(element: NodeRef<leptos::html::Dialog>) {
    Effect::new(move |_| {
        if let Some(dialog) = element.get()
            && !dialog.open()
        {
            let _ = dialog.show_modal();
        }
    });
}
