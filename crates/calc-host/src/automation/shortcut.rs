//! Key specifications accepted by Excel's Application.OnKey.

pub(super) const F12: &str = "{F12}";

/// Use the same spelling for aliases and for each order of the modifiers.
pub(super) fn canonical_key(text: &str) -> Option<String> {
    let mut key = text;
    let mut modifiers = ['^', '+', '%'].map(|modifier| (modifier, false));
    while let Some(first) = key.chars().next() {
        let Some((_, present)) = modifiers.iter_mut().find(|(modifier, _)| *modifier == first) else {
            break;
        };
        if *present {
            return None;
        }
        *present = true;
        key = &key[1..];
    }

    // Excel treats a bare capital letter as the shifted letter key.
    let implicit_shift = matches!(key.as_bytes(), [b'A'..=b'Z']);
    let mut chord: String = modifiers.into_iter()
        .filter_map(|(modifier, present)| (present || modifier == '+' && implicit_shift).then_some(modifier))
        .collect();
    if key == "~" {
        chord.push_str("{RETURN}");
    } else if let Some(name) = key.strip_prefix('{').and_then(|key| key.strip_suffix('}')) {
        if let Some(character) = one_character(name) {
            push_character(&mut chord, character);
        } else {
            let name = name.to_ascii_uppercase();
            let name = match name.as_str() {
                "BS" => "BACKSPACE",
                "DEL" => "DELETE",
                "ESC" => "ESCAPE",
                "INS" => "INSERT",
                other => other,
            };
            const NAMED: &[&str] = &[
                "BACKSPACE", "BREAK", "CAPSLOCK", "CLEAR", "DELETE", "DOWN", "END", "ENTER",
                "ESCAPE", "HELP", "HOME", "INSERT", "LEFT", "NUMLOCK", "PGDN", "PGUP", "RETURN",
                "RIGHT", "SCROLLLOCK", "TAB", "UP", "F1", "F2", "F3", "F4", "F5", "F6",
                "F7", "F8", "F9", "F10", "F11", "F12", "F13", "F14", "F15",
            ];
            if !NAMED.contains(&name) {
                return None;
            }
            chord.push('{');
            chord.push_str(name);
            chord.push('}');
        }
    } else {
        let character = one_character(key)?;
        push_character(&mut chord, character);
    }
    Some(chord)
}

fn one_character(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let first = chars.next()?;
    chars.next().is_none().then_some(first)
}

fn push_character(chord: &mut String, character: char) {
    if matches!(character, '+' | '^' | '%' | '~' | '{' | '}') {
        chord.push('{');
        chord.push(character);
        chord.push('}');
    } else {
        chord.push(character.to_ascii_lowercase());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn addin_compatibility_uppercase_onkey_letters_add_shift() {
        assert_eq!(canonical_key("^J").as_deref(), Some("^+j"));
        assert_eq!(canonical_key("^+J").as_deref(), Some("^+j"));
        assert_eq!(canonical_key("^j").as_deref(), Some("^j"));
        assert_eq!(canonical_key("^{F12}").as_deref(), Some("^{F12}"));
    }
}
