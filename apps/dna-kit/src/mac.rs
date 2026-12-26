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

/// Whether the key is held that adds to a selection and copies what is dragged: Ctrl, or Cmd on a Mac.
pub fn control_held(event: &web_sys::MouseEvent) -> bool {
    event.ctrl_key() || on_mac() && event.meta_key()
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
}
