//! The view documents a person can start a view of their own from. Each is plain data: what it does, the public
//! blocks and commands do.

use calc_skin::{ViewId, ViewManifest};

/// Excel 2003's nine menus and its Standard and Formatting toolbars, in their order and with their letters, from
/// Microsoft's public documentation of that release. An entry DNA Calc cannot do says so and who owns it.
pub const RETRO: &str = match core::str::from_utf8(include_bytes!("../data/retro.view.json")) {
    Ok(text) => text,
    Err(_) => panic!("the document is UTF-8"),
};

/// Retro as a view with this ID.
pub fn retro(id: ViewId) -> ViewManifest {
    ViewManifest { id, ..serde_json::from_str(RETRO).expect("the public document reads") }
}
