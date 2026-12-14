//! Answers for VBA and file dialogs supplied by the workbook host.

use calcvba_oxir::OxTy;
use calcvba_runtime::Variant;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// Presents a prompt and returns one of its VBA button results, or no answer if the page closes.
pub type MsgBoxHandler = dyn Fn(&str, &[i32], Option<i32>) -> Option<i32> + Send + Sync;

/// Presents a prompt and its default. Cancel returns empty text, and a closed page returns `None`.
pub type InputBoxHandler = dyn Fn(&str, &str) -> Option<String> + Send + Sync;

/// Exact prompt or title text and the response the operator supplies for each dialog.
#[derive(Clone, Default)]
pub struct DialogAnswers {
    /// VBA button result by `MsgBox` prompt.
    pub msgbox: BTreeMap<String, i32>,
    /// Choose the displayed default button when a `MsgBox` prompt has no explicit response.
    pub msgbox_default_button: bool,
    /// Ask an interactive host when a `MsgBox` has no scripted response.
    pub msgbox_handler: Option<Arc<MsgBoxHandler>>,
    /// Text response by `InputBox` prompt.
    pub inputbox: BTreeMap<String, String>,
    /// Ask an interactive host when an `InputBox` has no scripted response.
    pub inputbox_handler: Option<Arc<InputBoxHandler>>,
    /// File path (or `None` for Cancel) by `Application.GetOpenFilename` title (`""` when omitted).
    pub file_open: BTreeMap<String, Option<String>>,
    /// File path (or `None` for Cancel) by `Application.GetSaveAsFilename` title (`""` when omitted).
    pub file_save: BTreeMap<String, Option<String>>,
    /// UserForm names the operator explicitly wants closed after activation in a headless run.
    pub userform_close: BTreeSet<String>,
}

/// The response that the command supplied to VBA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogAnswer {
    /// A VBA `MsgBox` button result.
    Button(i32),
    /// A VBA `MsgBox` result chosen by its default-button setting.
    DefaultButton(i32),
    /// Text typed into a VBA `InputBox`.
    Text(String),
    /// A picked path in Windows persona form, or `None` when the dialog was cancelled.
    File(Option<String>),
    /// Close the named UserForm after its activation.
    CloseForm,
}

/// One dialog attempted during the command. A missing answer leaves the call unavailable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogCall {
    /// The VBA runtime member name.
    pub member: &'static str,
    /// The prompt, if it could be read as VBA text.
    pub prompt: Option<String>,
    /// The explicit answer that was used.
    pub answer: Option<DialogAnswer>,
}

scoped_tls_hkt::scoped_thread_local!(static ACTIVE: for<'a> (
    &'a DialogAnswers, &'a RefCell<Vec<DialogCall>>
));

impl DialogAnswers {
    /// Supply answers for this call and return a record of each dialog it reached.
    pub fn capture<T>(&self, call: impl FnOnce() -> T) -> (T, Vec<DialogCall>) {
        let attempts = RefCell::new(Vec::new());
        let result = ACTIVE.set((self, &attempts), call);
        (result, attempts.into_inner())
    }
}

pub(crate) fn msgbox(prompt: &Variant, style: &Variant) -> Result<Option<Variant>, &'static str> {
    let mut unanswered = false;
    let answer = answer("MsgBox", prompt, |answers, prompt| {
        let style = super::runtime::coerce_argument(style.clone(), &OxTy::Long)
            .ok()?
            .as_i32()?;
        // The low nibble selects the buttons. MS-VBAL MsgBox lists the available results.
        let buttons: &[i32] = match style & 0xf {
            0 => &[1],
            1 => &[1, 2],
            2 => &[3, 4, 5],
            3 => &[6, 7, 2],
            4 => &[6, 7],
            5 => &[4, 2],
            _ => &[],
        };
        let index = ((style & 0x300) >> 8) as usize;
        let default_button = buttons.get(index).copied();
        if let Some(&choice) = answers.msgbox.get(prompt) {
            buttons.contains(&choice).then_some(DialogAnswer::Button(choice))
        } else if answers.msgbox_default_button {
            default_button.map(DialogAnswer::DefaultButton)
        } else if let Some(handler) = answers.msgbox_handler.as_ref().filter(|_| !buttons.is_empty()) {
            let choice = handler(prompt, buttons, default_button)
                .filter(|button| buttons.contains(button));
            unanswered = choice.is_none();
            choice.map(DialogAnswer::Button)
        } else {
            None
        }
    });
    if unanswered {
        Err("The browser did not answer the VBA message box")
    } else {
        Ok(answer)
    }
}

pub(crate) fn inputbox(prompt: &Variant, default: &Variant) -> Result<Option<Variant>, &'static str> {
    let mut unanswered = false;
    let reply = answer("InputBox", prompt, |answers, prompt| {
        if let Some(text) = answers.inputbox.get(prompt) {
            return Some(DialogAnswer::Text(text.clone()));
        }
        let handler = answers.inputbox_handler.as_ref()?;
        let default = text_argument(default).unwrap_or_default();
        let text = handler(prompt, inputbox_line(&default, 255));
        unanswered = text.is_none();
        text.map(|text| DialogAnswer::Text(inputbox_line(&text, 254).to_owned()))
    });
    if unanswered {
        Err("The browser did not answer the VBA input box")
    } else {
        Ok(reply)
    }
}

/// VBA's single-line input field and result limit (Microsoft Learn, InputBox function).
fn inputbox_line(text: &str, max_units: usize) -> &str {
    let mut units = 0;
    for (offset, ch) in text.char_indices() {
        units += ch.len_utf16();
        if matches!(ch, '\r' | '\n') || units > max_units {
            return &text[..offset];
        }
    }
    text
}

fn text_argument(value: &Variant) -> Option<String> {
    super::runtime::coerce_argument(value.clone(), &OxTy::Str)
        .ok()
        .and_then(|value| value.as_bstr().map(|text| text.to_string()))
}

pub(crate) fn userform_close(name: &str) -> bool {
    if !ACTIVE.is_set() {
        return false;
    }
    ACTIVE.with(|(answers, attempts)| {
        let close = answers.userform_close.contains(name);
        attempts.borrow_mut().push(DialogCall {
            member: "UserForm.Show",
            prompt: Some(name.to_owned()),
            answer: close.then_some(DialogAnswer::CloseForm),
        });
        close
    })
}

fn answer(
    member: &'static str,
    prompt: &Variant,
    lookup: impl FnOnce(&DialogAnswers, &str) -> Option<DialogAnswer>,
) -> Option<Variant> {
    if !ACTIVE.is_set() {
        return None;
    }
    ACTIVE.with(|(answers, attempts)| {
        let prompt = text_argument(prompt);
        let answer = prompt.as_deref().and_then(|text| lookup(answers, text));
        let result = match &answer {
            Some(DialogAnswer::Button(value) | DialogAnswer::DefaultButton(value)) => {
                Some(Variant::from_i32(*value))
            }
            Some(DialogAnswer::Text(value)) => Some(Variant::from_string(value.as_str())),
            Some(DialogAnswer::File(_) | DialogAnswer::CloseForm) | None => None,
        };
        attempts.borrow_mut().push(DialogCall {
            member,
            prompt,
            answer,
        });
        result
    })
}

/// Answer `Application.GetOpenFilename` from the active headless [`DialogAnswers`], if set.
pub fn file_open(
    title: Option<&str>,
    translate: impl FnOnce(&str) -> Result<String, String>,
) -> Option<Result<Option<String>, String>> {
    file_answer("GetOpenFilename", title, |answers| &answers.file_open, translate)
}

/// Answer `Application.GetSaveAsFilename` from the active headless [`DialogAnswers`], if set.
pub fn file_save(
    title: Option<&str>,
    translate: impl FnOnce(&str) -> Result<String, String>,
) -> Option<Result<Option<String>, String>> {
    file_answer("GetSaveAsFilename", title, |answers| &answers.file_save, translate)
}

fn file_answer(
    member: &'static str,
    title: Option<&str>,
    table: impl FnOnce(&DialogAnswers) -> &BTreeMap<String, Option<String>>,
    translate: impl FnOnce(&str) -> Result<String, String>,
) -> Option<Result<Option<String>, String>> {
    if !ACTIVE.is_set() {
        return None;
    }
    ACTIVE.with(|(answers, attempts)| {
        let map = table(answers);
        let key = title.unwrap_or("");
        let entry = map.get(key).or_else(|| title.and_then(|_| map.get("")));
        let (recorded, result) = match entry {
            Some(None) => (Some(DialogAnswer::File(None)), Some(Ok(None))),
            Some(Some(raw)) => match translate(raw) {
                Ok(mapped) => (
                    Some(DialogAnswer::File(Some(mapped.clone()))),
                    Some(Ok(Some(mapped))),
                ),
                Err(reason) => (None, Some(Err(reason))),
            },
            None => (None, None),
        };
        attempts.borrow_mut().push(DialogCall {
            member,
            prompt: title.map(str::to_owned),
            answer: recorded,
        });
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn file_dialog_answers_record_mapped_path_cancel_and_missing() {
        let mut answers = DialogAnswers::default();
        answers
            .file_open
            .insert("Open".into(), Some("/host/a.txt".into()));
        answers.file_open.insert("Cancel".into(), None);
        answers
            .file_save
            .insert(String::new(), Some("/host/out.txt".into()));

        let ((open, cancel, save, missing), calls) = answers.capture(|| {
            let open = file_open(Some("Open"), |raw| Ok(format!(r"D:\Mapped\{raw}")));
            let cancel = file_open(Some("Cancel"), |_| unreachable!("cancel skips translate"));
            let save = file_save(Some("Any Title"), |raw| Ok(format!(r"D:\Save\{raw}")));
            let missing = file_open(Some("Missing"), |_| unreachable!());
            (open, cancel, save, missing)
        });

        assert_eq!(open, Some(Ok(Some(r"D:\Mapped\/host/a.txt".into()))));
        assert_eq!(cancel, Some(Ok(None)));
        assert_eq!(save, Some(Ok(Some(r"D:\Save\/host/out.txt".into()))));
        assert_eq!(missing, None);
        assert_eq!(calls.len(), 4);
        assert_eq!(
            calls[0].answer,
            Some(DialogAnswer::File(Some(r"D:\Mapped\/host/a.txt".into())))
        );
        assert_eq!(calls[1].answer, Some(DialogAnswer::File(None)));
        assert_eq!(
            calls[2].answer,
            Some(DialogAnswer::File(Some(r"D:\Save\/host/out.txt".into())))
        );
        assert_eq!(calls[3].answer, None);
    }
}
