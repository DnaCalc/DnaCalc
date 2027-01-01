//! What differs in the page on a Mac: Cmd is what Ctrl is on Windows, Option types characters, and the texts of keys are
//! written with the Mac's signs. The workbook's own behaviour is the same everywhere (docs/design/MACOS_POLICY.md).
use crate::KeyInput;
use dna_skin_runtime::commands::Chord;

/// Whether the page shows on a Mac.
pub fn on_mac() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        thread_local! {
            static MAC: bool = web_sys::window()
                .and_then(|window| window.navigator().platform().ok())
                .is_some_and(|platform| platform.starts_with("Mac"));
        }
        MAC.with(|mac| *mac)
    }
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// A Mac's key press as the commands know it. Option alone, and a character that Option typed, count as AltGr does on
/// Windows: text and no command, so the key tips stay off. Option with a named key (Enter, an arrow, F8) or beside Cmd
/// stays Alt.
pub(crate) fn keys(mut input: KeyInput) -> KeyInput {
    input.ctrl |= input.meta;
    input.meta = false;
    let mut letters = input.key.chars();
    let typed = matches!((letters.next(), letters.next()), (Some(letter), None) if !letter.is_ascii_alphanumeric());
    if input.alt && !input.ctrl && (typed || input.key == "Alt") {
        input.alt_graph = true;
    }
    input
}

/// Home and End do nothing in a text box on a Mac. In Excel's text boxes they go to the start and the end of the line. The
/// parts of the page get the key first, because in a formula it can also choose a cell.
pub fn home_and_end_in_text() {
    if on_mac() {
        crate::command_bar::hear_keys_first(home_and_end);
    }
}

fn home_and_end(event: web_sys::KeyboardEvent) {
    use leptos::wasm_bindgen::JsCast;
    let key = event.key();
    let end = key == "End";
    if !event.is_trusted() || !end && key != "Home" || event.ctrl_key() || event.alt_key() || event.meta_key() {
        return;
    }
    let Some(target) = event.target() else { return };
    let area = target.dyn_ref::<web_sys::HtmlTextAreaElement>();
    let field = target.dyn_ref::<web_sys::HtmlInputElement>();
    // A box for a number or a date has no places between its characters.
    let bounds = || match (area, field) {
        (Some(area), _) => Some((area.value(), area.selection_start().ok()??, area.selection_end().ok()??, area.selection_direction().ok()?)),
        (_, Some(field)) => Some((field.value(), field.selection_start().ok()??, field.selection_end().ok()??, field.selection_direction().ok()?)),
        _ => None,
    };
    if bounds().is_none() {
        return;
    }
    event.stop_immediate_propagation();
    event.prevent_default();
    let init = web_sys::KeyboardEventInit::new();
    init.set_key(&key);
    init.set_code(&event.code());
    init.set_shift_key(event.shift_key());
    init.set_repeat(event.repeat());
    init.set_bubbles(true);
    init.set_cancelable(true);
    let free = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init)
        .is_ok_and(|event| target.dispatch_event(&event) == Ok(true));
    let Some((text, start, stop, direction)) = bounds().filter(|_| free) else { return };
    let (start, stop, direction) = line_end(&text, (start, stop), direction.as_deref() == Some("backward"), end, event.shift_key());
    let _ = match (area, field) {
        (Some(area), _) => area.set_selection_range_with_direction(start, stop, direction),
        (_, Some(field)) => field.set_selection_range_with_direction(start, stop, direction),
        _ => Ok(()),
    };
}

/// The selection after Home or End, by itself or with Shift.
fn line_end(text: &str, (start, stop): (u32, u32), backward: bool, end: bool, shift: bool) -> (u32, u32, &'static str) {
    let (anchor, caret) = if backward { (stop, start) } else { (start, stop) };
    let units: Vec<u16> = text.encode_utf16().collect();
    let at = (caret as usize).min(units.len());
    let line = u16::from(b'\n');
    let to = if end {
        units[at..].iter().position(|&unit| unit == line).map_or(units.len(), |more| at + more)
    } else {
        units[..at].iter().rposition(|&unit| unit == line).map_or(0, |before| before + 1)
    } as u32;
    let anchor = if shift { anchor } else { to };
    (anchor.min(to), anchor.max(to), if to < anchor { "backward" } else { "forward" })
}

/// Whether the key is held that adds to a selection and copies what is dragged: Ctrl, or Cmd on a Mac.
pub fn control_held(event: &web_sys::MouseEvent) -> bool {
    event.ctrl_key() || on_mac() && event.meta_key()
}

/// Safari and the Mac window give a button that is clicked no focus, so what the focus leaves is told that it went nowhere:
/// it closes or saves as for a click elsewhere, and what moves then takes the button from under the pointer. This gives the
/// button the focus as every other browser does. It belongs on the `mousedown` of the part that watches its own focus.
pub fn pressed_button_takes_focus(event: web_sys::MouseEvent) {
    use leptos::wasm_bindgen::JsCast;
    if !on_mac() || event.default_prevented() || event.button() != 0 {
        return;
    }
    let button = event.target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|target| target.closest("button").ok().flatten())
        .and_then(|button| button.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(button) = button {
        let _ = button.focus();
        // The browser's own answer to the press would take the focus away again.
        event.prevent_default();
    }
}

/// Safari and the Mac window scroll the sheet by themselves while a press on a cell is held outside the cells, beside the
/// sheet's own scrolling and also over another sheet's tab. That comes with the browser's own answer to the press, so the
/// sheet takes the focus here and the browser is left out. A text box in the sheet keeps its press.
pub fn press_does_not_scroll(event: web_sys::MouseEvent) {
    use leptos::wasm_bindgen::JsCast;
    if !on_mac() || event.default_prevented() || event.button() != 0 {
        return;
    }
    let Some(target) = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok()) else { return };
    let within = |selector: &str| target.closest(selector).ok().flatten();
    if within("td[data-cell]").is_none() || within("textarea, input, select, button, a").is_some() {
        return;
    }
    if let Some(sheet) = within("[data-dnacalc=grid]").and_then(|sheet| sheet.dyn_into::<web_sys::HtmlElement>().ok()) {
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = sheet.focus_with_options(&options);
        event.prevent_default();
    }
}

/// A command's keys as the page shows them.
pub fn shown(chord: &Chord) -> String {
    if on_mac() { signs(chord) } else { chord.to_string() }
}

/// The keys in the Mac's signs and order. Cmd with Space, Tab or a digit row's screenshot keys belongs to the system, so
/// Space and Tab are shown with Control, which works too.
fn signs(chord: &Chord) -> String {
    let control = matches!(chord.key.as_str(), "Space" | "Tab");
    let mut text = String::new();
    for (held, sign) in [
        (chord.ctrl && control, '\u{2303}'),
        (chord.alt, '\u{2325}'),
        (chord.shift, '\u{21e7}'),
        (chord.meta || chord.ctrl && !control, '\u{2318}'),
    ] {
        if held {
            text.push(sign);
        }
    }
    text.push_str(match chord.key.as_str() {
        "ArrowUp" => "\u{2191}",
        "ArrowDown" => "\u{2193}",
        "ArrowLeft" => "\u{2190}",
        "ArrowRight" => "\u{2192}",
        "Enter" => "\u{21a9}",
        "Backspace" => "\u{232b}",
        "Delete" => "\u{2326}",
        "Escape" => "\u{238b}",
        other => other,
    });
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: &str, held: &str) -> KeyInput {
        keys(KeyInput {
            key: key.into(), ctrl: held.contains('c'), alt: held.contains('a'), shift: held.contains('s'), meta: held.contains('m'),
            alt_graph: false, composing: false,
        })
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cmd_is_ctrl_and_option_types() {
        assert_eq!(press("b", "m").chord(), Chord::parse("Ctrl+b").unwrap());
        assert_eq!(press("b", "c").chord(), Chord::parse("Ctrl+b").unwrap());
        assert_eq!(press("@", "a").text(), Some("@"));
        assert_eq!(press("\u{df}", "a").text(), Some("\u{df}"));
        assert!(press("Alt", "a").alt_graph);
        assert_eq!(press("Enter", "a").chord(), Chord::parse("Alt+Enter").unwrap());
        assert!(!press("Enter", "a").alt_graph);
        assert!(!press("\u{221e}", "am").alt_graph);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn keys_are_shown_in_the_macs_signs() {
        let signs = |text: &str| signs(&Chord::parse(text).unwrap());
        assert_eq!(signs("Ctrl+b"), "\u{2318}B");
        assert_eq!(signs("Ctrl+Shift+ArrowUp"), "\u{21e7}\u{2318}\u{2191}");
        assert_eq!(signs("Ctrl+Space"), "\u{2303}Space");
        assert_eq!(signs("F12"), "F12");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn home_and_end_stay_in_their_line() {
        let text = "ab\ncd😀\ne";
        assert_eq!(line_end(text, (5, 5), false, false, false), (3, 3, "forward"));
        assert_eq!(line_end(text, (3, 3), false, true, false), (7, 7, "forward"));
        assert_eq!(line_end(text, (9, 9), false, true, false), (9, 9, "forward"));
        assert_eq!(line_end(text, (1, 2), false, false, true), (0, 1, "backward"));
        // With Shift the end that moves is the one that moved before.
        assert_eq!(line_end(text, (4, 5), true, true, true), (5, 7, "forward"));
        assert_eq!(line_end("", (0, 0), false, false, true), (0, 0, "forward"));
    }
}
