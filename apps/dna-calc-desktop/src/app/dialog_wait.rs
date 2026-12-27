//! An add-in's dialog box (`DIALOG.BOX`). The page draws it with DNA Calc's own forms, and the add-in's command waits here
//! until the person closes it, as for a message box ([`super::ask_for_addin`]).

use super::{ASKING, App, FORM_MARK, HOLDING, wait_pump};
use calc_host::c_api_macros::DialogStep;
use calc_host::dialog_page::{self, DIALOG_MARK, DialogPage, Heard};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

thread_local! {
    /// What the page says about the open dialog box. `None` without one.
    static SAID: RefCell<Option<VecDeque<String>>> = const { RefCell::new(None) };
}

/// Take what the page says about the dialog box. Whether `message` was that.
pub(super) fn takes(message: &str) -> bool {
    let said = match message.strip_prefix(FORM_MARK).and_then(|message| message.strip_prefix(DIALOG_MARK)) {
        Some(said) => said,
        // The page has loaded again, without the dialog box.
        None if super::is_skin_handshake(message) => r#"{"failed":"the page has loaded again"}"#,
        None => return false,
    };
    SAID.with_borrow_mut(|open| open.as_mut().map(|open| open.push_back(said.to_owned())));
    message.starts_with(FORM_MARK)
}

/// Everything that stays as it was before the dialog box.
struct Open(bool, bool);

impl Open {
    fn new() -> Option<Self> {
        SAID.with_borrow_mut(|open| open.is_none().then(|| *open = Some(VecDeque::new())))?;
        Some(Self(HOLDING.replace(true), ASKING.replace(true)))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        HOLDING.set(self.0);
        ASKING.set(self.1);
        SAID.set(None);
        // The Escape that closed it was meant for the dialog box, and not for the command.
        super::ESCAPED.set(false);
    }
}

impl DialogPage for App {
    fn send(&self, message: String) -> bool {
        self.post(&format!("{FORM_MARK}{message}"), None);
        true
    }

    fn next(&self, most: Duration) -> Heard {
        let began = Instant::now();
        loop {
            // Escape is the page's to tell, as the form decides what it means.
            wait_pump(|| false);
            if let Some(said) = SAID.with_borrow_mut(|said| said.as_mut().and_then(VecDeque::pop_front)) {
                return Heard::Said(said);
            }
            if self.windows_gone() {
                return Heard::Gone;
            }
            if began.elapsed() > most {
                return Heard::Nothing;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn message(&self, text: &str, title: &str, buttons: i32) -> Option<i32> {
        super::ask_for_addin(self.window().frame, text, title, buttons)
    }
}

impl App {
    /// See [`calc_host::c_api_macros::ShowDialog`].
    pub(super) fn show_addin_dialog(self: &Rc<Self>, form: &str, hear: &mut dyn FnMut(&str) -> DialogStep) -> bool {
        if self.window().web.is_none() {
            return false;
        }
        let Some(_open) = Open::new() else { return false };
        let _others = self.asking();
        dialog_page::show(self.as_ref(), form, hear)
    }
}
