//! Which font the page shows a workbook's text in, where the workbook asks for one that this computer doesn't have. The
//! page finds that out (`web/boot.js`, `window.__dnacalcFonts`); this is what the rest of DNA Calc asks. The reasons are
//! in docs/design/COMPATIBILITY.md.
use crate::notice::{Choice, Gap};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue};
use web_sys::js_sys;

/// The storage key: `own` while the person wants Morrow Sans in the place of Aptos everywhere, and absent otherwise.
/// boot.js reads it too.
#[cfg(target_arch = "wasm32")]
const KEY: &str = "dnacalc.fonts";
/// What the page says when the text is drawn in other fonts from now on.
pub const CHANGED: &str = "dnacalc-fonts";
pub const NOTICE: &str = "fonts";
/// Microsoft's own page. Nobody else may hand the fonts on.
pub const APTOS: &str = "https://www.microsoft.com/download/details.aspx?id=106087";

/// Where the page has Aptos from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// It is installed on this computer.
    Installed,
    /// Office downloaded it for itself, and DNA Calc reads it there.
    Office,
    /// Nowhere, or the person prefers it so: Morrow Sans is shown.
    Own,
}

fn page() -> Option<JsValue> {
    // Outside a browser there is no window to ask.
    if cfg!(not(target_arch = "wasm32")) {
        return None;
    }
    js_sys::Reflect::get(&JsValue::from(web_sys::window()?), &"__dnacalcFonts".into()).ok().filter(JsValue::is_object)
}

fn call(name: &str, argument: &JsValue) -> Option<JsValue> {
    let page = page()?;
    js_sys::Reflect::get(&page, &name.into()).ok()?.dyn_into::<js_sys::Function>().ok()?.call1(&page, argument).ok()
}

thread_local! {
    static REVISION: ArcRwSignal<u64> = {
        let revision = ArcRwSignal::new(0);
        #[cfg(target_arch = "wasm32")]
        {
            let changed = revision.clone();
            let changed = leptos::wasm_bindgen::closure::Closure::<dyn Fn()>::new(move || changed.update(|revision| *revision += 1));
            if let Some(window) = web_sys::window() {
                let _ = window.add_event_listener_with_callback(CHANGED, changed.as_ref().unchecked_ref());
            }
            // As long as the page.
            changed.forget();
        }
        revision
    };
}

fn follow() {
    REVISION.with(ArcRwSignal::track);
}

/// Where Aptos comes from now, read reactively.
pub fn source() -> Source {
    follow();
    let said = page().and_then(|page| js_sys::Reflect::get(&page, &"source".into()).ok()).and_then(|source| source.as_string());
    match said.as_deref() {
        Some("installed") => Source::Installed,
        Some("office") => Source::Office,
        _ => Source::Own,
    }
}

/// Whether the person wants Morrow Sans also where there is Aptos.
pub fn prefers_own() -> bool {
    follow();
    #[cfg(target_arch = "wasm32")]
    return window().local_storage().ok().flatten().and_then(|storage| storage.get_item(KEY).ok().flatten()).as_deref() == Some("own");
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// From now on show Aptos in Morrow Sans, or in Aptos where there is one, and remember it in this browser.
pub fn choose(own: bool) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = window().local_storage().ok().flatten() {
        let _ = if own { storage.set_item(KEY, "own") } else { storage.remove_item(KEY) };
    }
    call("use", &own.into());
}

/// The font that DNA Calc has for one of Aptos's families.
pub fn own_for(family: &str) -> Option<&'static str> {
    [("Aptos Narrow", "Morrow Sans Narrow"), ("Aptos", "Morrow Sans"), ("Aptos Display", "Morrow Sans Display")].into_iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(family)).map(|(_, own)| own)
}

/// What is to be said of a font, read reactively: nothing where the text is shown in that font itself.
pub fn gap(family: &str) -> Option<Gap> {
    let here = || call("has", &family.into()).is_none_or(|has| has.as_bool() != Some(false));
    if family.is_empty() || if own_for(family).is_some() { source() != Source::Own } else { here() } {
        return None;
    }
    Some(describe(family, prefers_own(), installs()))
}

/// Whether Microsoft's download is for this computer: it has fonts for Windows and for a Mac.
fn installs() -> bool {
    #[cfg(target_arch = "wasm32")]
    return window().navigator().user_agent().is_ok_and(|agent| agent.contains("Windows NT") || agent.contains("Macintosh"));
    #[cfg(not(target_arch = "wasm32"))]
    true
}

fn describe(family: &str, prefers_own: bool, installs: bool) -> Gap {
    let stays = "The workbook itself keeps its font.";
    let Some(own) = own_for(family) else {
        let text = if family.eq_ignore_ascii_case("Calibri") {
            format!("DNA Calc shows it in Carlito, an open font whose letters are as wide. {stays}")
        } else {
            format!("DNA Calc shows it in another font, so the letters and their widths can differ from what Excel shows. {stays}")
        };
        return Gap { notice: Some(NOTICE), title: format!("{family} isn't on this computer"), text, ..Gap::default() };
    };
    let title = if prefers_own { format!("{family} is shown in {own}") } else { format!("{family} isn't on this computer") };
    let text = format!("{}DNA Calc shows it in {own}, an open font that is as wide, so a text takes the room that it takes in Excel. \
        The letters look a little different. {stays}", if prefers_own { "You chose this. " } else { "It comes with Office. " });
    Gap {
        notice: Some(NOTICE), title, text,
        choices: vec![
            Choice { label: "Use Aptos when this computer has it", chosen: !prefers_own, choose: || choose(false) },
            Choice { label: "Always use Morrow Sans in its place", chosen: prefers_own, choose: || choose(true) },
        ],
        link: (installs && !prefers_own).then_some(("Get Aptos from Microsoft", APTOS, "Install it, then open DNA Calc again.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_wzvrp_a_notice_says_what_is_shown_and_what_can_be_done() {
        let missing = describe("Aptos Narrow", false, true);
        assert_eq!(missing.title, "Aptos Narrow isn't on this computer");
        assert!(missing.text.contains("Morrow Sans Narrow") && missing.link.is_some_and(|(_, address, _)| address == APTOS));
        assert_eq!(missing.choices.iter().map(|choice| choice.chosen).collect::<Vec<_>>(), [true, false]);
        // Microsoft has no fonts for Linux, and who chose Morrow Sans needs none.
        assert!(describe("Aptos", false, false).link.is_none() && describe("aptos", true, true).link.is_none());
        let other = describe("Garamond", false, true);
        assert!(other.choices.is_empty() && other.link.is_none());
        assert!(describe("Calibri", false, true).text.contains("Carlito"));
    }
}
