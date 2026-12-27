//! Keys that were pressed before the editor in a cell or a menu had the keyboard. The browser gave them to the
//! worksheet, so the element gets them as events of the page. The browser itself does nothing for such an event: what
//! it does for a real key (a typed character, a deletion, a step of the caret, a pressed button) is done here.

use dna_skin_runtime::commands::KeyInput;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

pub(crate) fn press(element: &web_sys::HtmlElement, input: &KeyInput) {
    let event = |name| {
        let init = web_sys::KeyboardEventInit::new();
        init.set_key(&input.key);
        init.set_ctrl_key(input.ctrl);
        init.set_alt_key(input.alt);
        init.set_shift_key(input.shift);
        init.set_meta_key(input.meta);
        init.set_bubbles(true);
        init.set_cancelable(true);
        web_sys::KeyboardEvent::new_with_keyboard_event_init_dict(name, &init)
            .ok().and_then(|event| element.dispatch_event(&event).ok()).unwrap_or(false)
    };
    if event("keydown") {
        if let Some(area) = element.dyn_ref::<web_sys::HtmlTextAreaElement>() {
            let bounds = (area.selection_start().ok().flatten(), area.selection_end().ok().flatten());
            typed(element, &area.value(), bounds, input, |text| area.set_value(text), |at| drop(area.set_selection_range(at, at)));
        } else if let Some(field) = element.dyn_ref::<web_sys::HtmlInputElement>() {
            let bounds = (field.selection_start().ok().flatten(), field.selection_end().ok().flatten());
            typed(element, &field.value(), bounds, input, |text| field.set_value(text), |at| drop(field.set_selection_range(at, at)));
        } else if element.tag_name() == "BUTTON" && matches!(input.key.as_str(), "Enter" | " ") {
            element.click();
        }
    }
    event("keyup");
}

/// Text without a key of its own goes in at the caret of a text box.
pub(crate) fn insert(element: &web_sys::HtmlElement, text: &str) {
    let Some(area) = element.dyn_ref::<web_sys::HtmlTextAreaElement>() else { return };
    let units: Vec<u16> = area.value().encode_utf16().collect();
    let end = area.selection_end().ok().flatten().map_or(units.len(), |end| (end as usize).min(units.len()));
    let start = area.selection_start().ok().flatten().map_or(end, |start| (start as usize).min(end));
    let mut new = units[..start].to_vec();
    new.extend(text.encode_utf16());
    let caret = new.len() as u32;
    new.extend(&units[end..]);
    area.set_value(&String::from_utf16_lossy(&new));
    let _ = area.set_selection_range(caret, caret);
    tell_input(element);
}

fn tell_input(element: &web_sys::HtmlElement) {
    let init = web_sys::EventInit::new();
    init.set_bubbles(true);
    if let Ok(event) = web_sys::Event::new_with_event_init_dict("input", &init) {
        let _ = element.dispatch_event(&event);
    }
}

fn typed(
    element: &web_sys::HtmlElement, value: &str, (start, end): (Option<u32>, Option<u32>), input: &KeyInput,
    write: impl Fn(&str), place: impl Fn(u32),
) {
    let start = start.unwrap_or(0) as usize;
    let end = end.map_or(start, |end| end as usize);
    let text: Vec<u16> = value.encode_utf16().collect();
    let Some((new, caret)) = edited(&text, start, end, input) else { return };
    if let Some(new) = &new {
        write(&String::from_utf16_lossy(new));
    }
    place(caret as u32);
    if new.is_some() {
        tell_input(element);
    }
}

/// What the browser makes of a key in a field: the new text, if it changes, and the caret. A character outside the
/// first 65,536 is two units and stays whole.
fn edited(text: &[u16], start: usize, end: usize, input: &KeyInput) -> Option<(Option<Vec<u16>>, usize)> {
    let before = |at: usize| at - if at > 1 && text[at - 1] & 0xFC00 == 0xDC00 { 2 } else { at.min(1) };
    let after = |at: usize| (at + if text.get(at).is_some_and(|unit| unit & 0xFC00 == 0xD800) { 2 } else { 1 }).min(text.len());
    let replaced = |start: usize, end: usize, with: &str| {
        let mut new = text[..start].to_vec();
        new.extend(with.encode_utf16());
        let caret = new.len();
        new.extend(&text[end..]);
        Some((Some(new), caret))
    };
    if let Some(typed) = input.text() {
        return replaced(start, end, typed);
    }
    if input.ctrl || input.alt || input.meta || input.shift {
        return None;
    }
    match input.key.as_str() {
        "Backspace" | "Delete" if start != end => replaced(start, end, ""),
        "Backspace" => replaced(before(start), start, ""),
        "Delete" => replaced(start, after(start), ""),
        "ArrowLeft" => Some((None, if start == end { before(start) } else { start })),
        "ArrowRight" => Some((None, if start == end { after(end) } else { end })),
        "Home" => Some((None, 0)),
        "End" => Some((None, text.len())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_key_does_what_the_browser_does_for_it() {
        let press = |text: &str, start, end, key: &str| {
            let input = KeyInput { key: key.into(), ctrl: false, alt: false, shift: false, meta: false, alt_graph: false, composing: false };
            let units: Vec<u16> = text.encode_utf16().collect();
            edited(&units, start, end, &input).map(|(text, caret)| (text.map(|text| String::from_utf16(&text).unwrap()), caret))
        };
        let new = |text: &str, caret| Some((Some(text.to_owned()), caret));
        assert_eq!(press("=1", 2, 2, "+"), new("=1+", 3));
        assert_eq!(press("=12", 1, 2, "7"), new("=72", 2));
        assert_eq!(press("=12", 2, 2, "Backspace"), new("=2", 1));
        assert_eq!(press("", 0, 0, "Backspace"), new("", 0));
        assert_eq!(press("a😀", 3, 3, "Backspace"), new("a", 1));
        assert_eq!(press("a😀b", 1, 1, "ArrowRight"), Some((None, 3)));
        assert_eq!(press("=12", 3, 3, "Home"), Some((None, 0)));
        assert_eq!(press("=12", 3, 3, "Tab"), None);
    }
}
