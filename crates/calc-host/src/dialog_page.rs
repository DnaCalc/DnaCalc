//! The dialog box or message box of an add-in in a page, while the add-in's command waits for the person.
//!
//! The Windows, Linux and Mac programs, `dnacalc serve` and the page's own worker all draw it with the same page
//! (`apps/dna-kit/src/addin_dialog.rs`) and differ only in how a message gets there and back: [`DialogPage`]. The
//! messages are JSON after [`DIALOG_MARK`], on the way that the forms of VBA have already. The program sends
//! `{form, focus, seen, new}` to show a form, `{ask: {text, title, buttons}}` for a message box over it, and `{}` to
//! close it. The page answers `{shown: true}`, `{failed}`, `{number, event}` for what the person did in the form, and
//! `{answered}` with the button of the message box.

use crate::c_api_dialog::DialogStep;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::time::Duration;

/// What begins a message about an add-in's dialog box, among those of VBA's forms.
pub const DIALOG_MARK: &str = "dialog:";

/// What [`DialogPage::next`] met.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// The page said this, without [`DIALOG_MARK`].
    Said(String),
    /// The time went by.
    Nothing,
    /// The page has gone.
    Gone,
}

/// The way to the page that shows the box.
pub trait DialogPage {
    /// Send a message, which begins with [`DIALOG_MARK`]. `false`: there is no page.
    fn send(&self, message: String) -> bool;
    /// Forget what the page still says of a box that has gone.
    fn begin(&self) {}
    /// Wait at most this long for the next message.
    fn next(&self, most: Duration) -> Heard;
    /// Show a message box in the program's own way. `None` leaves it to the page.
    fn message(&self, _text: &str, _title: &str, _buttons: i32) -> Option<i32> {
        None
    }
}

/// A page that shows nothing in this time does not know the dialog box.
const PATIENCE: Duration = Duration::from_secs(20);
const TURN: Duration = Duration::from_millis(250);

/// `MsgBox`'s number for one OK button and the sign of a warning.
const WARNING: i32 = 48;

fn tell(page: &dyn DialogPage, told: &Value) -> bool {
    page.send(format!("{DIALOG_MARK}{told}"))
}

/// The next message of the page. `None` when it has gone, or has not shown the box in time.
fn listen(page: &dyn DialogPage, shown: &mut bool) -> Option<Value> {
    let mut waited = Duration::ZERO;
    loop {
        match page.next(TURN) {
            Heard::Said(said) => {
                let said: Value = serde_json::from_str(&said).unwrap_or_default();
                if let Some(why) = said["failed"].as_str() {
                    eprintln!("dnacalc: an add-in's dialog box: {why}");
                    return None;
                }
                *shown |= said["shown"] == true;
                return Some(said);
            }
            Heard::Nothing if *shown => {}
            Heard::Nothing => {
                waited += TURN;
                if waited >= PATIENCE {
                    return None;
                }
            }
            Heard::Gone => return None,
        }
    }
}

/// Show a form and wait until the person closes it: [`crate::c_api_dialog::ShowDialog`].
pub fn show(page: &dyn DialogPage, form: &str, hear: &mut dyn FnMut(&str) -> DialogStep) -> bool {
    let send = |form: &str, seen: u64, new: bool| {
        let mut told: Value = serde_json::from_str(form).unwrap_or_default();
        told["seen"] = json!(seen);
        told["new"] = json!(new);
        tell(page, &told)
    };
    page.begin();
    if !send(form, 0, true) {
        return false;
    }
    let (mut seen, mut shown, mut missed) = (0, false, VecDeque::new());
    let answered = loop {
        let Some(said) = missed.pop_front().or_else(|| listen(page, &mut shown)) else { break shown };
        seen = said["number"].as_u64().unwrap_or(seen);
        if said["event"].is_null() {
            continue;
        }
        match hear(&said["event"].to_string()) {
            DialogStep::Wait => {}
            DialogStep::Close => break true,
            DialogStep::Show { form, message } => {
                if let Some(message) = message
                    && ask_over(page, (&message, "DNA Calc", WARNING), &mut missed).is_none()
                {
                    break shown;
                }
                send(&form, seen, false);
            }
        }
    };
    tell(page, &json!({}));
    answered
}

/// Show a message box and wait for its answer: `buttons` and the answer are `MsgBox`'s.
pub fn ask(page: &dyn DialogPage, text: &str, title: &str, buttons: i32) -> Option<i32> {
    page.begin();
    ask_over(page, (text, title, buttons), &mut VecDeque::new())
}

/// The same over a form. `missed` gets what the person did in that before the message box stood there.
fn ask_over(page: &dyn DialogPage, (text, title, buttons): (&str, &str, i32), missed: &mut VecDeque<Value>) -> Option<i32> {
    if let Some(pressed) = page.message(text, title, buttons) {
        return Some(pressed);
    }
    if !tell(page, &json!({ "ask": { "text": text, "title": title, "buttons": buttons } })) {
        return None;
    }
    let mut shown = false;
    loop {
        let said = listen(page, &mut shown)?;
        if let Some(pressed) = said["answered"].as_i64() {
            return i32::try_from(pressed).ok();
        }
        if !said["event"].is_null() {
            missed.push_back(said);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A page that has everything to say already, and then goes.
    #[derive(Default)]
    struct Page {
        says: RefCell<VecDeque<Heard>>,
        told: RefCell<Vec<String>>,
        own_box: bool,
    }

    impl DialogPage for Page {
        fn send(&self, message: String) -> bool {
            self.told.borrow_mut().push(message);
            true
        }
        fn next(&self, _: Duration) -> Heard {
            self.says.borrow_mut().pop_front().unwrap_or(Heard::Gone)
        }
        fn message(&self, text: &str, _: &str, _: i32) -> Option<i32> {
            self.own_box.then(|| self.told.borrow_mut().push(format!("box {text}")))?;
            Some(1)
        }
    }

    fn page(own_box: bool, says: &[&str]) -> Page {
        let says = says.iter().map(|says| if says.is_empty() { Heard::Nothing } else { Heard::Said((*says).into()) });
        Page { says: RefCell::new(says.collect()), own_box, ..Page::default() }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_wrong_entry_brings_a_message_and_the_form_again() {
        for own_box in [false, true] {
            let mut says = vec![r#"{"shown":true}"#, "", r#"{"number":1,"event":{"event":"accept"}}"#];
            if !own_box {
                says.extend([r#"{"shown":true}"#, r#"{"answered":1}"#]);
            }
            says.push(r#"{"number":2,"event":{"event":"cancel"}}"#);
            let page = page(own_box, &says);
            let mut heard = Vec::new();
            assert!(show(&page, r#"{"form":1}"#, &mut |event| {
                heard.push(event.to_owned());
                match heard.len() {
                    1 => DialogStep::Show { form: r#"{"form":2}"#.into(), message: Some("Wrong.".into()) },
                    _ => DialogStep::Close,
                }
            }));
            assert_eq!(heard, [r#"{"event":"accept"}"#, r#"{"event":"cancel"}"#]);
            let asked = if own_box { "box Wrong." } else { r#"dialog:{"ask":{"buttons":48,"text":"Wrong.","title":"DNA Calc"}}"# };
            let told = [r#"dialog:{"form":1,"new":true,"seen":0}"#, asked, r#"dialog:{"form":2,"new":false,"seen":1}"#, "dialog:{}"];
            assert_eq!(*page.told.borrow(), told);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_page_that_shows_nothing_or_goes_ends_the_wait() {
        let silent = page(false, &[""; 1000]);
        for (page, shown) in [(silent, false), (page(false, &[r#"{"failed":"no"}"#]), false), (page(false, &[r#"{"shown":true}"#]), true)] {
            assert_eq!(show(&page, "{}", &mut |_| panic!("nobody did anything")), shown);
            assert_eq!(page.told.borrow().last().unwrap(), "dialog:{}");
        }
        assert_eq!(ask(&page(false, &[]), "a", "b", 0), None);
    }
}
