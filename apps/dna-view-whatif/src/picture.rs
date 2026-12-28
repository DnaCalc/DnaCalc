//! The picture: a column for each result with one scale from top to bottom. The cases are marks on that scale; under
//! them each input has a row, and in it a curve for each result that runs from the input's low value at the bottom to
//! its high value at the top. How wide a curve is, is how much the input matters.

use crate::edits;
use crate::field;
use crate::model::{self, Curve, ENDS, Input, Scale, Shown};
use crate::reading::{Drawn, Line, Reading, address};
use crate::state::State;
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

pub(crate) fn page(session: Session, state: State, reading: Reading) -> impl IntoView {
    let drawn = reading.drawn;
    let results = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().map(|drawn| drawn.about.results.clone())).unwrap_or_default());
    let inputs = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().map(|drawn| drawn.about.inputs.iter().map(|input| input.at).collect::<Vec<_>>())).unwrap_or_default());
    let cases = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().map(|drawn| drawn.cases.len())).unwrap_or_default());
    view! {
        <div class="dna-whatif-picture" data-results=move || results.with(Vec::len).to_string() aria-busy=move || state.dragging.get().then_some("true")>
            {move || results.get().into_iter().enumerate().map(|(at, result)| view! {
                {(at == 0).then(|| view! { <div class="dna-whatif-corner"></div> })}
                {head(session, state, drawn, at, result.at, result.label)}
            }).collect_view()}
            <h3 class="dna-whatif-part">"Cases"</h3>
            {move || line(session, state, reading, results.with(Vec::len), None)}
            {move || (0..cases.get()).map(|case| line(session, state, reading, results.with(Vec::len), Some(case))).collect_view()}
            {trial(session, state, reading, results)}
            {field::page(state, drawn, results)}
            <h3 class="dna-whatif-part">
                "Inputs"
                <small>
                    "Each curve goes from the input's low value at the bottom to its high value at the top. The wider it is, the more the input matters. "
                    <span class="dna-whatif-key"><i class="above"></i>"the result goes up"</span>
                    <span class="dna-whatif-key"><i class="below"></i>"it goes down"</span>
                </small>
            </h3>
            <For each=move || inputs.get() key=|at| *at children=move |at| row(session, state, drawn, results, at) />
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
        match (text.trim().is_empty(), model::typed(&text)) {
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
                    prop:value=move || target.get().map(|target| target.to_string()).unwrap_or_default()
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
fn marks(drawn: Memo<Option<Drawn>>, results: usize, own: impl Fn(&Drawn) -> Option<Line> + Copy + Send + Sync + 'static) -> impl IntoView {
    (0..results).map(|at| {
        let mark = Memo::new(move |_| drawn.with(|drawn| {
            let drawn = drawn.as_ref()?;
            let scale = (*drawn.scales.get(at)?)?;
            let shown = own(drawn)?.results.get(at)?.clone();
            let now = drawn.now.results.get(at)?.number.map(|now| scale.place(now));
            Some((shown.number.map(|value| scale.place(value)), now, shown.text))
        }));
        view! {
            <div class="dna-whatif-scale">
                {rules(drawn, at)}
                {move || mark.get().map(|(place, now, text)| match place {
                    Some(place) => {
                        let from = now.unwrap_or(place);
                        view! {
                            <i class="dna-whatif-way" aria-hidden="true" style:left=percent(place.min(from)) style:width=percent((place - from).abs())></i>
                            <b class="dna-whatif-mark" aria-hidden="true" style:left=percent(place)></b>
                            <span class=format!("dna-whatif-text {}", side(place < from)) style:left=percent(place)>{text}</span>
                        }.into_any()
                    }
                    None => view! { <span class="dna-whatif-text after" style:left="4%">{text}</span> }.into_any(),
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
    let own = move |drawn: &Drawn| match case { Some(case) => drawn.cases.get(case).cloned(), None => Some(drawn.now.clone()) };
    let line = Memo::new(move |_| reading.drawn.with(|drawn| drawn.as_ref().and_then(own)));
    let name = Memo::new(move |_| line.with(|line| line.as_ref().and_then(|line| line.name.clone())));
    let chosen = Memo::new(move |_| state.case.get() == name.get() && state.trial.with(|trial| trial.is_empty()));
    let act = move |act: fn(Session, State, &crate::reading::Case) -> Result<(), String>| {
        let found = reading.cases.with_untracked(|cases| cases.iter().find(|case| Some(&case.name) == name.get_untracked().as_ref()).cloned());
        if let Some(found) = found {
            told(session, act(session, state, &found));
        }
    };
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
            {move || (case.is_some() && chosen.get() && edits::writable(session)).then(|| view! {
                <span class="dna-whatif-acts">
                    <button type="button" data-what-if="enter" title="Put these values in the cells of the worksheet. Undo takes them back." on:click=move |_| act(|session, state, case| edits::enter_case(session, state, &case.name, &case.values))>"Enter in cells"</button>
                    <button type="button" data-what-if="delete" on:click=move |_| act(edits::remove)>"Delete"</button>
                </span>
            })}
        </div>
        {marks(reading.drawn, results, own)}
    }
}

/// What the person tries, until they keep it, enter it or let it go.
fn trial(session: Session, state: State, reading: Reading, results: Memo<Vec<crate::reading::Called>>) -> impl IntoView {
    let own = move |drawn: &Drawn| drawn.trial.clone();
    let trying = Memo::new(move |_| state.trial.with(|trial| !trial.is_empty()));
    let line = Memo::new(move |_| reading.drawn.with(|drawn| drawn.as_ref().and_then(own)));
    let name = RwSignal::new(String::new());
    let field = NodeRef::<leptos::html::Input>::new();
    let values = move || {
        let mut values = reading.cases.with_untracked(|cases| cases.iter().find(|case| Some(&case.name) == state.case.get_untracked().as_ref()).map(|case| case.values.clone())).unwrap_or_default();
        for (at, value) in state.trial.get_untracked() {
            values.retain(|(own, _)| *own != at);
            values.push((at, crate::asking::number(value)));
        }
        values
    };
    let keep = move || told(session, edits::keep(session, state, &name.get_untracked(), &values(), &reading.cases.get_untracked()));
    Effect::new(move |_| if state.naming.get() {
        let cases = reading.cases.get_untracked();
        let free = (1..).map(|number| format!("Case {number}")).find(|name| !cases.iter().any(|case| case.name.eq_ignore_ascii_case(name)));
        name.set(state.case.get_untracked().or(free).unwrap_or_default());
        if let Some(field) = field.get() {
            let _ = field.focus();
            field.select();
        }
    });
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
                {view! {
                    <span class="dna-whatif-acts">
                        {move || if state.naming.get() { view! {
                            <input type="text" data-what-if="name" aria-label="Name of the case" node_ref=field prop:value=move || name.get()
                                on:input=move |event| name.set(event_target_value(&event))
                                on:keydown=move |event| match event.key().as_str() {
                                    "Escape" => {}
                                    "Enter" => { event.stop_propagation(); event.prevent_default(); keep(); }
                                    _ => event.stop_propagation(),
                                } />
                            <button type="button" data-what-if="save" on:click=move |_| keep()>"Save"</button>
                        }.into_any() } else { view! {
                            <button type="button" data-what-if="keep" title="Save these values as an Excel scenario (K)" on:click=move |_| state.naming.set(true)>"Keep"</button>
                            <button type="button" data-what-if="enter" title="Put these values in the cells of the worksheet. Undo takes them back." on:click=move |_| told(session, edits::enter_case(session, state, "the values tried", &values()))>"Enter in cells"</button>
                            <button type="button" data-what-if="drop" title="Let these values go (Esc)" on:click=move |_| state.go(state.case.get_untracked())>"Drop"</button>
                        }.into_any() }}
                    </span>
                }}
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
}

fn row(session: Session, state: State, drawn: Memo<Option<Drawn>>, results: Memo<Vec<crate::reading::Called>>, at: Key) -> impl IntoView {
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
    let paired = Memo::new(move |_| state.pair.with(|pair| pair.contains(&at)));
    let tried = move |value: f64| if let Some(input) = input.get_untracked() {
        state.try_value(at, model::pointed(&input, value));
    };
    let range = move |low: bool, text: String| {
        let Some(input) = input.get_untracked() else { return };
        if text.trim().is_empty() {
            return state.set(session, |setting| { setting.ranges.remove(&at); });
        }
        let Some(value) = model::typed(&text) else { return told(session, Err(format!("{text} is not a number."))) };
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
                <button type="button" class="dna-whatif-pair" aria-pressed=move || paired.get().to_string() data-what-if="pair"
                    title="Choose two inputs to see how they work together" on:click=move |_| state.pair_with(at)>"Pair"</button>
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
    let Drawing { input, curve, scale, target, at: held, here } = drawing;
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
    let turns = target.map(|target| curve.turns(target).into_iter().take(4).map(|[(value, text, result), (next, beyond, _)]| {
        let (value, place) = (*value, scale.place(target));
        // Whole steps can pass the target without meeting it.
        let met = !model::steps_whole(&input) || (next - value).abs() > 1.0
            || result.number.is_some_and(|result| (result - target).abs() <= (scale.high - scale.low) * 1e-6);
        let text = if met { text.text.clone() } else {
            let (low, high) = if *next > value { (text, beyond) } else { (beyond, text) };
            format!("{} to {}", low.text, high.text)
        };
        let said = if met { format!("Try {} at {text}, where the target is met", input.label) } else {
            format!("The target lies between two steps of {}: {text}. Try the nearer one", input.label)
        };
        view! {
            <button type="button" class=format!("dna-whatif-turn {}", side(false)) style:left=percent(place) style:top=percent(height(&input, value))
                title=said.clone() aria-label=said data-what-if="turn"
                on:pointerdown=|event| event.stop_propagation() on:click=move |_| state.try_value(at, value)>{text}</button>
        }
    }).collect_view());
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
        {(still || hardly).then(|| view! { <span class="dna-whatif-end after" style:left=percent(curve.reach().map_or(50.0, |reach| scale.place(reach.0))) style:top="50%">{if still { "no effect" } else { "almost no effect" }}</span> })}
        {faults}
        {turns}
        {held.number.zip(here.number).map(|(value, result)| view! {
            <b class="dna-whatif-mark" aria-hidden="true" style:left=percent(scale.place(result)) style:top=percent(height(&input, value))></b>
        })}
    }.into_any()
}
