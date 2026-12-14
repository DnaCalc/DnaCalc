//! The Formula Explorer's file and test-suite instruments.

use calc_skin::{
    FormulaAnswer, FormulaOperation, FormulaPort, FormulaQuery, NativeWorkbookAnswer,
    NativeWorkbookOperation, ProviderRequirement, TestCase, TestOutcome, TestSuite, TestVerdict,
    Trial,
};
use dna_formula_ui::web::{download_bytes, read_chosen};
use leptos::prelude::*;
use std::rc::Rc;

pub(crate) type Port = StoredValue<Rc<dyn FormulaPort>, LocalStorage>;

const MAX_WORKBOOK_BYTES: usize = 20 * 1024 * 1024;
const MAX_SUITE_BYTES: usize = 1024 * 1024;

#[component]
pub(crate) fn Files(
    port: Port,
    draft: Callback<(), Trial>,
    open: Callback<Trial>,
    catalogue: RwSignal<calc_skin::ProviderCatalog>,
    module_changed: RwSignal<bool>,
) -> impl IntoView {
    let message = RwSignal::new(String::new());
    let authored = move || authored_trial(draft.run(()));
    let saved = RwSignal::new(authored());
    let replacement = RwSignal::new(None::<(Trial, String)>);
    let pending_native = RwSignal::new(None::<NativeWorkbookOperation>);
    let can_enable_macros = RwSignal::new(false);
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let file_request = RwSignal::new(0_u64);
    let recent = RwSignal::new(None::<Vec<String>>);
    let next_request = move || {
        file_request.update(|number| *number += 1);
        file_request.get_untracked()
    };
    let accept = move |trial, label| {
        open.run(trial);
        saved.set(authored());
        message.set(label);
    };
    let request_replacement = move |trial, label| {
        if authored() == saved.get_untracked() {
            accept(trial, label);
        } else {
            replacement.set(Some((trial, label)));
        }
    };
    Effect::new(move |_| {
        port.with_value(|port| {
            port.operate(
                FormulaOperation::NativeWorkbook(NativeWorkbookOperation::Recent),
                Box::new(move |answer| {
                    if let Ok(FormulaAnswer::NativeWorkbook(NativeWorkbookAnswer::Recent(files))) = answer {
                        let _ = recent.try_set(files);
                    }
                }),
            );
        });
    });
    let run_native = move |operation| {
        let request = next_request();
        let exported = match &operation {
            NativeWorkbookOperation::SaveAs(trial) => Some(authored_trial((**trial).clone())),
            _ => None,
        };
        port.with_value(|link| {
            link.operate(
                FormulaOperation::NativeWorkbook(operation),
                Box::new(move |answer| {
                    if file_request.try_get_untracked() != Some(request) {
                        return;
                    }
                    match answer {
                        Ok(FormulaAnswer::NativeWorkbook(NativeWorkbookAnswer::Opened {
                            name,
                            trial,
                            recent: files,
                            notes,
                            can_enable_macros: enable,
                        })) => {
                            recent.set(Some(files));
                            can_enable_macros.set(enable);
                            module_changed.set(false);
                            let mut label = if name.is_empty() {
                                "New scratchpad".into()
                            } else {
                                format!("Opened {name}")
                            };
                            for note in notes {
                                label.push_str(". ");
                                label.push_str(&note);
                            }
                            accept(*trial, label);
                            port.with_value(|port| {
                                port.ask(
                                    FormulaQuery::Providers,
                                    Box::new(move |answer| {
                                        if let Ok(FormulaAnswer::Providers(info)) = answer {
                                            let _ = catalogue.try_set(info);
                                        }
                                    }),
                                )
                            });
                        }
                        Ok(FormulaAnswer::Providers(info)) => {
                            catalogue.set(info);
                            can_enable_macros.set(false);
                            message.set("Macros enabled".into());
                        }
                        Ok(FormulaAnswer::NativeWorkbook(NativeWorkbookAnswer::Saved { path, recent: files })) => {
                            recent.set(Some(files));
                            if let Some(trial) = exported {
                                saved.set(trial);
                                module_changed.set(false);
                            }
                            message.set(format!("Saved {path}"));
                        }
                        Ok(FormulaAnswer::NativeWorkbook(NativeWorkbookAnswer::Cancelled)) => {}
                        Ok(_) => message.set("Unexpected native workbook reply".into()),
                        Err(refusal) => message.set(super::refusal_reason(&refusal)),
                    }
                }),
            );
        });
    };
    Effect::new(move |_| {
        let pending = replacement.with(Option::is_some) || pending_native.with(Option::is_some);
        if let Some(dialog) = dialog.get() {
            if pending && !dialog.open() {
                let _ = dialog.show_modal();
            } else if !pending && dialog.open() {
                dialog.close();
            }
        }
    });
    // A native open changes the host's project. Confirm replacement before the
    // request so Keep editing cannot leave the old draft with the new file's code.
    let native_workbook = move |operation| {
        if matches!(
            operation,
            NativeWorkbookOperation::Choose
                | NativeWorkbookOperation::OpenRecent { .. }
                | NativeWorkbookOperation::New
        ) && (authored() != saved.get_untracked()
            || module_changed.get_untracked())
        {
            pending_native.set(Some(operation));
        } else {
            run_native(operation);
        }
    };
    let keep = move || {
        pending_native.set(None);
        replacement.set(None);
    };
    let export = move |_| {
        let request = next_request();
        let trial = draft.run(());
        let exported = authored_trial(trial.clone());
        message.set("Preparing workbook…".into());
        port.with_value(|port| {
            port.ask(
                FormulaQuery::ExportWorkbook(trial),
                Box::new(move |answer| {
                    let outcome = match answer {
                        Ok(FormulaAnswer::File(bytes)) => download_bytes(
                            "formula-explorer.xlsx",
                            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                            &bytes,
                        )
                        .map(|()| "Workbook exported".to_owned()),
                        Ok(_) => Err("Unexpected workbook reply".into()),
                        Err(refusal) => Err(super::refusal_reason(&refusal)),
                    };
                    if file_request.try_get_untracked() == Some(request) {
                        if outcome.is_ok() {
                            let _ = saved.try_set(exported);
                        }
                        show_message(message, outcome);
                    }
                }),
            )
        });
    };
    let import = move |event: leptos::ev::Event| {
        let request = next_request();
        let input = event_target::<web_sys::HtmlInputElement>(&event);
        read_chosen(input.clone(), Some(MAX_WORKBOOK_BYTES), move |file| {
            if file_request.try_get_untracked() != Some(request) {
                return;
            }
            let (name, bytes) = match file {
                Ok(file) => file,
                Err(error) => {
                    let _ = message.try_set(error);
                    return;
                }
            };
            port.with_value(|port| {
                port.ask(
                    FormulaQuery::OpenWorkbook(bytes),
                    Box::new(move |answer| {
                        if file_request.try_get_untracked() != Some(request) {
                            return;
                        }
                        match answer {
                            Ok(FormulaAnswer::Opened(trial)) => {
                                request_replacement(trial, format!("Opened {name}"));
                            }
                            Ok(_) => {
                                let _ = message.try_set("Unexpected workbook reply".into());
                            }
                            Err(refusal) => {
                                let _ = message.try_set(super::refusal_reason(&refusal));
                            }
                        }
                    }),
                )
            });
        });
        input.set_value("");
    };
    let replace = move |_| {
        if let Some(operation) = pending_native.try_update(Option::take).flatten() {
            run_native(operation);
        } else if let Some((trial, label)) = replacement.try_update(Option::take).flatten() {
            accept(trial, label);
        }
    };
    view! {
        <section class="dna-fe-section" aria-labelledby="dna-fe-files-heading">
            <h2 id="dna-fe-files-heading">"Workbook file"</h2>
            <div class="dna-fe-actions">
                <Show when=move || recent.with(Option::is_some) fallback=move || view! {
                    <button type="button" data-skin0="export-workbook" on:click=export>"Export as .xlsx"</button>
                }>
                    <button type="button" data-skin0="open-workbook-native"
                        on:click=move |_| native_workbook(NativeWorkbookOperation::Choose)>"Open session"</button>
                    <button type="button" data-skin0="save-workbook-native" on:click=move |_| {
                        native_workbook(NativeWorkbookOperation::SaveAs(Box::new(draft.run(()))));
                    }>"Save session as"</button>
                </Show>
                <button type="button" data-skin0="new-draft" on:click=move |_| {
                    if recent.with_untracked(Option::is_some) {
                        native_workbook(NativeWorkbookOperation::New);
                    } else {
                        next_request();
                        request_replacement(Trial::default(), "New scratchpad".into());
                    }
                }>"New scratchpad"</button>
            </div>
            <Show when=move || recent.with(Option::is_none)>
                <label>"Open Explorer .xlsx"<input type="file" data-skin0="open-workbook" accept=".xlsx" on:change=import/></label>
            </Show>
            <Show when=move || recent.with(|files| files.as_ref().is_some_and(|files| !files.is_empty()))>
                <details data-skin0="recent-workbooks">
                    <summary>"Recent workbooks"</summary>
                    <ul>
                        <For each=move || recent.get().unwrap_or_default() key=String::clone children=move |path| {
                            let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned();
                            view! {
                                <li><button type="button" title=path.clone() on:click=move |_| {
                                    native_workbook(NativeWorkbookOperation::OpenRecent { path: path.clone() });
                                }>{name}</button></li>
                            }
                        }/>
                    </ul>
                </details>
            </Show>
            <Show when=move || can_enable_macros.get()>
                <p>"Only enable macros if you trust this file. Workbook code can run immediately."</p>
                <button type="button" data-skin0="enable-macros"
                    on:click=move |_| native_workbook(NativeWorkbookOperation::EnableMacros)>"Enable macros"</button>
            </Show>
            <p aria-live="polite" data-skin0="workbook-status">{move || message.get()}</p>
            <dialog node_ref=dialog data-skin0="draft-replacement" aria-labelledby="dna-fe-replacement-heading"
                on:cancel=move |_: web_sys::Event| keep()>
                <h2 id="dna-fe-replacement-heading">"Replace the scratchpad?"</h2>
                <p>"Replacing it discards your unsaved edits."</p>
                <div class="dna-fe-actions">
                    <button type="button" data-skin0="keep-draft" autofocus
                        on:click=move |_| keep()>"Keep editing"</button>
                    <button type="button" data-skin0="replace-draft" on:click=replace>"Replace scratchpad"</button>
                </div>
            </dialog>
        </section>
    }
}

fn authored_trial(mut trial: Trial) -> Trial {
    trial.now = None;
    trial.inputs.retain(|entry| !entry.name.trim().is_empty() || !entry.constant.trim().is_empty());
    trial
}

#[component]
pub(crate) fn Suite(
    port: Port,
    draft: Callback<(), Trial>,
    open: Callback<Trial>,
    provider_requirements: Signal<Vec<ProviderRequirement>>,
) -> impl IntoView {
    let cases = RwSignal::new(Vec::<TestCase>::new());
    let requirements = RwSignal::new(Vec::<ProviderRequirement>::new());
    let message = RwSignal::new(String::new());
    let outcomes = RwSignal::new(Vec::<TestOutcome>::new());
    let edit_version = RwSignal::new(0_u64);
    let edited = move || {
        edit_version.update(|version| *version += 1);
        outcomes.set(Vec::new());
        message.set(String::new());
    };
    let snapshot = move || TestSuite {
        schema: TestSuite::SCHEMA.into(),
        cases: cases.get_untracked(),
        providers: requirements.get_untracked(),
    };
    let save = move |_| {
        let outcome = serde_json::to_vec_pretty(&snapshot())
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                download_bytes("formula-explorer.dnafe.json", "application/json", &bytes)
            })
            .map(|()| "Test suite saved".to_owned());
        show_message(message, outcome);
    };
    let load = move |event: leptos::ev::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&event);
        read_chosen(input.clone(), Some(MAX_SUITE_BYTES), move |file| {
            let suite = file.and_then(|(name, bytes)| {
                let suite: TestSuite =
                    serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
                if suite.schema != TestSuite::SCHEMA {
                    return Err("Unsupported test suite schema".into());
                }
                Ok((name, suite))
            });
            match suite {
                Ok((name, suite)) => {
                    edited();
                    let _ = cases.try_set(suite.cases);
                    let _ = requirements.try_set(suite.providers);
                    let _ = message.try_set(format!("Opened {name}"));
                }
                Err(error) => {
                    let _ = message.try_set(error);
                }
            }
        });
        input.set_value("");
    };
    let run = move |_| {
        edited();
        let version = edit_version.get_untracked();
        message.set("Running test suite…".into());
        port.with_value(|port| {
            port.ask(
                FormulaQuery::RunSuite(snapshot()),
                Box::new(move |answer| {
                    if edit_version.try_get_untracked() != Some(version) {
                        return;
                    }
                    match answer {
                        Ok(FormulaAnswer::TestResults(results)) => {
                            let matched = results
                                .iter()
                                .filter(|row| row.verdict == TestVerdict::Match)
                                .count();
                            let _ =
                                message.try_set(format!("{matched} of {} matched", results.len()));
                            let _ = outcomes.try_set(results);
                        }
                        Err(refusal) => {
                            let _ = message.try_set(super::refusal_reason(&refusal));
                        }
                        _ => {
                            let _ = message.try_set("Unexpected test suite reply".into());
                        }
                    }
                }),
            )
        });
    };
    let row = move |index: usize| {
        view! {
                <li class="dna-fe-test-case">
                    <code>{move || cases.with(|cases| cases.get(index).map(|case| case.trial.formula.clone()))}</code>
                    <div class="dna-fe-input-row">
                        <label>"Expected Excel constant"
                            <input data-skin0="expected" prop:value=move || cases.with(|cases| cases.get(index).map_or_else(String::new, |case| case.expected.clone()))
                                on:input=move |event| { cases.update(|cases| cases[index].expected = event_target_value(&event)); edited(); }/>
                        </label>
                        <label>"Expected formatted text"
                            <input placeholder="Optional" prop:value=move || cases.with(|cases| cases.get(index).and_then(|case| case.formatted.clone()).unwrap_or_default())
                                on:input=move |event| {
                                    let text = event_target_value(&event);
                                    cases.update(|cases| cases[index].formatted = (!text.is_empty()).then_some(text)); edited();
                                }/>
                        </label>
                    </div>
                    <div class="dna-fe-actions">
                        <button type="button" on:click=move |_| open.run(cases.with_untracked(|cases| cases[index].trial.clone()))>"Use formula"</button>
                        <button type="button" on:click=move |_| { cases.update(|cases| { cases.remove(index); }); edited(); }>"Remove case"</button>
                        {move || outcomes.with(|outcomes| outcomes.get(index).map(describe_case))}
                    </div>
                </li>
        }
    };
    view! {
        <section class="dna-fe-section" aria-labelledby="dna-fe-suite-heading">
            <h2 id="dna-fe-suite-heading">"Test suite"</h2>
            <div class="dna-fe-actions">
                <button type="button" data-skin0="add-case" on:click=move |_| {
                    cases.update(|cases| cases.push(TestCase { trial: draft.run(()), expected: String::new(), formatted: None }));
                    edited();
                }>"Add current formula"</button>
                <button type="button" disabled=move || cases.with(Vec::is_empty) data-skin0="run-suite" on:click=run>"Run suite"</button>
                <button type="button" disabled=move || cases.with(Vec::is_empty) data-skin0="save-suite" on:click=save>"Save test suite"</button>
                <button type="button" disabled=move || provider_requirements.with(Vec::is_empty) && requirements.with(Vec::is_empty)
                    on:click=move |_| { requirements.set(provider_requirements.get_untracked()); edited(); }>"Use loaded provider versions"</button>
            </div>
            <label>"Open .dnafe.json"<input type="file" data-skin0="open-suite" accept=".json" on:change=load/></label>
            <p aria-live="polite" data-skin0="suite-status">{move || message.get()}</p>
            <ol><For each=move || 0..cases.with(Vec::len) key=|index| *index children=row/></ol>
        </section>
    }
}

fn describe_case(outcome: &TestOutcome) -> String {
    let verdict = match &outcome.verdict {
        TestVerdict::Match => "Match",
        TestVerdict::Mismatch => "Mismatch",
        TestVerdict::Refused(refusal) => {
            return format!("Refused · {}", super::refusal_reason(refusal));
        }
    };
    format!(
        "{verdict} · {}",
        outcome.actual.as_deref().unwrap_or("No scalar display")
    )
}

fn show_message(message: RwSignal<String>, outcome: Result<String, String>) {
    let _ = message.try_set(outcome.unwrap_or_else(|error| error));
}
