//! Steps (fxi1 picks 7, 8): the parts of the formula as DNA Calc's evaluator ran them, from the
//! same pass as the answer, as a navigable outline: run order, each part's value, the parts never
//! run marked, the selected part lit in the formula, Previous and Next, and the arrow keys. No
//! line says where an error came from: the trace records values, not causes.

use crate::Bench;
use calc_skin::FormulaAnswer;
use calc_skin::parts::{Trace, TraceStep};
use dna_skin_runtime::Live;
use leptos::prelude::*;

const STEPS_KEY: &str = "dna-formula-explorer:steps";

pub(crate) fn view(bench: Bench, commit: Callback<()>) -> impl IntoView {
    let Bench {
        steps,
        steps_open,
        assist,
        ..
    } = bench;
    let current = RwSignal::new(0_usize);
    let trace = move || -> Option<Trace> {
        match steps.with(|s| s.live().clone()) {
            Live::Ready(FormulaAnswer::Traced { trace, .. }) => Some(trace),
            Live::Ready(FormulaAnswer::Steps(trace)) => Some(trace),
            _ => None,
        }
    };
    let select = move |index: usize, list: &[TraceStep]| {
        if let Some(step) = list.get(index) {
            current.set(index);
            assist.focus().set(Some(calc_formula_kernel::TextSpan {
                start: step.start,
                len: step.len,
            }));
        }
    };
    let toggle = move |_| {
        let open = !steps_open.get_untracked();
        steps_open.set(open);
        crate::remember(STEPS_KEY, if open { "open" } else { "closed" });
        if open {
            // The steps come with the answer from one pass: calculate now.
            commit.run(());
        } else {
            assist.focus().set(None);
        }
    };
    let body = move || {
        if !steps_open.get() {
            return None;
        }
        if bench.guess_held() {
            return Some(view! { <p class="fx-hint" data-skin0="steps-held">"Steps appear once you have guessed."</p> }.into_any());
        }
        let live = steps.with(|s| s.live().clone());
        let Some(trace) = trace() else {
            let words = match live {
                Live::Refused(refusal) => format!("No steps: {}", crate::refusal_reason(&refusal)),
                Live::Outdated | Live::Idle => "The formula changed: the steps come with its next answer.".to_owned(),
                _ => "Calculating…".to_owned(),
            };
            return Some(view! { <p class="fx-hint" data-skin0="steps-pending">{words}</p> }.into_any());
        };
        let list = StoredValue::new(trace.steps.clone());
        let total = trace.steps.len();
        let ran = trace.steps.iter().filter(|s| !s.skipped).count();
        let items = trace
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| {
                let skipped = step.skipped;
                let depth = format!("fx-depth-{}", step.depth.min(8));
                let text = step.text.clone();
                let value = step.value.clone();
                let kind = if skipped { "not evaluated".to_owned() } else { step.kind.clone() };
                view! {
                    <li class=depth data-skin0="step" data-skipped=skipped.to_string()
                        data-current=move || (current.get() == index).to_string()
                        aria-current=move || (current.get() == index).then_some("step")>
                        <button type="button" tabindex=move || if current.get() == index { "0" } else { "-1" }
                            on:click=move |_| list.with_value(|l| select(index, l))>
                            <code class="fx-step-text">{text}</code>
                            <span class="fx-step-value" data-skin0="step-value">{if skipped { "—".to_owned() } else { value }}</span>
                            <span class="fx-step-kind">{kind}</span>
                        </button>
                    </li>
                }
            })
            .collect_view();
        let keys = move |event: leptos::ev::KeyboardEvent| {
            let at = current.get_untracked();
            let next = match event.key().as_str() {
                "ArrowDown" | "ArrowRight" => Some((at + 1).min(total.saturating_sub(1))),
                "ArrowUp" | "ArrowLeft" => Some(at.saturating_sub(1)),
                "Home" => Some(0),
                "End" => Some(total.saturating_sub(1)),
                _ => None,
            };
            if let Some(next) = next {
                // Alt+arrows stay the browser's Back and Forward.
                if event.alt_key() {
                    return;
                }
                event.prevent_default();
                list.with_value(|l| select(next, l));
                focus_current(&event);
            }
        };
        let note = trace.note.clone();
        Some(view! {
            <div class="fx-steps-body">
                <div class="fx-steps-nav" role="group" aria-label="Step through">
                    <button type="button" data-skin0="step-prev" disabled=move || current.get() == 0
                        on:click=move |_| list.with_value(|l| select(current.get_untracked().saturating_sub(1), l))>"◀ Previous"</button>
                    <span data-skin0="step-position">{move || format!("{} of {total}", (current.get() + 1).min(total))}</span>
                    <button type="button" data-skin0="step-next" disabled=move || { current.get() + 1 >= total }
                        on:click=move |_| list.with_value(|l| select((current.get_untracked() + 1).min(total.saturating_sub(1)), l))>"Next ▶"</button>
                    <span class="fx-hint">{format!("{ran} parts ran · {} not evaluated", total - ran)}</span>
                </div>
                <ol class="fx-outline" data-skin0="outline" aria-label="Parts of the formula in DNA Calc's evaluation order" on:keydown=keys>{items}</ol>
                <p class="fx-hint" data-skin0="steps-note">{note}</p>
            </div>
        }.into_any())
    };
    view! {
        <section class="fx-steps" aria-labelledby="fx-steps-heading" data-skin0="steps" data-panel="steps"
            data-open=move || steps_open.get().to_string()>
            <h2 id="fx-steps-heading">
                <button type="button" class="fx-steps-toggle" data-skin0="steps-toggle"
                    aria-expanded=move || steps_open.get().to_string() on:click=toggle>
                    "Steps"<span class="fx-hint">" · DNA Calc evaluation, one pass"</span>
                </button>
            </h2>
            {body}
        </section>
    }
}

/// Moves keyboard focus to the current step's button after an arrow key.
fn focus_current(event: &leptos::ev::KeyboardEvent) {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::JsCast;
        let list = event
            .current_target()
            .and_then(|t| t.dyn_into::<leptos::web_sys::Element>().ok());
        let _ = list.map(|list| {
            leptos::prelude::request_animation_frame(move || {
                if let Ok(Some(button)) = list.query_selector("[data-current=true] button") {
                    if let Ok(button) = button.dyn_into::<leptos::web_sys::HtmlElement>() {
                        let _ = button.focus();
                    }
                }
            })
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
}
