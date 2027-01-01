//! What stands over the sheet and takes the keys: the command palette, a short list, one line to fill in, or the help.
//! They stand in for the few dialogs that ask for one thing.

use crate::entry::{byte_of, units};
use crate::window::Window;
use calc_skin::editor::replace_text;
use dna_skin_runtime::commands::{Args, CommandId, CommandSpec, Invocation, KeyInput};
use dna_skin_runtime::edits::PAPERS;
use serde_json::Value;
use std::rc::Rc;

type Then<T> = Rc<dyn Fn(&Window, T) -> Result<(), String>>;

#[derive(Clone)]
pub(crate) enum Ask {
    /// The commands that can run now, narrowed by what is typed.
    Palette { text: String, selected: usize },
    /// One of a few choices. The first letter of one picks it, except in a list of values (`typed` is what was typed of
    /// one): there the letters lead to the first that begins with them, and Enter takes it.
    Choice { title: String, choices: Vec<String>, selected: usize, typed: Option<String>, then: Then<usize> },
    /// One line of text.
    Line { title: String, text: String, caret: usize, secret: bool, then: Then<String> },
    Help { from: usize },
}

/// One command in the palette.
pub(crate) struct Found {
    pub id: CommandId,
    pub label: String,
    pub keys: String,
}

/// The value that a command needs: one of a list, or a text when the list is empty. `None` for a command that needs
/// none, or one that a person can't give on one line.
fn value_of(spec: &CommandSpec) -> Option<Vec<(String, Value)>> {
    if spec.id.as_str() == "classic.paper-size" {
        return Some(PAPERS.iter().map(|(code, name)| ((*name).to_owned(), Value::from(*code))).collect());
    }
    let Args::Schema(schema) = &spec.about.args else { return None };
    if let Some(choices) = schema["enum"].as_array() {
        return choices.iter().map(|choice| Some((choice.as_str()?.to_owned(), choice.clone()))).collect();
    }
    let text = |kind: &Value| kind == "string";
    (text(&schema["type"]) || schema["type"].as_array().is_some_and(|kinds| kinds.iter().any(text))).then(Vec::new)
}

/// What is typed of a value with `key` after it, and the first of `choices` that begins with that. `None` when none does.
fn led_to(choices: &[String], typed: &str, key: &str) -> Option<(String, usize)> {
    let typed = format!("{typed}{key}");
    let begins = typed.to_lowercase();
    let at = choices.iter().position(|choice| choice.to_lowercase().starts_with(&begins)).filter(|_| !begins.is_empty())?;
    Some((typed, at))
}

impl Window {
    /// Asks for the value of a command, and then runs it. `false` when it can't be asked for.
    pub(crate) fn ask_value(&self, id: &CommandId) -> bool {
        let Some((label, choices)) = self.commands(|commands, _| {
            let spec = commands.spec(id)?;
            Some((spec.label.to_string(), value_of(spec)?))
        }) else { return false };
        let run = { let id = id.clone(); move |window: &Self, args: Value| {
            window.invoke(&Invocation { args, ..Invocation::of(id.clone()) });
            Ok(())
        } };
        if choices.is_empty() {
            let title = match id.as_str() {
                "grid.font-color" | "grid.fill-color" | "classic.set-tab-color" => format!("{label}: #RRGGBB, or automatic"),
                _ => label,
            };
            self.ask_line(&title, String::new(), move |window, text| run(window, Value::from(text)));
        } else {
            let names: Vec<String> = choices.iter().map(|(name, _)| name.clone()).collect();
            self.ask_choice(&label, &names.iter().map(String::as_str).collect::<Vec<_>>(), 0, move |window, chosen| run(window, choices[chosen].1.clone()));
        }
        true
    }

    pub(crate) fn open(&self, ask: Ask) {
        self.view(|view| view.ask = Some(ask));
    }

    pub(crate) fn ask_line(&self, title: &str, text: String, then: impl Fn(&Self, String) -> Result<(), String> + 'static) {
        let caret = units(&text);
        self.open(Ask::Line { title: title.into(), text, caret, secret: false, then: Rc::new(then) });
    }

    pub(crate) fn ask_choice(&self, title: &str, choices: &[&str], selected: usize, then: impl Fn(&Self, usize) -> Result<(), String> + 'static) {
        let choices = choices.iter().map(|choice| (*choice).to_owned()).collect();
        self.open(Ask::Choice { title: title.into(), choices, selected, typed: None, then: Rc::new(then) });
    }

    /// Asks for one of a list of values. `typed` is the letter that opened the list.
    pub(crate) fn ask_item(&self, title: &str, choices: &[&str], selected: usize, typed: Option<String>, then: impl Fn(&Self, usize) -> Result<(), String> + 'static) {
        let choices: Vec<String> = choices.iter().map(|choice| (*choice).to_owned()).collect();
        let (typed, selected) = typed.and_then(|typed| led_to(&choices, "", &typed)).unwrap_or((String::new(), selected));
        self.open(Ask::Choice { title: title.into(), choices, selected, typed: Some(typed), then: Rc::new(then) });
    }

    /// The commands the palette offers for `text`: the ones this window can do and that need nothing more than a value
    /// that it can ask for.
    pub(crate) fn found(&self, text: &str) -> Vec<Found> {
        let context = self.context();
        self.commands(|commands, keymap| {
            commands.search(text, &context).into_iter()
                .filter(|spec| !commands.is_declared(&spec.id) && (spec.about.args.check(&Value::Null).is_ok() || value_of(spec).is_some()))
                .filter(|spec| spec.id.as_str() != crate::commands::PALETTE)
                .map(|spec| Found {
                    id: spec.id.clone(),
                    label: spec.label.to_string(),
                    keys: keymap.chords_for(&spec.id, &context).first().map(|chord| crate::keys::shown(&chord.to_string())).unwrap_or_default(),
                })
                .collect()
        })
    }

    /// The commands with these words that exist, but that this window can't do or not now.
    pub(crate) fn unavailable(&self, text: &str) -> Vec<String> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        self.commands(|commands, _| {
            commands.iter()
                .filter(|spec| { let label = spec.label.to_lowercase(); !words.is_empty() && words.iter().all(|word| label.contains(word)) })
                .map(|spec| format!("{}: {}", spec.label, if commands.is_declared(&spec.id) { "not in the terminal yet" } else { "not possible now" }))
                .collect()
        })
    }

    /// A key while something is open.
    pub(crate) fn answer_key(&self, ask: Ask, input: &KeyInput) {
        if input.key == "Escape" {
            return self.view(|view| view.ask = None);
        }
        let plain = !input.ctrl && !input.alt && !input.meta;
        match ask {
            Ask::Help { from } => {
                let from = match input.key.as_str() {
                    "ArrowDown" => from + 1,
                    "ArrowUp" => from.saturating_sub(1),
                    "PageDown" | " " => from + 10,
                    "PageUp" => from.saturating_sub(10),
                    _ => return self.view(|view| view.ask = None),
                };
                self.open(Ask::Help { from: from.min(crate::draw::help_lines(self).len().saturating_sub(5)) });
            }
            Ask::Choice { title, choices, selected, typed: Some(typed), then } => {
                let count = choices.len();
                let (typed, selected) = match input.key.as_str() {
                    "ArrowDown" | "Tab" => (String::new(), (selected + 1) % count),
                    "ArrowUp" => (String::new(), (selected + count - 1) % count),
                    "Home" => (String::new(), 0),
                    "End" => (String::new(), count - 1),
                    "PageDown" => (String::new(), (selected + 10).min(count - 1)),
                    "PageUp" => (String::new(), selected.saturating_sub(10)),
                    "Enter" => return self.answered(|window| then(window, selected)),
                    "Backspace" => (String::new(), selected),
                    // A letter that leads nowhere changes nothing.
                    _ => input.text().and_then(|key| led_to(&choices, &typed, key)).unwrap_or((typed, selected)),
                };
                self.open(Ask::Choice { title, choices, selected, typed: Some(typed), then });
            }
            Ask::Choice { title, choices, selected, typed: None, then } => {
                let count = choices.len();
                let selected = match input.key.as_str() {
                    "ArrowDown" | "Tab" => (selected + 1) % count,
                    "ArrowUp" => (selected + count - 1) % count,
                    "Enter" => return self.answered(|window| then(window, selected)),
                    key if plain => {
                        // The first letter of a choice picks it.
                        let begins = |choice: &String| choice.to_lowercase().starts_with(&key.to_lowercase());
                        match choices.iter().position(begins).filter(|_| key.chars().count() == 1) {
                            Some(chosen) => return self.answered(|window| then(window, chosen)),
                            None => selected,
                        }
                    }
                    _ => selected,
                };
                self.open(Ask::Choice { title, choices, selected, typed: None, then });
            }
            Ask::Palette { mut text, selected } => {
                let found = self.found(&text);
                let last = found.len().saturating_sub(1);
                let selected = match input.key.as_str() {
                    "ArrowDown" => (selected + 1).min(last),
                    "ArrowUp" => selected.saturating_sub(1),
                    "PageDown" => (selected + 10).min(last),
                    "PageUp" => selected.saturating_sub(10),
                    "Enter" => {
                        self.view(|view| view.ask = None);
                        if let Some(chosen) = found.get(selected) {
                            self.invoke(&Invocation::of(chosen.id.clone()));
                        }
                        return;
                    }
                    "Backspace" => {
                        text.pop();
                        0
                    }
                    _ => {
                        let Some(typed) = input.text() else { return };
                        text.push_str(typed);
                        0
                    }
                };
                self.open(Ask::Palette { text, selected });
            }
            Ask::Line { title, text, caret, secret, then } => {
                let back = || units(&text[..byte_of(&text, caret)].chars().rev().skip(1).collect::<String>());
                let on = || caret + text[byte_of(&text, caret)..].chars().next().map_or(0, char::len_utf16);
                let (text, caret) = match input.key.as_str() {
                    "Enter" => return self.answered(|window| then(window, text)),
                    "ArrowLeft" => { let to = back(); (text, to) }
                    "ArrowRight" => { let to = on(); (text, to) }
                    "Home" => (text, 0),
                    "End" => { let end = units(&text); (text, end) }
                    "Backspace" => replace_text(&text, back(), caret, ""),
                    "Delete" => replace_text(&text, caret, on(), ""),
                    _ => match input.text() {
                        Some(typed) => replace_text(&text, caret, caret, typed),
                        None => (text, caret),
                    },
                };
                self.open(Ask::Line { title, text, caret, secret, then });
            }
        }
    }

    fn answered(&self, then: impl FnOnce(&Self) -> Result<(), String>) {
        self.view(|view| view.ask = None);
        if let Err(reason) = then(self) {
            self.say(reason);
        }
    }

    /// Text that the terminal pasted while a line is open.
    pub(crate) fn paste_into_ask(&self, pasted: &str) {
        let line = pasted.lines().next().unwrap_or_default();
        self.view(|view| match &mut view.ask {
            Some(Ask::Line { text, caret, .. }) => (*text, *caret) = replace_text(text, *caret, *caret, line),
            Some(Ask::Palette { text, selected }) => {
                text.push_str(line);
                *selected = 0;
            }
            _ => {}
        });
    }
}
