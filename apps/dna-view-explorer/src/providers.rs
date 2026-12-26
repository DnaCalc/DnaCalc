//! Level-zero provider controls. The native file picker is a host operation.

use crate::tools::Port;
use calc_skin::site::SitePage;
use calc_skin::{
    BoundaryCall, FormulaAnswer, FormulaOperation, FormulaQuery, NativeProvider, ProviderCatalog,
    ProviderFunction, ProviderOperation, Stage, Trial,
};
use leptos::prelude::*;

/// The registered functions in the form that the help beside the formula reads.
pub(crate) fn described(functions: &[ProviderFunction]) -> calc_skin::FunctionList {
    calc_skin::FunctionList {
        functions: functions.iter()
            .map(|function| calc_skin::FunctionFacts {
                // The provider's own spelling begins the signature.
                name: function.signature.split('(').next().filter(|name| !name.is_empty()).unwrap_or(&function.name).to_owned(),
                origin: function.origin.rsplit(['/', '\\']).next().unwrap_or_default().to_owned(),
                description: function.description.clone(),
                help_topic: function.help_topic.clone(),
                arguments: function.arguments.clone(),
                ..calc_skin::FunctionFacts::default()
            })
            .collect(),
    }
}

/// One word of the cabinet: a registered function with where it came from. A native add-in's
/// function shows its registration (type text, procedure, each parameter's C type); any other
/// provider's function crosses as values and says so.
fn cabinet_word(function: ProviderFunction, insert: Callback<String>) -> impl IntoView {
    let native = function.provenance.is_some();
    // The spelling the provider documented (`DnaMixColour`), which the signature starts with.
    let spelling = function
        .signature
        .split('(')
        .next()
        .filter(|spelling| !spelling.is_empty())
        .unwrap_or(&function.name)
        .to_owned();
    let detail = match function.provenance {
        Some(registration) => {
            let parameters = registration
                .parameters
                .iter()
                .map(|parameter| view! { <li data-skin0="cabinet-parameter">{parameter.sentence()}</li> })
                .collect_view();
            let traits = (!registration.traits.is_empty())
                .then(|| view! { <p data-skin0="cabinet-traits">{registration.traits.join(", ")}</p> });
            view! {
                <p data-skin0="cabinet-registration">{registration.sentence()}</p>
                {traits}
                <ul>
                    <li data-skin0="cabinet-result">
                        {format!("returns {} as {}", registration.result.code, registration.result.crosses_as)}
                    </li>
                    {parameters}
                </ul>
            }
            .into_any()
        }
        None => view! {
            <p data-skin0="cabinet-registration">
                {if function.origin.is_empty() {
                    "No native registration: its arguments and result cross as values.".to_owned()
                } else {
                    format!("from {}: no native registration, its arguments and result cross as values.", function.origin)
                }}
            </p>
        }
        .into_any(),
    };
    view! {
        <li class="dna-fe-word" data-skin0="cabinet-word" data-function=function.name.clone()
            data-native=if native { "true" } else { "false" }>
            <code>{function.signature}</code>" "
            <button type="button" data-skin0="cabinet-insert" on:click=move |_| insert.run(spelling.clone())>
                "Insert"
            </button>
            <p>{function.description}</p>
            {detail}
        </li>
    }
}

/// One native call on the stage, in the order things happened.
fn stage_call(call: BoundaryCall) -> impl IntoView {
    let refused = !matches!(call.outcome, calc_skin::BoundaryOutcome::Returned { .. });
    let arguments = call
        .arguments
        .iter()
        .enumerate()
        .map(|(index, argument)| view! { <li data-skin0="stage-argument">{argument.sentence(index + 1)}</li> })
        .collect_view();
    let callbacks = call
        .callbacks
        .iter()
        .map(|callback| view! { <li data-skin0="stage-callback">{callback.sentence()}</li> })
        .collect_view();
    let dropped = (call.callbacks_dropped > 0)
        .then(|| view! { <li>{format!("and {} more callbacks", call.callbacks_dropped)}</li> });
    view! {
        <li class="dna-fe-call" data-skin0="stage-call" data-function=call.function.clone()>
            <strong>{call.heading()}</strong>
            <ol>
                {arguments}
                {callbacks}
                {dropped}
                <li data-skin0="stage-outcome" class:dna-fe-refused=refused>{call.ending()}</li>
            </ol>
        </li>
    }
}

#[component]
pub(crate) fn Providers(
    port: Port,
    catalogue: RwSignal<ProviderCatalog>,
    module_changed: RwSignal<bool>,
    changed: Callback<()>,
    /// The trial as the workbench has it now, for the stage.
    draft: Callback<(), Trial>,
    /// Puts a call of the named function into the formula at its selection.
    insert: Callback<String>,
) -> impl IntoView {
    let stage = RwSignal::new(None::<Result<(String, Stage), String>>);
    let watch = move |_| {
        let trial = draft.run(());
        let formula = trial.formula.clone();
        port.with_value(|port| {
            port.ask(
                FormulaQuery::Stage(trial),
                Box::new(move |answer| {
                    let _ = stage.try_set(Some(match answer {
                        Ok(FormulaAnswer::Stage(shown)) => Ok((formula, shown)),
                        Ok(_) => Err("Unexpected stage reply".into()),
                        Err(refusal) => Err(crate::refusal_reason(&refusal)),
                    }));
                }),
            )
        });
    };
    let stage_view = move || {
        stage.get().map(|shown| match shown {
            Err(why) => view! { <p data-skin0="stage-refused">{why}</p> }.into_any(),
            Ok((_, shown)) if !shown.native => view! {
                <p data-skin0="stage-unavailable">
                    "Not available here: no native add-in loads in this page, so there is no call to show crossing the add-in boundary. VBA functions are called with values and return a value. The "
                    <a href=SitePage::Download.url()>"Windows desktop app"</a>
                    " loads .xll add-ins and shows each call."
                </p>
            }
            .into_any(),
            Ok((formula, shown)) => {
                let empty = shown.calls.is_empty().then(|| {
                    view! { <p data-skin0="stage-empty">"This formula made no native add-in call."</p> }
                });
                view! {
                    <p data-skin0="stage-result"><code>{formula}</code>" = "{shown.result}</p>
                    {empty}
                    <ol class="dna-fe-stage" data-skin0="stage-calls">
                        {shown.calls.into_iter().map(stage_call).collect_view()}
                    </ol>
                }
                .into_any()
            }
        })
    };
    let cabinet = move || {
        catalogue.get().functions.into_iter().map(|function| cabinet_word(function, insert)).collect_view()
    };
    let notice = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let module = RwSignal::new("Module1".to_owned());
    let trust = RwSignal::new(None::<NativeProvider>);
    // Opening another session refreshes the catalogue and expires the host's candidate.
    Effect::new(move |_| {
        catalogue.track();
        trust.set(None);
    });
    let locked = RwSignal::new(false);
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
    let operate = move |operation| {
        let changes_module = matches!(operation, ProviderOperation::LoadVba { .. } | ProviderOperation::UnloadVba);
        locked.set(true);
        if matches!(
            operation,
            ProviderOperation::LoadNative | ProviderOperation::CancelNative
        ) {
            trust.set(None);
        }
        notice.set(String::new());
        port.with_value(|port| {
            port.operate(
                FormulaOperation::Provider(operation),
                Box::new(move |answer| {
                    let _ = locked.try_set(false);
                    match answer {
                        Ok(FormulaAnswer::ProviderCandidate(candidate)) => {
                            let _ = trust.try_set(candidate);
                        }
                        Ok(FormulaAnswer::Providers(info)) => {
                            if changes_module {
                                let _ = module_changed.try_set(true);
                            }
                            let _ = catalogue.try_set(info);
                            let _ = trust.try_set(None);
                            changed.run(());
                        }
                        Ok(_) => {
                            let _ = notice.try_set("Unexpected provider reply".into());
                        }
                        Err(refusal) => {
                            let _ = notice.try_set(crate::refusal_reason(&refusal));
                        }
                    }
                }),
            )
        });
    };
    let libraries = move || {
        catalogue.get().libraries.into_iter().map(|library| {
        let path = library.path.clone();
        let name = library.path.rsplit(['/', '\\']).next().unwrap_or(&library.path).to_owned();
        view! {
            <li><code>{name}</code>" · "{library.functions.join(", ")}
                <button type="button" disabled=locked on:click=move |_| operate(ProviderOperation::UnloadNative { path: path.clone() })>"Unload add-in"</button>
            </li>
        }
    }).collect_view()
    };
    let listed = move || {
        catalogue.get().listed_xlams.into_iter().map(|candidate| {
            view! {
                <li data-skin0="listed-xlam">
                    <code>{candidate.path.clone()}</code>" · Listed in this session "
                    <button type="button" data-skin0="review-xlam"
                        disabled=move || locked.get() || trust.with(Option::is_some)
                        on:click=move |_| operate(ProviderOperation::ReviewListedXlam(candidate.clone()))>
                        "Review add-in"
                    </button>
                </li>
            }
        }).collect_view()
    };
    let trust_card = move || {
        trust.get().map(|candidate| {
        let NativeProvider { path, sha256 } = candidate;
        let warning = if path.to_ascii_lowercase().ends_with(".xlam") {
            "Loading this add-in allows VBA to run immediately. The publisher is unverified. Only load a file you trust."
        } else {
            "XLL add-ins execute native machine code outside VBA Guarded containment. Publisher signature unverified."
        };
        view! {
            <section class="dna-fe-trust" role="group" aria-label="Add-in trust">
                <h3>"Load this add-in?"</h3>
                <p><code>{path}</code></p>
                <p>"SHA-256 " <code>{sha256}</code></p>
                <p>{warning}</p>
                <div class="dna-fe-actions">
                    <button type="button" disabled=locked data-skin0="load-native" on:click=move |_| operate(ProviderOperation::LoadNative)>"Load once"</button>
                    <button type="button" disabled=locked data-skin0="cancel-native" on:click=move |_| operate(ProviderOperation::CancelNative)>"Cancel"</button>
                </div>
            </section>
        }
    })
    };
    view! {
        <section class="dna-fe-section" aria-labelledby="dna-fe-addins-heading">
            <h2 id="dna-fe-addins-heading">"Add-ins"</h2>
            <Show when=move || catalogue.with(|info| info.native) fallback=|| view! {
                <p>"Native .xll and .xlam add-ins load in DNA Calc for Windows (preview). Its 2026-11-11/12 cross-build matched all 350 recorded XLL cases and 109 of 109 each on the simple .xlam and .xlsm routes. "
                    <a href="https://dnacalc.com/developers/addins/">"The Windows test sets"</a></p>
            }>
                <button type="button" disabled=move || locked.get() || trust.with(Option::is_some)
                    on:click=move |_| operate(ProviderOperation::ChooseNative)>"Choose native add-in"</button>
                <ul>{libraries}{listed}</ul>
                {trust_card}
            </Show>
            <details data-skin0="vba">
                <summary>"VBA module"</summary>
                <Show when=move || catalogue.with(|info| info.native)>
                    <p>"Save session as writes an .xlsm workbook with your loaded VBA modules."</p>
                </Show>
                <label>"Module name" <input prop:value=module on:input=move |event| module.set(event_target_value(&event))/></label>
                <label>"Module source" <textarea rows="4" data-skin0="vba-source" prop:value=source on:input=move |event| source.set(event_target_value(&event))></textarea></label>
                <div class="dna-fe-actions">
                    <button type="button" disabled=move || locked.get() || source.with(|source| source.trim().is_empty())
                        data-skin0="load-vba" on:click=move |_| operate(ProviderOperation::LoadVba { name: module.get_untracked(), source: source.get_untracked() })>"Load VBA module"</button>
                    <button type="button" disabled=move || locked.get() || !catalogue.with(|info| info.vba_loaded)
                        data-skin0="unload-vba" on:click=move |_| operate(ProviderOperation::UnloadVba)>"Unload VBA module"</button>
                </div>
            </details>
            <p aria-live="polite">{move || notice.get()}</p>
            <details data-skin0="cabinet" open=true>
                <summary>
                    "Cabinet · "
                    <span data-skin0="cabinet-count">
                        {move || catalogue.with(|info| match info.functions.len() {
                            1 => "1 function".to_owned(),
                            count => format!("{count} functions"),
                        })}
                    </span>
                </summary>
                <p>"The functions the loaded add-ins and VBA modules added, with where each came from. Insert puts a call into the formula."</p>
                <ul class="dna-fe-cabinet">{cabinet}</ul>
            </details>
            <div class="dna-fe-actions">
                <button type="button" data-skin0="stage" on:click=watch>"Show on stage"</button>
                <span>"Evaluates the formula and shows each add-in call crossing the boundary."</span>
            </div>
            <div aria-live="polite" data-skin0="stage-view">{stage_view}</div>
        </section>
    }
}
