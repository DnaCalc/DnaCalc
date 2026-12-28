//! `Application.SendKeys` and VBA's `SendKeys`: the keys a macro presses for the person. They wait in the runtime, as keys
//! pressed while a macro runs do, and the page that shows the workbook takes them when the macro ends or asks
//! something. They reach only DNA Calc's own page, never another program, and
//! Guarded macros press none.
use super::{HostRuntime, Reply, WorkbookAutomation, geometry};
use calc_object_model::descriptor::Need;
use calc_object_model::{AutoError, AutoValue, Call, Handlers, InvokeKind, ObjectRef};

/// A key by the browser's name for it, and what is held down with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentKey {
    pub key: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

/// What a macro asks the page to do as if the person did it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    Key(SentKey),
    /// The ribbon's command with this Office identifier (`CommandBars.ExecuteMso`).
    Command(String),
}

/// Named keys: Excel's name, and the browser's.
const NAMED: &[(&str, &str)] = &[
    ("BACKSPACE", "Backspace"), ("BS", "Backspace"), ("BKSP", "Backspace"), ("BREAK", "Pause"), ("CAPSLOCK", "CapsLock"),
    ("CLEAR", "Clear"), ("DELETE", "Delete"), ("DEL", "Delete"), ("DOWN", "ArrowDown"), ("END", "End"), ("ENTER", "Enter"),
    ("RETURN", "Enter"), ("ESC", "Escape"), ("ESCAPE", "Escape"), ("HELP", "Help"), ("HOME", "Home"), ("INSERT", "Insert"),
    ("INS", "Insert"), ("LEFT", "ArrowLeft"), ("NUMLOCK", "NumLock"), ("PGDN", "PageDown"), ("PGUP", "PageUp"),
    ("PRTSC", "PrintScreen"), ("RIGHT", "ArrowRight"), ("SCROLLLOCK", "ScrollLock"), ("TAB", "Tab"), ("UP", "ArrowUp"),
];

/// No macro means to press more keys than this.
const MOST: usize = 10_000;

fn named(name: &str) -> Option<String> {
    if let Some((_, key)) = NAMED.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)) {
        return Some((*key).to_owned());
    }
    let number = name.strip_prefix(['F', 'f'])?.parse::<u8>().ok()?;
    (1..=16).contains(&number).then(|| format!("F{number}"))
}

/// The keys that `text` means: `+`, `^` and `%` hold Shift, Ctrl and Alt for the next key or for a group in
/// parentheses, `~` is Enter, and braces hold a key's name or a sign of this list, with how often it is pressed.
pub(super) fn keys(text: &str) -> Option<Vec<SentKey>> {
    let letters: Vec<char> = text.chars().collect();
    let mut pressed = Vec::new();
    let mut held = [false; 3];
    // What the parentheses around hold down.
    let mut groups: Vec<[bool; 3]> = Vec::new();
    let mut at = 0;
    while let Some(&letter) = letters.get(at) {
        at += 1;
        let around = groups.last().copied().unwrap_or_default();
        let (key, times) = match letter {
            '+' | '^' | '%' => {
                held["+^%".find(letter)?] = true;
                continue;
            }
            '(' => {
                groups.push([0, 1, 2].map(|sign| held[sign] || around[sign]));
                held = [false; 3];
                continue;
            }
            ')' => {
                groups.pop()?;
                held = [false; 3];
                continue;
            }
            '~' => ("Enter".to_owned(), 1),
            '}' => return None,
            '{' => {
                // `{}}` is a brace.
                let from = at;
                let end = (from + 1..letters.len()).find(|&end| letters[end] == '}')?;
                at = end + 1;
                let inside: String = letters[from..end].iter().collect();
                let (name, times) = match inside.rsplit_once(' ') {
                    Some((name, times)) if !name.is_empty() => (name.to_owned(), times.trim().parse::<usize>().ok()?),
                    _ => (inside, 1),
                };
                let mut one = name.chars();
                match (one.next(), one.next()) {
                    (Some(sign), None) => (sign.to_string(), times),
                    _ => (named(&name)?, times),
                }
            }
            '\r' => ("Enter".to_owned(), 1),
            '\n' => continue,
            '\t' => ("Tab".to_owned(), 1),
            other => (other.to_string(), 1),
        };
        let [shift, ctrl, alt] = [0, 1, 2].map(|sign| held[sign] || around[sign]);
        held = [false; 3];
        // A letter in capitals is what the key gives with Shift.
        let shift = shift || key.chars().count() == 1 && key.chars().all(char::is_uppercase);
        let key = if shift && key.chars().count() == 1 { key.to_uppercase() } else { key };
        if pressed.len() + times > MOST {
            return None;
        }
        pressed.extend(std::iter::repeat_n(SentKey { key, ctrl, alt, shift }, times));
    }
    (groups.is_empty() && held == [false; 3]).then_some(pressed)
}

impl HostRuntime {
    /// A page shows this runtime's workbooks and presses the keys that macros send.
    pub fn takes_sent_keys(&self) {
        self.app.takes_keys.set(true);
    }

    /// `SendKeys` of a macro.
    pub fn send_keys(&self, text: &str) -> Result<(), AutoError> {
        let keys = keys(text).ok_or_else(|| AutoError::excel(5, "Invalid procedure call or argument"))?;
        if !self.app.takes_keys.get() {
            return Err(AutoError::NotAvailableHere { capability: Need::Keys, route: Some("DNA Calc desktop"), subject: "SendKeys".into() });
        }
        // The lights of the keyboard are the person's.
        let keys = keys.into_iter().filter(|key| !matches!(key.key.as_str(), "NumLock" | "CapsLock" | "ScrollLock"));
        self.app.sent_keys.borrow_mut().extend(keys.map(Sent::Key));
        Ok(())
    }

    /// Asks the page for the ribbon's command with this Office identifier; `false` where no page shows the workbooks.
    pub(super) fn send_command(&self, id: &str) -> bool {
        let shown = self.app.takes_keys.get();
        if shown {
            self.app.sent_keys.borrow_mut().push(Sent::Command(id.to_owned()));
        }
        shown
    }

    /// The keys and commands that macros sent since the last call.
    pub fn take_sent_keys(&self) -> Vec<Sent> {
        std::mem::take(&mut *self.app.sent_keys.borrow_mut())
    }

    /// Whether keys wait for a page.
    pub fn has_sent_keys(&self) -> bool {
        !self.app.sent_keys.borrow().is_empty()
    }
}

impl WorkbookAutomation {
    pub(super) fn register_send_keys(handlers: &mut Handlers<Self>) {
        handlers.on("Application", "SendKeys", InvokeKind::Method, Self::send_keys);
    }

    fn send_keys(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        // The level of the workbook's macros, which the policy of the object model does not know.
        if self.host.runs_guarded() {
            return Err(AutoError::excel(70, "Permission denied"));
        }
        self.with_app_target(target, |_| {
            let keys = call.arg(0).as_text().ok_or_else(geometry::type_mismatch)?;
            self.runtime().send_keys(&keys)?;
            Ok(AutoValue::Empty)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(text: &str) -> Option<String> {
        let sign = |held, sign| if held { sign } else { "" };
        keys(text).map(|keys| keys.iter()
            .map(|key| format!("{}{}{}{}", sign(key.ctrl, "Ctrl+"), sign(key.alt, "Alt+"), sign(key.shift, "Shift+"), key.key))
            .collect::<Vec<_>>().join(" "))
    }

    #[test]
    fn excels_notation_of_keys() {
        for (text, keys) in [
            ("abC", "a b Shift+C"), ("~", "Enter"), ("{ENTER}{esc}", "Enter Escape"), ("^c", "Ctrl+c"), ("%{DOWN}", "Alt+ArrowDown"),
            ("^+{END}", "Ctrl+Shift+End"), ("+(ec)", "Shift+E Shift+C"), ("+ec", "Shift+E c"), ("{LEFT 3}", "ArrowLeft ArrowLeft ArrowLeft"),
            ("{+}{%}{~}{(}", "+ % ~ ("), ("{}}{{}", "} {"), ("{h 2}", "h h"), ("^(a%(b))", "Ctrl+a Ctrl+Alt+b"), ("{F2}", "F2"), ("", ""),
            ("=1{+}2~", "= 1 + 2 Enter"),
        ] {
            assert_eq!(written(text).as_deref(), Some(keys), "{text}");
        }
        for wrong in ["{", "}", "{NONE}", "(a", "a)", "{LEFT x}", "{F40}", "^", "{a 100000}"] {
            assert_eq!(written(wrong), None, "{wrong}");
        }
    }
}
