//! An add-in's dialog box (`DIALOG.BOX`). The page draws it with DNA Calc's own forms, and the add-in's command waits here
//! until the person closes it, as for a message box ([`super::ask_for_addin`]).

use super::{ASKING, App, HOLDING, wait_pump};
use calc_host::c_api_macros::DialogStep;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

thread_local! {
    /// What the page says about the open dialog box. `None` without one.
    static SAID: RefCell<Option<VecDeque<Value>>> = const { RefCell::new(None) };
}

/// A page that shows nothing in this time does not know the dialog box.
const PATIENCE: Duration = Duration::from_secs(20);

/// Take what the page says about the dialog box. Whether `message` was that.
pub(super) fn takes(message: &str) -> bool {
    let said = match message.strip_prefix("desktop:dialog:") {
        Some(said) => serde_json::from_str(said).unwrap_or_default(),
        // The page has loaded again, without the dialog box.
        None if super::is_skin_handshake(message) => json!({ "failed": "the page has loaded again" }),
        None => return false,
    };
    SAID.with_borrow_mut(|open| open.as_mut().map(|open| open.push_back(said)));
    message.starts_with("desktop:")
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

impl App {
    /// See [`calc_host::c_api_macros::ShowDialog`].
    pub(super) fn show_addin_dialog(self: &Rc<Self>, form: &str, hear: &mut dyn FnMut(&str) -> DialogStep) -> bool {
        if self.window().web.is_none() {
            return false;
        }
        let Some(_open) = Open::new() else { return false };
        let _others = self.asking();
        let began = Instant::now();
        let (mut seen, mut shown) = (0, false);
        let show = |form: &str, seen: u64, new: bool| {
            let mut told: Value = serde_json::from_str(form).unwrap_or_default();
            told["seen"] = json!(seen);
            told["new"] = json!(new);
            self.post(&format!("desktop:dialog:{told}"), None);
        };
        show(form, 0, true);
        let answered = loop {
            // Escape is the page's to tell, as the form decides what it means.
            wait_pump(|| false);
            let Some(said) = SAID.with_borrow_mut(|said| said.as_mut().and_then(VecDeque::pop_front)) else {
                if self.windows_gone() || !shown && began.elapsed() > PATIENCE {
                    break shown;
                }
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            if let Some(why) = said["failed"].as_str() {
                eprintln!("dna-calc-desktop: an add-in's dialog box: {why}");
                break shown;
            }
            shown |= said["shown"] == true;
            seen = said["number"].as_u64().unwrap_or(seen);
            if said["event"].is_null() {
                continue;
            }
            match hear(&said["event"].to_string()) {
                DialogStep::Wait => {}
                DialogStep::Close => break true,
                DialogStep::Show { form, message } => {
                    if let Some(message) = message {
                        use calc_platform_desktop::dialogs::{self, Buttons};
                        dialogs::message(self.window().frame, "DNA Calc", &message, Buttons::Ok, false);
                    }
                    show(&form, seen, false);
                }
            }
        };
        self.post("desktop:dialog:{}", None);
        answered
    }
}
