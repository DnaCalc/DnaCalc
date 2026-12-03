//! The Number Microscope and Compare panel (dc-bl3q2). It shows only what arrived on the wire:
//! the engine's formatted text, and the stored double's bits.

use calc_skin::microscope::{compare, Comparison, Microscope, FAMOUS_CASES};
use calc_skin::{FormulaAnswer, RawValue, TrialValue};
use dna_skin_runtime::{Live, RequestState};
use leptos::prelude::*;

/// The shown text and stored bits of a scalar number result.
fn number(answer: &RequestState<FormulaAnswer>) -> Option<(String, u64)> {
    let Live::Ready(FormulaAnswer::Evaluated(shown)) = answer.live() else {
        return None;
    };
    match &shown.value {
        TrialValue::Scalar(cell) => match cell.raw {
            RawValue::Number { bits } => Some((cell.formatted.clone(), bits)),
            _ => None,
        },
        _ => None,
    }
}

pub fn verdict(a: u64, b: u64, allowance: u64) -> String {
    match compare(a, b, allowance) {
        Comparison::Equal => "Equal: the same stored double".into(),
        Comparison::EqualZeros => "Equal in value (+0 and -0): the bits differ".into(),
        Comparison::NotComparable => "Not comparable: a result is not a number (NaN)".into(),
        Comparison::WithinUlps(n) => format!("Equal within {allowance} ulp: {n} ulp apart"),
        Comparison::Different { ulps } => format!("Different: {ulps} ulp apart"),
    }
}

/// The Compare line: the verdict of two numbers, or why there is none. None until a second formula
/// has answered; a second answer that was edited since (`Outdated`) says nothing.
pub fn compare_line(
    first: Option<u64>,
    second: &RequestState<FormulaAnswer>,
    allowance: &str,
) -> Option<String> {
    match (first, number(second)) {
        (Some(a), Some((_, b))) => {
            let n = allowance.trim().parse::<u64>().unwrap_or(0);
            Some(verdict(a, b, n))
        }
        // A second formula that answered, but not with a number (or the first is not one).
        _ if matches!(second.live(), Live::Ready(_)) => {
            Some("Compare needs two numbers: both formulas must give a single number.".into())
        }
        _ => None,
    }
}

#[component]
pub fn Panel(
    result: RwSignal<RequestState<FormulaAnswer>>,
    other_result: RwSignal<RequestState<FormulaAnswer>>,
    other: RwSignal<String>,
    allowance: RwSignal<String>,
    compare: impl Fn(leptos::ev::MouseEvent) + 'static,
    famous: impl Fn(&'static str) + Copy + 'static,
) -> impl IntoView {
    let cases = FAMOUS_CASES
        .iter()
        .map(|(label, text)| {
            view! { <button type="button" data-skin0="famous" on:click=move |_| famous(text)>{*label}</button> }
        })
        .collect_view();
    let scope = move || {
        let Some((shown, bits)) = result.with(number) else {
            return view! { <p data-skin0="scope-none">"Evaluate a formula whose result is a number to look closer."</p> }.into_any();
        };
        let m = Microscope::of(bits);
        let neighbour = |label: &'static str, n: Option<calc_skin::microscope::Neighbour>| {
            n.map(|n| {
                let note = if n.subnormal { " (a subnormal: Excel cannot store it)" } else { "" };
                view! {
                    <div><dt>{label}</dt><dd data-skin0=label>{n.digits17}" ("{format!("{:016X}", n.bits)}")"{note}</dd></div>
                }
            })
        };
        view! {
            <dl class="dna-fe-value" data-skin0="scope">
                <div><dt>"Shown (General format)"</dt><dd data-skin0="scope-shown">{shown}</dd></div>
                <div><dt>"Excel keeps (15 digits)"</dt><dd data-skin0="scope-15">{m.digits15.clone()}</dd></div>
                <div><dt>"Stored (17 digits)"</dt><dd data-skin0="scope-17">{m.digits17.clone()}</dd></div>
                <div><dt>"IEEE bits"</dt><dd data-skin0="scope-bits">{m.hex.clone()}</dd></div>
                <div><dt>"Sign, exponent, mantissa"</dt>
                    <dd data-skin0="scope-fields">{u8::from(m.sign)}" | "{format!("{:03X}", m.exponent)}" | "{format!("{:013X}", m.mantissa)}</dd></div>
                {neighbour("below", m.below)}
                {neighbour("above", m.above)}
            </dl>
        }
        .into_any()
    };
    let compared = move || {
        let first = result.with(number).map(|(_, bits)| bits);
        let line = allowance.with(|text| other_result.with(|second| compare_line(first, second, text)));
        match line {
            Some(line) => view! { <p data-skin0="compare-verdict">{line}</p> }.into_any(),
            None => ().into_any(),
        }
    };
    view! {
        <section class="dna-fe-section" aria-labelledby="dna-fe-scope-heading" data-skin0="microscope">
            <h2 id="dna-fe-scope-heading">"Number microscope"</h2>
            <div class="dna-fe-actions" role="group" aria-label="Famous cases">{cases}</div>
            {scope}
            <h3>"Compare with a second formula"</h3>
            <div class="dna-fe-input-row">
                <label>"Second formula"
                    <input data-skin0="compare-formula" placeholder="=0.3" prop:value=other
                           on:input=move |event| other.set(event_target_value(&event)) />
                </label>
                <label>"Allowed ulps"
                    <input data-skin0="compare-ulps" inputmode="numeric" prop:value=allowance
                           on:input=move |event| allowance.set(event_target_value(&event)) />
                </label>
                <button type="button" data-skin0="compare" on:click=compare>"Compare"</button>
            </div>
            {compared}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::verdict;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn verdict_words() {
        let (a, b) = ((0.1f64 + 0.2).to_bits(), 0.3f64.to_bits());
        assert_eq!(verdict(a, a, 0), "Equal: the same stored double");
        assert_eq!(verdict(a, b, 2), "Equal within 2 ulp: 1 ulp apart");
        assert_eq!(verdict(a, b, 0), "Different: 1 ulp apart");
    }
}
