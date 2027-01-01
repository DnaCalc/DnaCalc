//! The picture: a column for each result with one scale from top to bottom. The cases are marks on that scale; under
//! them each input has a row, and in it a curve for each result that runs from the input's low value at the bottom to
//! its high value at the top. How wide a curve is, is how much the input matters.

use crate::acts;
use crate::answers::{self, Question};
use crate::edits;
use crate::field;
use crate::model::{self, Curve, ENDS, Input, Scale, Shown};
use crate::questions;
use crate::ranges::{self, Side};
use crate::reading::{Drawn, Line, Reading, address};
use crate::state::State;
use crate::sure::{self, Which};
use calc_skin::grid::Key;
use dna_kit::Session;
use dna_kit::changes::told;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

pub(crate) fn percent(value: f64) -> String {
    format!("{value:.2}%")
}

/// The height of an input's value in its row, from the top.
fn height(input: &Input, value: f64) -> f64 {
    let part = if input.high > input.low { (value - input.low) / (input.high - input.low) } else { 0.5 };
    88.0 - part.clamp(0.0, 1.0) * 76.0
}

/// On which side of a point its text stands. A scale leaves room for it at both ends.
fn side(left: bool) -> &'static str {
    if left { "before" } else { "after" }
}

/// The lines that run down every row of a result: what the worksheet shows, what the case or the trial shows, and the target.
fn rules(drawn: Memo<Option<Drawn>>, at: usize) -> impl IntoView {
    let place = Memo::new(move |_| drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        let scale = (*drawn.scales.get(at)?)?;
        let now = drawn.now.results.get(at)?.number.map(|now| scale.place(now));
        let here = drawn.here.get(at)?.number.map(|here| scale.place(here)).filter(|here| Some(*here) != now);
        Some((now, here, drawn.about.targets.get(at).copied().flatten().map(|target| scale.place(target))))
    }).unwrap_or_default());
    view! {
        {move || place.get().0.map(|place| view! { <i class="dna-whatif-now-line" aria-hidden="true" style:left=percent(place)></i> })}
        {move || place.get().1.map(|place| view! { <i class="dna-whatif-here-line" aria-hidden="true" style:left=percent(place)></i> })}
        {move || place.get().2.map(|place| view! { <i class="dna-whatif-target-line" aria-hidden="true" style:left=percent(place)></i> })}
    }
}

/// The parts that a question leads to.
const CASES: &str = "[data-what-if-part=cases]";
const SURE: &str = "[data-what-if-part=sure]";
const INPUTS: &str = "[data-what-if-part=inputs]";

/// `alone`: the table is not beside it.
pub(crate) fn page(session: Session, state: State, reading: Reading, alone: bool) -> impl IntoView {
    let drawn = reading.drawn;
    let results = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().map(|drawn| drawn.about.results.clone())).unwrap_or_default());
    let inputs = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().map(|drawn| drawn.about.inputs.iter().map(|input| input.at).collect::<Vec<_>>())).unwrap_or_default());
    let cases = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().map(|drawn| drawn.cases.len())).unwrap_or_default());
    let root = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| if let Some(question) = state.question.get() {
        questions::show(root.get_untracked().map(Into::into), match question {
            Question::Act => CASES, Question::Sure => SURE, Question::Matters | Question::Takes | Question::Best => INPUTS,
        });
    });
    // Beside the table, the table says where a person is.
    let look = move |_| if alone && let Some(root) = root.get_untracked() {
        // The inputs answer two questions.
        let inputs = if state.question.get_untracked() == Some(Question::Takes) { Question::Takes } else { Question::Matters };
        questions::look(state, &root, 130.0, &[(Question::Act, CASES), (Question::Sure, SURE), (inputs, INPUTS)]);
    };
    let aimed = Memo::new(move |_| state.setting.with(|setting| !setting.targets.is_empty()));
    view! {
        <div class="dna-whatif-picture" node_ref=root on:scroll=look data-question=move || state.question.get().map(Question::id) data-results=move || results.with(Vec::len).to_string() aria-busy=move || state.dragging.get().then_some("true")>
            {move || results.get().into_iter().enumerate().map(|(at, result)| view! {
                {(at == 0).then(|| view! { <div class="dna-whatif-corner"></div> })}
                {head(session, state, drawn, at, result.at, result.label)}
            }).collect_view()}
            <h3 class="dna-whatif-part" data-what-if-part="cases">"Cases"</h3>
            {move || line(session, state, reading, results.with(Vec::len), None)}
            {move || (0..cases.get()).map(|case| line(session, state, reading, results.with(Vec::len), Some(case))).collect_view()}
            {trial(session, state, reading, results)}
            {move || if reading.ranged.get() { dots(state, reading, results).into_any() } else { unranged(session, reading).into_any() }}
            {field::page(state, drawn, results)}
            <h3 class="dna-whatif-part" data-what-if-part="inputs">
                "Inputs"
                <small>
                    {move || match (state.question.get(), aimed.get()) {
                        (Some(Question::Takes), false) => "Type a target under a result, at the top. Each curve then shows the value of its input that reaches it. ",
                        (Some(Question::Takes), true) => "The value beside the line of the target is where that input alone reaches it. Press it to try it. ",
                        _ => "Each curve goes from the input's low value at the bottom to its high value at the top. The wider it is, the more the input matters. ",
                    }}
                    <span class="dna-whatif-key"><i class="above"></i>"the result goes up"</span>
                    <span class="dna-whatif-key"><i class="below"></i>"it goes down"</span>
                </small>
            </h3>
            <For each=move || inputs.get() key=|at| *at children=move |at| row(session, state, reading, results, at) />
        </div>
    }
}

/// The name of a result, what it shows in the state of the picture, and its target.
fn head(session: Session, state: State, drawn: Memo<Option<Drawn>>, at: usize, cell: Key, label: String) -> impl IntoView {
    let shown = Memo::new(move |_| drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        let (here, now) = (drawn.here.get(at)?.text.clone(), drawn.now.results.get(at)?.text.clone());
        let ends = drawn.ends.get(at)?.clone();
        Some((here, now, ends))
    }).unwrap_or_default());
    let target = Memo::new(move |_| state.setting.with(|setting| setting.targets.get(&cell).copied()));
    let set = move |event: web_sys::Event| {
        let text = event_target_value(&event);
        match (text.trim().is_empty(), model::typed_for(&shown.get_untracked().0, &text)) {
            (true, _) => state.set(session, |setting| { setting.targets.remove(&cell); }),
            (_, Some(value)) => state.set(session, |setting| { setting.targets.insert(cell, value); }),
            _ => told(session, Err(format!("{text} is not a number."))),
        }
    };
    view! {
        <header class="dna-whatif-result" data-what-if-result=address(cell)>
            <button type="button" class="dna-whatif-name" title=format!("Select {}", address(cell)) on:click=move |_| session.select_cell(cell)>{label.clone()}</button>
            <strong>{move || shown.get().0}</strong>
            <small>{move || shown.with(|(here, now, _)| (here != now).then(|| format!("now {now}")))}</small>
            <label>"Target "
                <input type="text" inputmode="decimal" placeholder="none" data-what-if="target" aria-label=format!("Target for {label}")
                    prop:value=move || target.get().map(|target| answers::said(target, &shown.get().0)).unwrap_or_default()
                    on:keydown=keys on:change=set />
            </label>
            // The axis: from the lowest value of the picture to the highest, and no other marks.
            <div class="dna-whatif-axis" aria-hidden="true">
                {rules(drawn, at)}
                <i style:left=percent(ENDS) style:right=percent(ENDS)></i>
                <span>{move || shown.get().2.0}</span>
                <span>{move || shown.get().2.1}</span>
            </div>
        </header>
    }
}

/// Keys typed in a field are for the field.
pub(crate) fn keys(event: web_sys::KeyboardEvent) {
    event.stop_propagation();
    if event.key() == "Enter" && let Some(field) = event.target().and_then(|field| field.dyn_into::<web_sys::HtmlElement>().ok()) {
        let _ = field.blur();
    }
}

/// The marks of a case on each scale.
fn marks(drawn: Memo<Option<Drawn>>, results: usize, own: impl Fn(&Drawn) -> Option<(Line, Which)> + Copy + Send + Sync + 'static) -> impl IntoView {
    (0..results).map(|at| {
        let mark = Memo::new(move |_| drawn.with(|drawn| {
            let drawn = drawn.as_ref()?;
            let scale = (*drawn.scales.get(at)?)?;
            let (line, which) = own(drawn)?;
            let shown = line.results.get(at)?.clone();
            let band = answers::spreads(drawn, &which).and_then(|spreads| spreads.get(at)).filter(|spread| spread.moves()).and_then(|spread| spread.most())
                .map(|[low, high]| (scale.place(low.0), scale.place(high.0), format!("8 times in 10 between {} and {}", low.1, high.1)));
            let now = drawn.now.results.get(at)?.number.map(|now| scale.place(now));
            Some((shown.number.map(|value| scale.place(value)), now, shown.why.unwrap_or(shown.text), band))
        }));
        view! {
            <div class="dna-whatif-scale">
                {rules(drawn, at)}
                {move || mark.get().and_then(|mark| mark.3).map(|(low, high, said)| view! {
                    <i class="dna-whatif-band" data-what-if="band" role="img" aria-label=said.clone() title=said style:left=percent(low) style:width=percent(high - low)></i>
                })}
                {move || mark.get().map(|(place, now, text, band)| match place {
                    Some(place) => {
                        let from = now.unwrap_or(place);
                        // The text stands outside the band, on the side away from now.
                        let left = place < from;
                        let beside = band.map_or(place, |(low, high, _)| if left { low.min(place) } else { high.max(place) });
                        view! {
                            <i class="dna-whatif-way" aria-hidden="true" style:left=percent(place.min(from)) style:width=percent((place - from).abs())></i>
                            <b class="dna-whatif-mark" aria-hidden="true" style:left=percent(place)></b>
                            <span class=format!("dna-whatif-text {}", side(left)) style:left=percent(beside)>{text}</span>
                        }.into_any()
                    }
                    None => view! { <span class="dna-whatif-text after free" style:left="4%">{text}</span> }.into_any(),
                })}
            </div>
        }
    }).collect_view()
}

fn told_changes(changes: Vec<(String, String)>) -> impl IntoView {
    changes.into_iter().map(|(name, value)| view! { <span>{name}" "<b>{value}</b></span> }).collect_view()
}

/// The worksheet as it is, or a saved case.
fn line(session: Session, state: State, reading: Reading, results: usize, case: Option<usize>) -> impl IntoView {
    let own = move |drawn: &Drawn| match case {
        Some(case) => drawn.cases.get(case).map(|line| (line.clone(), Which::Case(line.name.clone().unwrap_or_default()))),
        None => Some((drawn.now.clone(), Which::Now)),
    };
    let line = Memo::new(move |_| reading.drawn.with(|drawn| drawn.as_ref().and_then(own)).map(|(line, _)| line));
    let name = Memo::new(move |_| line.with(|line| line.as_ref().and_then(|line| line.name.clone())));
    let chosen = Memo::new(move |_| state.case.get() == name.get() && state.trial.with(|trial| trial.is_empty()));
    view! {
        <div class="dna-whatif-line" class:chosen=move || chosen.get() data-what-if-case=move || name.get().unwrap_or_default()>
            <button type="button" class="dna-whatif-name" aria-pressed=move || chosen.get().to_string() on:click=move |_| state.go(name.get_untracked())>
                {move || name.get().unwrap_or_else(|| "Now".into())}
            </button>
            <small class="dna-whatif-changes">
                {move || match line.with(|line| line.as_ref().map(|line| line.changes.clone())) {
                    _ if case.is_none() => view! { "the worksheet" }.into_any(),
                    Some(changes) if !changes.is_empty() => told_changes(changes).into_any(),
                    _ => view! { "same as the worksheet" }.into_any(),
                }}
            </small>
            {move || (case.is_some() && chosen.get() && edits::writable(session)).then(|| acts::of_case(session, state, reading, name.into()))}
        </div>
        {marks(reading.drawn, results, own)}
    }
}

/// What the person tries, until they keep it, enter it or let it go.
fn trial(session: Session, state: State, reading: Reading, results: Memo<Vec<crate::reading::Called>>) -> impl IntoView {
    let own = move |drawn: &Drawn| drawn.trial.clone().map(|line| (line, Which::Trial));
    let trying = Memo::new(move |_| state.trial.with(|trial| !trial.is_empty()));
    let line = Memo::new(move |_| reading.drawn.with(|drawn| drawn.as_ref().and_then(own)).map(|(line, _)| line));
    view! {
        // The row stands there before anything is tried, so that nothing moves under the hand that drags.
        <div class="dna-whatif-line trial" class:chosen=move || trying.get() data-what-if-case=move || if trying.get() { "trial" } else { "none" }>
            <span class="dna-whatif-name">{move || state.case.get().filter(|_| trying.get()).map_or_else(|| "You try".into(), |case| format!("{case}, changed"))}</span>
            <small class="dna-whatif-changes">{move || if trying.get() {
                line.get().map(|line| told_changes(line.changes)).into_any()
            } else {
                "drag a curve or a slider. No cell changes.".into_any()
            }}</small>
            <Show when=move || trying.get() && edits::writable(session)>
                {acts::of_trial(session, state, reading)}
            </Show>
        </div>
        {move || marks(reading.drawn, results.with(Vec::len), own)}
    }
}

/// What a curve needs to be drawn.
#[derive(Clone, PartialEq)]
struct Drawing {
    input: Input,
    curve: Curve,
    scale: Option<Scale>,
    target: Option<f64>,
    at: Shown,
    here: Shown,
    /// Where the input alone meets the target.
    turns: Vec<(f64, String)>,
}

fn row(session: Session, state: State, reading: Reading, results: Memo<Vec<crate::reading::Called>>, at: Key) -> impl IntoView {
    let drawn = reading.drawn;
    let place = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref()?.about.inputs.iter().position(|input| input.at == at)));
    let input = Memo::new(move |before: Option<&Option<Input>>| {
        drawn.with(|drawn| drawn.as_ref()?.about.inputs.get(place.get()?).cloned()).or_else(|| before.cloned().flatten())
    });
    let shown = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref()?.at.get(place.get()?).cloned()).unwrap_or_default());
    // The texts of the input's own low and high value.
    let ends = Memo::new(move |_| drawn.with(|drawn| {
        let curve = drawn.as_ref()?.curves.get(place.get()?)?.first()?;
        Some((curve.0.first()?.1.text.clone(), curve.0.last()?.1.text.clone()))
    }).unwrap_or_default());
    // The mark is where the person holds it, also before the engine has answered.
    let held = Memo::new(move |_| state.trial.with(|trial| trial.get(&at).copied()).or(shown.get().number));
    let cases = Memo::new(move |_| drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        Some(drawn.about.cases.iter().filter_map(|case| {
            let value = case.values.iter().find(|(own, _)| *own == at)?;
            let calc_skin::RawValue::Number { bits } = value.1 else { return None };
            Some((case.name.clone(), f64::from_bits(bits)))
        }).collect::<Vec<_>>())
    }).unwrap_or_default());
    let unsure = Memo::new(move |_| reading.ranges.with(|ranges| ranges.as_ref().is_some_and(|ranges| ranges.of(at).is_some())));
    let ranged = Memo::new(move |_| reading.ranges.with(|ranges| ranges.as_ref().is_some_and(|ranges| ranges.table.is_some())));
    let paired = Memo::new(move |_| state.pair.with(|pair| pair.contains(&at)));
    let tried = move |value: f64| if let Some(input) = input.get_untracked() {
        state.try_value(at, model::pointed(&input, value));
    };
    let range = move |low: bool, text: String| {
        let Some(input) = input.get_untracked() else { return };
        if let Some((table, own)) = reading.ranges.get_untracked().and_then(|table| table.of(at).cloned().map(|own| (table, own))) {
            return told(session, limit(&input, low, &text, &own).and_then(|value| {
                ranges::set(session, &table, at, &[(if low { Side::Low } else { Side::High }, Some(value))])
            }));
        }
        if text.trim().is_empty() {
            return state.set(session, |setting| { setting.ranges.remove(&at); });
        }
        let Some(value) = model::typed_for(&input.text, &text) else { return told(session, Err(format!("{text} is not a number."))) };
        let (from, to) = if low { (value, input.high) } else { (input.low, value) };
        if from >= to {
            return told(session, Err("The low value must be below the high value.".into()));
        }
        state.set(session, |setting| { setting.ranges.insert(at, (from, to)); });
    };
    let label = move || input.with(|input| input.as_ref().map(|input| input.label.clone()).unwrap_or_default());
    let step = move || input.with(|input| input.as_ref().map(|input| if model::steps_whole(input) { "1".to_owned() } else { ((input.high - input.low) / 100.0).to_string() }));
    view! {
        <div class="dna-whatif-input" data-what-if-input=address(at) class:paired=move || paired.get()>
            <button type="button" class="dna-whatif-name" title=format!("Select {}", address(at)) on:click=move |_| session.select_cell(at)>{label}</button>
            <strong>{move || shown.get().text}</strong>
            <small>{move || input.with(|input| input.as_ref().and_then(|input| (input.text != shown.get().text).then(|| format!("now {}", input.text))))}</small>
            <div class="dna-whatif-track">
                <span class="dna-whatif-ticks" aria-hidden="true">
                    {move || input.get().map(|input| cases.get().into_iter().filter(|(_, value)| (input.low..=input.high).contains(value)).map(|(name, value)| {
                        let chosen = state.case.get().as_ref() == Some(&name);
                        view! { <i class:chosen=chosen title=name style:left=percent((value - input.low) / (input.high - input.low) * 100.0)></i> }
                    }).collect_view())}
                </span>
                <input type="range" data-what-if="value" aria-label=label
                    min=move || input.with(|input| input.as_ref().map(|input| input.low.to_string()))
                    max=move || input.with(|input| input.as_ref().map(|input| input.high.to_string()))
                    step="any" data-step=step
                    prop:value=move || held.get().map(|held| held.to_string()).unwrap_or_default()
                    aria-valuetext=move || shown.get().text
                    on:pointerdown=move |_| state.dragging.set(true)
                    on:change=move |_| state.dragging.set(false)
                    on:pointerup=move |_| state.dragging.set(false)
                    on:keydown=move |event: web_sys::KeyboardEvent| {
                        let way = match event.key().as_str() { "ArrowLeft" | "ArrowDown" => -1.0, "ArrowRight" | "ArrowUp" => 1.0, _ => return };
                        event.stop_propagation();
                        event.prevent_default();
                        if let (Some(input), Some(held)) = (input.get_untracked(), held.get_untracked()) {
                            let step = if model::steps_whole(&input) { 1.0 } else { (input.high - input.low) / 50.0 };
                            tried(held + way * step);
                        }
                    }
                    on:input=move |event| if let Ok(value) = event_target_value(&event).parse() { tried(value) } />
                <input type="text" inputmode="decimal" class="dna-whatif-low" data-what-if="low" aria-label=move || format!("Lowest {}", label())
                    title="The lowest value to try. Leave it empty for a tenth less than now." prop:value=move || ends.get().0 on:keydown=keys
                    on:change=move |event| range(true, event_target_value(&event)) />
                <span class="dna-whatif-ways">
                {move || (ranged.get() && edits::writable(session)).then(|| view! {
                    <button type="button" class="dna-whatif-pair" aria-pressed=move || unsure.get().to_string() data-what-if="unsure"
                        title="Not sure of this input: it moves between its low and its high value in the runs" on:click=move |_| unsure_or_not(session, reading, at)>"Unsure"</button>
                })}
                <button type="button" class="dna-whatif-pair" aria-pressed=move || paired.get().to_string() data-what-if="pair"
                    title="Choose two inputs to see how they work together" on:click=move |_| state.pair_with(at)>"Pair"</button>
                </span>
                <input type="text" inputmode="decimal" class="dna-whatif-high" data-what-if="high" aria-label=move || format!("Highest {}", label())
                    title="The highest value to try. Leave it empty for a tenth more than now." prop:value=move || ends.get().1 on:keydown=keys
                    on:change=move |event| range(false, event_target_value(&event)) />
            </div>
        </div>
        {move || (0..results.with(Vec::len)).map(|result| {
            let drawing = Memo::new(move |_| drawn.with(|drawn| {
                let (drawn, place) = (drawn.as_ref()?, place.get()?);
                Some(Drawing {
                    input: drawn.about.inputs.get(place)?.clone(), curve: drawn.curves.get(place)?.get(result)?.clone(),
                    scale: *drawn.scales.get(result)?, target: *drawn.about.targets.get(result)?,
                    at: drawn.at.get(place)?.clone(), here: drawn.here.get(result)?.clone(),
                    turns: answers::turn(drawn, place, result),
                })
            }));
            let point = move |event: &web_sys::PointerEvent| {
                let Some(panel) = event.current_target().and_then(|panel| panel.dyn_into::<web_sys::Element>().ok()) else { return };
                let room = panel.get_bounding_client_rect();
                let part = (88.0 - (f64::from(event.client_y()) - room.top()) / room.height() * 100.0) / 76.0;
                if let Some(input) = input.get_untracked() {
                    tried(input.low + (input.high - input.low) * part.clamp(0.0, 1.0));
                }
            };
            view! {
                <div class="dna-whatif-curve" data-what-if="curve"
                    on:pointerdown=move |event| {
                        if event.button() != 0 { return; }
                        if let Some(panel) = event.current_target().and_then(|panel| panel.dyn_into::<web_sys::Element>().ok()) {
                            let _ = panel.set_pointer_capture(event.pointer_id());
                        }
                        state.dragging.set(true);
                        point(&event);
                    }
                    on:pointermove=move |event| if state.dragging.get_untracked() && event.buttons() & 1 == 1 { point(&event) }
                    on:pointerup=move |_| state.dragging.set(false)
                    on:pointercancel=move |_| state.dragging.set(false)>
                    {rules(drawn, result)}
                    {move || drawing.get().map(|drawing| curve(state, at, drawing))}
                </div>
            }
        }).collect_view()}
    }
}

fn curve(state: State, at: Key, drawing: Drawing) -> impl IntoView {
    let Drawing { input, curve, scale, target, at: held, here, turns } = drawing;
    let Some(scale) = scale else {
        let text = curve.0.first().map(|(_, _, shown)| shown.text.clone()).unwrap_or_default();
        return view! { <span class="dna-whatif-text after" style:left="4%" style:top="50%">{text}</span> }.into_any();
    };
    let along = |points: &[(f64, f64)]| points.iter().map(|(value, result)| format!("{:.3} {:.3}", scale.place(*result), height(&input, *value))).collect::<Vec<_>>();
    // Between the curve and what the result is in this state: the bar of a tornado, with the way there as its edge.
    let mut sides = [String::new(), String::new()];
    for part in here.number.map(|level| curve.parts().iter().map(|part| Curve::sides(part, level)).collect::<Vec<_>>()).unwrap_or_default() {
        for (side, points) in sides.iter_mut().zip(part).filter(|(_, points)| !points.is_empty()) {
            side.push_str(&format!("M{}Z", along(&points).join("L")));
        }
    }
    let [above, below] = sides;
    let path = curve.parts().iter().map(|part| {
        // A part of one value is a point; a line without length and round ends draws it.
        let points = along(part);
        format!("M{}L{}", points[0], points.get(1..).filter(|rest| !rest.is_empty()).map_or_else(|| points[0].clone(), |rest| rest.join("L")))
    }).collect::<String>();
    let still = !curve.moves();
    // The dust of a last digit is no effect worth two labels.
    let hardly = !still && curve.parts().len() == 1 && curve.reach().is_some_and(|(low, high)| high - low < (scale.high - scale.low) * 1e-4)
        && curve.0.iter().all(|(_, _, shown)| shown.number.is_some());
    let end = |own: Option<&(f64, Shown, Shown)>, other: usize| {
        let (value, text, result) = own?;
        let (place, other) = (scale.place(result.number?), scale.place(curve.tips()?[other].1));
        Some(view! {
            <span class=format!("dna-whatif-end {}", side(place < other)) style:left=percent(place) style:top=percent(height(&input, *value))>{text.text.clone()}</span>
        })
    };
    // Where there is no number, the first text says why.
    let faults = curve.0.windows(2).filter(|pair| pair[0].2.number.is_some() && pair[1].2.number.is_none())
        .map(|pair| (&pair[0], &pair[1])).chain(curve.0.first().filter(|first| first.2.number.is_none()).map(|first| (first, first))).take(2)
        .map(|(before, first)| {
            let place = before.2.number.map_or(50.0, |number| scale.place(number));
            view! { <span class=format!("dna-whatif-fault {}", side(false)) style:left=percent(place) style:top=percent(height(&input, first.0))>{first.2.text.clone()}</span> }
        }).collect_view();
    let turns = turns.into_iter().map(|(value, text)| {
        let place = target.map_or(50.0, |target| scale.place(target));
        let said = if text.contains(" to ") {
            format!("The target lies between two steps of {}: {text}. Try the nearer one", input.label)
        } else {
            format!("Try {} at {text}, where the target is met", input.label)
        };
        view! {
            <button type="button" class=format!("dna-whatif-turn {}", side(false)) style:left=percent(place) style:top=percent(height(&input, value))
                title=said.clone() aria-label=said data-what-if="turn"
                on:pointerdown=|event| event.stop_propagation() on:click=move |_| state.try_value(at, value)>{text}</button>
        }
    }).collect_view();
    let reach = format!(
        "{} from {} to {}: from {} to {}", input.label,
        curve.0.first().map(|end| end.1.text.as_str()).unwrap_or_default(), curve.0.last().map(|end| end.1.text.as_str()).unwrap_or_default(),
        curve.0.first().map(|end| end.2.text.as_str()).unwrap_or_default(), curve.0.last().map(|end| end.2.text.as_str()).unwrap_or_default(),
    );
    view! {
        <svg viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label=reach class:still=still>
            <path class="above" d=above></path>
            <path class="below" d=below></path>
            <path class="way" d=path></path>
        </svg>
        {(!still && !hardly).then(|| view! { {end(curve.0.first(), 1)} {end(curve.0.last(), 0)} })}
        {((still || hardly) && curve.tips().is_some()).then(|| view! { <span class="dna-whatif-end after" style:left=percent(curve.reach().map_or(50.0, |reach| scale.place(reach.0))) style:top="50%">{if still { "no effect" } else { "almost no effect" }}</span> })}
        {faults}
        {turns}
        {held.number.zip(here.number).map(|(value, result)| view! {
            <b class="dna-whatif-mark" aria-hidden="true" style:left=percent(scale.place(result)) style:top=percent(height(&input, value))></b>
        })}
    }.into_any()
}

/// A lowest or highest value typed for an input of the table of ranges.
pub(crate) fn limit(input: &Input, low: bool, text: &str, own: &ranges::Unsure) -> Result<f64, String> {
    let value = model::typed_for(&input.text, text).ok_or_else(|| format!("{text} is not a number."))?;
    match low {
        true if value > own.likely || value >= own.high => Err("The low value must be below the most likely value.".into()),
        false if value < own.likely || value <= own.low => Err("The high value must be above the most likely value.".into()),
        _ => Ok(value),
    }
}

/// Puts an input in the table of ranges, or takes it out.
pub(crate) fn unsure_or_not(session: Session, reading: Reading, at: Key) {
    let Some(ranges) = reading.ranges.get_untracked() else { return };
    let input = reading.offer.with_untracked(|offer| offer.as_ref().and_then(|offer| offer.inputs.iter().find(|input| input.at == at).cloned()));
    told(session, match input {
        _ if ranges.of(at).is_some() => ranges::remove(session, &ranges, at),
        Some(input) => ranges::add(session, &ranges, &input),
        None => Err("This cell holds no number.".into()),
    });
}

/// How wide a dot is, in points.
const PILE: f64 = 7.6;

/// All runs of the state that the picture has: for each result fifty dots, each as likely as another.
/// How sure, before any input has a range.
fn unranged(session: Session, reading: Reading) -> impl IntoView {
    let writable = edits::writable(session);
    let table = move || reading.ranges.with(|ranges| ranges.as_ref().is_some_and(|ranges| ranges.table.is_some()));
    view! {
        <h3 class="dna-whatif-part" data-what-if-part="sure">
            "How sure?"
            <small>{move || if table() || !writable { "No input has a range." } else { "Say how far each input may be off, and see how far that takes the results. " }}</small>
            {move || (writable && !table()).then(|| view! {
                <button type="button" data-what-if="unsure-all" title="It makes an ordinary table on a new worksheet, Uncertainty. Then the workbook is calculated some hundred times."
                    on:click=move |_| told(session, ranges::make(session, reading.ranges.get_untracked().as_ref(), reading.plan.with_untracked(|plan| plan.as_ref().map(|plan| plan.inputs.clone())).unwrap_or_default()))>"Give each input a range"</button>
            })}
        </h3>
    }
}

fn dots(state: State, reading: Reading, results: Memo<Vec<crate::reading::Called>>) -> impl IntoView {
    let drawn = reading.drawn;
    let name = move || drawn.with(|drawn| drawn.as_ref().map(answers::unsure)).map_or_else(String::new, |which| match which {
        Which::Now => "with the values of the worksheet".into(), Which::Case(name) => format!("in the case {name}"), Which::Trial => "with the values you try".into(),
    });
    view! {
        <h3 class="dna-whatif-part" data-what-if-part="sure">
            "How sure?"
            <small>{format!("Each dot is one of {} futures that are equally likely, ", sure::DOTS)}{name}". Choose one to see how it comes about."</small>
        </h3>
        <div class="dna-whatif-line">
            <small>{move || reading.runs.refused.get()}</small>
        </div>
        {move || (0..results.with(Vec::len)).map(|at| {
            let column = NodeRef::<leptos::html::Div>::new();
            let size = dna_kit::pane_form::watched(column);
            // In parts of the scale. A dot covers no other, so each can be pressed.
            let wide = Memo::new(move |_| (PILE * 100.0 / size.get().0.max(PILE)).clamp(1.0, 10.0));
            let piled = Memo::new(move |_| drawn.with(|drawn| {
                let drawn = drawn.as_ref()?;
                let scale = (*drawn.scales.get(at)?)?;
                let spread = answers::spreads(drawn, &answers::unsure(drawn))?.get(at)?;
                let dots = spread.dots();
                let places: Vec<f64> = dots.iter().map(|dot| scale.place(dot.0)).collect();
                let target = drawn.about.targets.get(at).copied().flatten();
                let all = dots.iter().zip(sure::piles(&places, wide.get())).map(|(dot, (place, up))| (place, up, dot.1.clone(), dot.2, target.is_some_and(|target| dot.0 < target))).collect::<Vec<_>>();
                let missing = sure::DOTS - dots.len();
                let share = target.and_then(|target| spread.reaching(target)).map(|share| (scale.place(target.unwrap_or_default()), share));
                Some((all, share, spread.moves(), missing))
            }));
            view! {
                <div class="dna-whatif-scale dna-whatif-dots" data-what-if="dots" node_ref=column>
                    {rules(drawn, at)}
                    {move || piled.get().map(|(all, share, moves, missing)| {
                        if !moves {
                            return view! { <span class="dna-whatif-text after" style:left="4%">"does not follow the unsure inputs"</span> }.into_any();
                        }
                        // A high pile gets lower steps, so that it stays in its row.
                        let step = 90.0 / all.iter().map(|dot| dot.1 + 1).max().unwrap_or(1).max(9) as f64;
                        view! {
                            {all.into_iter().map(|(place, up, text, run, short)| view! {
                                <button type="button" tabindex="-1" class="dna-whatif-dot" class:short=short style:left=percent(place) style:bottom=percent(up as f64 * step)
                                    title=format!("{text}: try the values of this future") aria-label=text.clone() on:click=move |_| visit(state, drawn, run)></button>
                            }).collect_view()}
                            {(missing > 0).then(|| view! { <span class="dna-whatif-text after" data-what-if="no-number" style:left="1%">{format!("{missing} of {} gave no number", sure::DOTS)}</span> })}
                            {share.map(|(place, share)| view! {
                                <span class="dna-whatif-share after" style:left=percent(place)>{format!("{share} of 100")}</span>
                                <span class="dna-whatif-share before" style:left=percent(place)>{format!("{} of 100", 100 - share)}</span>
                            })}
                        }.into_any()
                    })}
                </div>
            }
        }).collect_view()}
    }
}

/// Tries the values that the inputs have in one run, on top of what the picture has.
fn visit(state: State, drawn: Memo<Option<Drawn>>, run: usize) {
    let values = drawn.with_untracked(|drawn| {
        let drawn = drawn.as_ref()?;
        let set: Vec<Key> = drawn.about.cases.iter().filter(|case| Some(&case.name) == drawn.about.case.as_ref()).flat_map(|case| case.values.iter().map(|(at, _)| *at)).collect();
        Some(drawn.sure.as_ref()?.run(run).into_iter().filter(|(at, _)| !set.contains(at)).collect::<Vec<_>>())
    });
    // Dots of the worksheet or of the case know nothing of the values tried, so one of them comes whole.
    let whole = drawn.with_untracked(|drawn| drawn.as_ref().is_some_and(|drawn| answers::unsure(drawn) != Which::Trial));
    if let Some(values) = values {
        if whole {
            state.trial.set(values.iter().copied().collect());
            state.called.update_value(std::collections::BTreeMap::clear);
            state.future.set(values);
            return;
        }
        // Values that the person set stay. Those of the future chosen before go.
        let before = state.future.get_untracked();
        state.trial.update(|trial| {
            for (at, value) in before {
                if trial.get(&at) == Some(&value) {
                    trial.remove(&at);
                }
            }
            for (at, value) in &values {
                trial.entry(*at).or_insert(*value);
            }
        });
        state.future.set(values);
    }
}
