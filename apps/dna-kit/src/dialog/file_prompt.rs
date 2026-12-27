//! The file dialog a page's macro opens with `GetOpenFilename`, `GetSaveAsFilename` or a `FileDialog` (UI_PLAN U3.04, dc-39cqo).
//!
//! A browser page has no path to give. What the person chooses goes to the host as granted content or a granted
//! name, and the macro finds it in a file system of its own.

use super::prompt::{Asked, CANCEL, Drawn, asks, choice, frame};
use super::question::{Button, Field, Question, marks};
use calc_skin::{FileFilter, FileKind, FilePrompt, GrantedFile, SurfaceAnswer};
use dna_forms::{Event, Handle, Value};
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The `accept` list of a file input for a filter's patterns. Empty when it takes every file.
fn accept(filter: Option<&FileFilter>) -> String {
    let endings: Option<Vec<&str>> = filter.map(|filter| {
        filter.patterns.iter().map_while(|pattern| pattern.trim().strip_prefix('*').filter(|rest| ending(rest))).collect()
    });
    match (endings, filter) {
        // One pattern the browser cannot express, such as `report*.txt`, would hide files the macro takes.
        (Some(endings), Some(filter)) if endings.len() == filter.patterns.len() => endings.join(","),
        _ => String::new(),
    }
}

/// Whether `text` is a plain extension with its dot.
fn ending(text: &str) -> bool {
    text.strip_prefix('.').is_some_and(|rest| !rest.is_empty() && !rest.contains(['*', '?']))
}

/// The name a macro gets: what was typed, with the chosen filter's extension when it has none.
fn save_name(typed: &str, filter: Option<&FileFilter>) -> String {
    let typed = typed.trim();
    if typed.contains('.') {
        return typed.into();
    }
    let extension = filter.and_then(|filter| filter.patterns.first()).and_then(|first| first.trim().strip_prefix('*'));
    format!("{typed}{}", extension.filter(|rest| ending(rest)).unwrap_or_default())
}

/// Grants every file, then answers the prompt with what the host granted. A file of a `folder` whose name the host refuses
/// is left out.
fn give(asked: Asked, busy: RwSignal<bool>, folder: bool, files: Vec<(String, Option<Vec<u8>>)>) {
    if files.is_empty() {
        return;
    }
    busy.set(true);
    asked.error.set(None);
    let left = Rc::new(Cell::new(files.len()));
    let granted = Rc::new(RefCell::new(Vec::<GrantedFile>::new()));
    for (name, content) in files {
        let (granted, left) = (granted.clone(), left.clone());
        asked.session.grant_file(asked.id, name.clone(), content, move |reply| {
            let refused = match reply {
                Ok(file) => {
                    granted.borrow_mut().push(file);
                    None
                }
                Err(why) => Some(why),
            };
            left.set(left.get() - 1);
            let done = left.get() == 0 && !granted.borrow().is_empty();
            match refused {
                Some(why) if !folder || left.get() == 0 && !done => {
                    busy.try_set(false);
                    asked.error.try_set(Some(format!("{name}: {}", crate::refusal_text(why))));
                }
                _ if done && (folder || busy.try_get_untracked() == Some(true)) => asked.answer(SurfaceAnswer::Files(granted.take())),
                _ => {}
            }
        });
    }
}

pub(super) fn view(asked: Asked, prompt: FilePrompt) -> impl IntoView {
    let FilePrompt { kind, filters, filter_index, suggested_name, multi_select, title } = prompt;
    let opens = kind != FileKind::SaveAs;
    let folder = kind == FileKind::Folder;
    let last = filters.len().saturating_sub(1);
    let chosen = RwSignal::new((filter_index.max(1) as usize - 1).min(last));
    let busy = RwSignal::new(false);
    let filters = StoredValue::new(filters);
    let filter = move || filters.with_value(|filters| filters.get(chosen.get()).cloned());
    // A macro may suggest a whole path; only its last part is a name here.
    let suggested = suggested_name.as_deref().and_then(|name| name.rsplit(['\\', '/']).next()).unwrap_or_default().to_owned();
    let name = RwSignal::new(suggested);
    let title = title.unwrap_or_else(|| if folder { "Browse" } else if opens { "Open" } else { "Save As" }.into());
    let question = Signal::derive(move || {
        let rows: Vec<String> = filters.with_value(|filters| filters.iter().map(|filter| filter.label.clone()).collect());
        let kinds = (!rows.is_empty() && !folder).then(|| Field {
            label: "File type",
            value: Value::Rows(vec![chosen.get()]),
            rows,
            marks: marks([("data-dnacalc", "file-prompt-type")]),
        });
        let (text, go) = match (opens, multi_select) {
            _ if folder => ("A macro asks for a folder. It can read only the files in the folder you choose.", choice("choose", "Choose a folder…")),
            (true, true) => ("A macro asks for one or more files. It can read only the files you choose.", choice("choose", "Choose files…")),
            (true, false) => ("A macro asks for a file. It can read only the file you choose.", choice("choose", "Choose a file…")),
            (false, _) => ("A macro asks where to save a file. The browser downloads it under this name when the macro writes it.", choice("ok", "Save")),
        };
        Question {
            title: title.clone(),
            texts: vec![asks(text)],
            entry: (!opens).then(|| Field {
                label: "File name",
                value: Value::Text(name.get()),
                marks: marks([("data-prompt-text", "")]),
                ..Field::default()
            }),
            kinds,
            buttons: vec![Button { off: busy.get(), ..go }, choice(CANCEL, "Cancel")],
            ..Question::default()
        }
    });
    let cancel = move || asked.answer(SurfaceAnswer::Cancelled);
    let input = NodeRef::<leptos::html::Input>::new();
    let on_event = move |event| match event {
        Event::Changed { value: Value::Text(text), .. } => name.set(text),
        Event::Changed { value: Value::Rows(rows), .. } => {
            if let Some(row) = rows.first() {
                chosen.set(*row);
            }
        }
        Event::Pressed { id } if id == CANCEL => cancel(),
        Event::Pressed { .. } if opens => {
            if let Some(input) = input.get_untracked() {
                input.click();
            }
        }
        Event::Pressed { .. } => {
            let typed = name.get_untracked();
            if typed.trim().is_empty() {
                asked.error.set(Some("Type a file name.".into()));
            } else {
                give(asked, busy, false, vec![(save_name(&typed, untrack(filter).as_ref()), None)]);
            }
        }
        _ => {}
    };
    let kind = if folder { "open-folder" } else if opens { "open-file" } else { "save-file" };
    let drawn = Drawn { kind, position: None, question, handle: Handle::default(), on_event, key: |_: &crate::pane_form::KeyInput| false };
    view! {
        {frame(asked, drawn, cancel)}
        {opens.then(|| view! {
            <input type="file" hidden=true multiple=multi_select prop:webkitdirectory=folder accept=move || accept(filter().as_ref()) node_ref=input
                data-dnacalc="file-prompt-input"
                on:change=move |event| crate::files::read(asked.session, &event, move |read| match read {
                    Ok(files) => give(asked, busy, folder, files.into_iter().map(|(name, bytes)| (name, Some(bytes))).collect()),
                    Err(why) => { asked.error.try_set(Some(why)); }
                })/>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(patterns: &[&str]) -> FileFilter {
        FileFilter { label: "Files".into(), patterns: patterns.iter().map(|&pattern| pattern.into()).collect() }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_filter_narrows_the_chooser_only_where_a_browser_can_say_the_same() {
        assert_eq!(accept(Some(&filter(&["*.txt", " *.csv"]))), ".txt,.csv");
        for every in [&["*.*"][..], &["*.txt", "*.*"], &["report*.txt"], &["*"], &["*.xl?"]] {
            assert_eq!(accept(Some(&filter(every))), "", "{every:?}");
        }
        assert_eq!(accept(None), "");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_name_without_an_extension_gets_the_filters() {
        let text = filter(&["*.txt", "*.csv"]);
        assert_eq!(save_name(" report ", Some(&text)), "report.txt");
        assert_eq!(save_name("report.dat", Some(&text)), "report.dat");
        assert_eq!(save_name("report", Some(&filter(&["*.*"]))), "report");
        assert_eq!(save_name("report", None), "report");
    }
}
