//! The file dialog a page's macro opens with `GetOpenFilename` or `GetSaveAsFilename` (UI_PLAN U3.04, dc-39cqo).
//!
//! A browser page has no path to give. What the person chooses goes to the host as granted content or a granted
//! name, and the macro finds it in a file system of its own.

use super::prompt::{Asked, frame};
use calc_skin::{FileFilter, FileKind, FilePrompt, GrantedFile, SurfaceAnswer};
use leptos::prelude::*;
use std::cell::RefCell;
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

/// Grants every file, then answers the prompt with what the host granted.
fn give(asked: Asked, busy: RwSignal<bool>, files: Vec<(String, Option<Vec<u8>>)>) {
    if files.is_empty() {
        return;
    }
    busy.set(true);
    asked.error.set(None);
    let wanted = files.len();
    let granted = Rc::new(RefCell::new(Vec::<GrantedFile>::new()));
    for (name, content) in files {
        let granted = granted.clone();
        asked.session.grant_file(asked.id, name.clone(), content, move |reply| match reply {
            Ok(file) => {
                granted.borrow_mut().push(file);
                if granted.borrow().len() == wanted {
                    asked.answer(SurfaceAnswer::Files(granted.take()));
                }
            }
            Err(why) => {
                busy.try_set(false);
                asked.error.try_set(Some(format!("{name}: {}", crate::refusal_text(why))));
            }
        });
    }
}

pub(super) fn view(asked: Asked, prompt: FilePrompt) -> impl IntoView {
    let FilePrompt { kind, filters, filter_index, suggested_name, multi_select, title } = prompt;
    let opens = kind == FileKind::Open;
    let last = filters.len().saturating_sub(1);
    let chosen = RwSignal::new((filter_index.max(1) as usize - 1).min(last));
    let busy = RwSignal::new(false);
    let cancel = move || asked.answer(SurfaceAnswer::Cancelled);
    let filters = StoredValue::new(filters);
    let filter = move || filters.with_value(|filters| filters.get(chosen.get()).cloned());
    let kinds = filters.with_value(|filters| {
        (!filters.is_empty()).then(|| view! {
            <label>"File type "
                <select data-dnacalc="file-prompt-type"
                    on:change=move |event| chosen.set(event_target_value(&event).parse().unwrap_or_default())>
                    {filters.iter().enumerate().map(|(index, filter)| view! {
                        <option value=index.to_string() selected=index == chosen.get_untracked()>{filter.label.clone()}</option>
                    }).collect_view()}
                </select>
            </label>
        })
    });
    let body = if opens {
        let input = NodeRef::<leptos::html::Input>::new();
        view! {
            <p id="dna-prompt-text">
                {if multi_select { "A macro asks for one or more files. It can read only the files you choose." }
                    else { "A macro asks for a file. It can read only the file you choose." }}
            </p>
            {kinds}
            <input type="file" hidden=true multiple=multi_select accept=move || accept(filter().as_ref()) node_ref=input
                data-dnacalc="file-prompt-input"
                on:change=move |event| crate::files::read(asked.session, &event, move |read| match read {
                    Ok(files) => give(asked, busy, files.into_iter().map(|(name, bytes)| (name, Some(bytes))).collect()),
                    Err(why) => { asked.error.try_set(Some(why)); }
                })/>
            <footer>
                <button type="button" autofocus data-default="" data-prompt-button="choose" disabled=move || busy.get()
                    on:click=move |_| if let Some(input) = input.get_untracked() { input.click() }>
                    {if multi_select { "Choose files…" } else { "Choose a file…" }}
                </button>
                <button type="button" data-prompt-button="cancel" on:click=move |_| cancel()>"Cancel"</button>
            </footer>
        }.into_any()
    } else {
        let field = NodeRef::<leptos::html::Input>::new();
        Effect::new(move |_| if let Some(field) = field.get() { field.select() });
        // A macro may suggest a whole path; only its last part is a name here.
        let suggested = suggested_name.as_deref().and_then(|name| name.rsplit(['\\', '/']).next()).unwrap_or_default().to_owned();
        let submit = move |event: leptos::ev::SubmitEvent| {
            event.prevent_default();
            let typed = field.get_untracked().map(|field| field.value()).unwrap_or_default();
            if typed.trim().is_empty() {
                asked.error.set(Some("Type a file name.".into()));
            } else {
                give(asked, busy, vec![(save_name(&typed, untrack(filter).as_ref()), None)]);
            }
        };
        view! {
            <form on:submit=submit>
                <p id="dna-prompt-text">"A macro asks where to save a file. The browser downloads it under this name when the macro writes it."</p>
                <label>"File name "
                    <input type="text" node_ref=field data-prompt-text autofocus value=suggested/>
                </label>
                {kinds}
                <footer>
                    <button type="submit" data-prompt-button="ok" data-default="" disabled=move || busy.get()>"Save"</button>
                    <button type="button" data-prompt-button="cancel" on:click=move |_| cancel()>"Cancel"</button>
                </footer>
            </form>
        }.into_any()
    };
    let title = title.unwrap_or_else(|| if opens { "Open" } else { "Save As" }.into());
    frame(asked, if opens { "open-file" } else { "save-file" }, Some(title), None, cancel, |_| false, body)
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
