//! The table: the cases beside each other in exact numbers, then each of the other questions with its answer. It
//! shows the same what-if model as the picture, so a value typed here moves the mark there.

use crate::acts;
use crate::answers::{self, Question};
use crate::asking::number;
use crate::edits;
use crate::model::{self, Input, Shown};
use crate::picture::{keys, limit, unsure_or_not};
use crate::questions;
use crate::ranges::{self, Ranges, Side};
use crate::reading::{Drawn, Line, Reading, address};
use crate::state::State;
use crate::sure::Which;
use calc_skin::grid::Key;
use dna_kit::Session;
use dna_kit::changes::told;
use leptos::prelude::*;

type Picture = Memo<Option<Drawn>>;

/// Where each question that has an answer stands.
const PARTS: [(Question, &str); 4] = [
    (Question::Act, "[data-what-if-question=act]"), (Question::Matters, "[data-what-if-question=matters]"),
    (Question::Takes, "[data-what-if-question=takes]"), (Question::Sure, "[data-what-if-question=sure]"),
];

/// `beside`: the picture stands next to it, with the buttons for a case.
pub(crate) fn page(session: Session, state: State, reading: Reading, beside: bool) -> impl IntoView {
    let root = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| if let Some(question) = state.question.get() {
        questions::show(root.get_untracked().map(Into::into), &format!("[data-what-if-question={}]", question.id()));
    });
    let look = move |_| if let Some(root) = root.get_untracked() {
        questions::look(state, &root, 40.0, &PARTS);
    };
    view! {
        <div class="dna-whatif-table" data-what-if-table="" node_ref=root on:scroll=look>
            {Question::ALL.into_iter().enumerate().map(|(at, question)| {
                let answer = Memo::new(move |_| reading.drawn.with(|drawn| drawn.as_ref().map(|drawn| answers::answer(question, drawn, reading.ranged.get()))).unwrap_or_default());
                let chosen = move || state.question.get() == Some(question);
                view! {
                    <section class="dna-whatif-question" class:chosen=chosen data-what-if-question=question.id()>
                        <h3>
                            <button type="button" aria-pressed=move || chosen().to_string() disabled=question == Question::Best
                                on:click=move |_| if chosen() { state.question.set(None) } else { state.ask(question) }><i aria-hidden="true">{at + 1}</i>{question.asked()}</button>
                        </h3>
                        <p role="status">{answer}</p>
                        {match question {
                            Question::Act => act(session, state, reading, beside).into_any(),
                            Question::Matters => matters(session, reading.drawn).into_any(),
                            Question::Takes => takes(session, state, reading.drawn).into_any(),
                            Question::Sure => sure(session, state, reading).into_any(),
                            Question::Best => ().into_any(),
                        }}
                    </section>
                }
            }).collect_view()}
        </div>
    }
}

/// The name of a cell. A press selects it on the worksheet.
fn cell(session: Session, at: Key, label: String) -> impl IntoView {
    view! { <th scope="row"><button type="button" class="dna-whatif-name" title=format!("Select {}", address(at)) on:click=move |_| session.select_cell(at)>{label}</button></th> }
}

fn lines(drawn: &Drawn) -> Vec<(Which, Line)> {
    std::iter::once((Which::Now, drawn.now.clone()))
        .chain(drawn.cases.iter().map(|line| (Which::Case(line.name.clone().unwrap_or_default()), line.clone()))).collect()
}

/// A line with each case in a column. The last column is for trying.
fn act(session: Session, state: State, reading: Reading, beside: bool) -> impl IntoView {
    let drawn = reading.drawn;
    // The rows and columns stay while their numbers change, so that a field keeps the input.
    let frame = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().map(|drawn| {
        (lines(drawn).into_iter().map(|(which, _)| which).collect::<Vec<_>>(), drawn.cells.clone(), drawn.about.results.clone())
    })));
    let line = move |which: &Which| drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        match which {
            Which::Now => Some(drawn.now.clone()),
            Which::Case(name) => drawn.cases.iter().find(|line| line.name.as_ref() == Some(name)).cloned(),
            Which::Trial => drawn.trial.clone(),
        }
    });
    let trying = Memo::new(move |_| state.trial.with(|trial| !trial.is_empty()));
    let chosen = Memo::new(move |_| state.case.get());
    let writable = edits::writable(session);
    view! {
        <div class="dna-whatif-wide">
            {move || frame.get().map(|(columns, inputs, results)| view! {
                <table>
                    <thead><tr>
                        <th scope="col"></th>
                        {columns.iter().map(|which| {
                            let name = match which { Which::Case(name) => Some(name.clone()), _ => None };
                            let (own, go) = (name.clone(), name.clone());
                            view! {
                                <th scope="col" class:chosen=move || !trying.get() && chosen.get() == own>
                                    <button type="button" class="dna-whatif-name" title="Draw the picture around this case" on:click=move |_| state.go(go.clone())>{name.unwrap_or_else(|| "Now".into())}</button>
                                </th>
                            }
                        }).collect_view()}
                        <th scope="col" class="trial" class:chosen=move || trying.get()>"You try"</th>
                    </tr></thead>
                    <tbody>
                        {inputs.into_iter().enumerate().map(|(row, input)| {
                            let (at, label) = (input.at, input.label.clone());
                            let now = Memo::new(move |_| line(&Which::Now).and_then(|line| line.cells.get(row).cloned()).unwrap_or_default());
                            view! {
                                <tr>
                                    {cell(session, at, label.clone())}
                                    {columns.iter().map(|which| {
                                        let own = which.clone();
                                        let shown = Memo::new(move |_| line(&own).and_then(|line| line.cells.get(row).cloned()).unwrap_or_default());
                                        let changed = Memo::new(move |_| shown.get() != now.get());
                                        match which {
                                            Which::Case(name) if writable => {
                                                let (name, said) = (name.clone(), format!("{label} in {name}"));
                                                view! {
                                                    <td class:changed=move || changed.get()><input type="text" inputmode="decimal" aria-label=said prop:value=move || shown.get().text on:keydown=keys
                                                        on:change=move |event| told(session, of_case(session, state, reading, &name, at, &now.get_untracked(), &event_target_value(&event))) /></td>
                                                }.into_any()
                                            }
                                            _ => view! { <td class:changed=move || changed.get() title=move || shown.get().why>{move || shown.get().text}</td> }.into_any(),
                                        }
                                    }).collect_view()}
                                    {tried(session, state, drawn, row, at, label, now)}
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                    <tbody class="results">
                        {results.into_iter().enumerate().map(|(row, result)| view! {
                            <tr>
                                {cell(session, result.at, result.label)}
                                {columns.iter().cloned().chain([Which::Trial]).map(|which| {
                                    let shown = Memo::new(move |_| line(&which).and_then(|line| line.results.get(row).cloned()).unwrap_or_default());
                                    let changed = Memo::new(move |_| line(&Which::Now).is_some_and(|line| line.results.get(row).is_some_and(|now| now != &shown.get())));
                                    view! { <td class:changed=move || changed.get() title=move || shown.get().why>{move || shown.get().text}</td> }
                                }).collect_view()}
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            })}
        </div>
        {(!beside && writable).then(|| move || if trying.get() {
            acts::of_trial(session, state, reading).into_any()
        } else if chosen.get().is_some() {
            acts::of_case(session, state, reading, chosen.into()).into_any()
        } else {
            ().into_any()
        })}
    }
}

/// The field where a person types a value to try. Empty, it is what the case has.
fn tried(session: Session, state: State, drawn: Picture, row: usize, at: Key, label: String, now: Memo<Shown>) -> impl IntoView {
    let set = Memo::new(move |_| state.trial.with(|trial| trial.contains_key(&at)));
    let shown = Memo::new(move |_| if set.get() { drawn.with(|drawn| drawn.as_ref()?.trial.as_ref()?.cells.get(row).cloned()).unwrap_or_default().text } else { String::new() });
    // What it is without a value of its own.
    let base = Memo::new(move |_| drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        let line = drawn.cases.iter().find(|line| line.name.is_some() && line.name == drawn.about.case).unwrap_or(&drawn.now);
        Some(line.cells.get(row)?.text.clone())
    }).unwrap_or_default());
    view! {
        <td class="trial" class:changed=move || set.get()><input type="text" inputmode="decimal" data-what-if-try=address(at) aria-label=format!("{label}, to try")
            placeholder=base prop:value=shown on:keydown=keys
            on:change=move |event| {
                let text = event_target_value(&event);
                match (text.trim().is_empty(), model::typed_for(&now.get_untracked().text, &text)) {
                    (true, _) => state.trial.update(|trial| { trial.remove(&at); }),
                    (_, Some(value)) => state.try_value(at, value),
                    _ => told(session, Err(format!("{text} is not a number."))),
                }
            } /></td>
    }
}

/// Changes one value of a saved case. Without one, the case leaves the cell as the worksheet has it.
fn of_case(session: Session, state: State, reading: Reading, name: &str, at: Key, now: &Shown, text: &str) -> Result<(), String> {
    let cases = reading.cases.get_untracked();
    let case = cases.iter().find(|case| case.name == name).ok_or("This case is not there any more.")?;
    let mut values = case.values.clone();
    values.retain(|(own, _)| *own != at);
    if !text.trim().is_empty() {
        values.push((at, number(model::typed_for(&now.text, text).ok_or_else(|| format!("{text} is not a number."))?)));
    }
    if values.is_empty() {
        return Err("A case needs one value at least. Delete it instead.".into());
    }
    edits::keep(session, state, name, &values, &cases)
}

/// The inputs from the one that moves the results most, with what each does from its lowest to its highest value.
fn matters(session: Session, drawn: Picture) -> impl IntoView {
    let rows = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().map(|drawn| {
        let rows = answers::ranked(drawn).into_iter().map(|at| (&drawn.about.inputs[at], &drawn.curves[at])).map(|(input, curves)| {
            let ends = curves.first().and_then(|curve| curve.0.first().zip(curve.0.last())).map(|(low, high)| format!("{} to {}", model::exact(&low.1), model::exact(&high.1)));
            (input.at, input.label.clone(), ends.unwrap_or_default(), curves.iter().map(|curve| if curve.moves() { answers::moved(curve).unwrap_or_default().trim_start_matches("from ").to_owned() } else if curve.tips().is_none() { curve.0.first().map(|(_, _, shown)| shown.text.clone()).unwrap_or_default() } else { "no effect".into() }).collect::<Vec<_>>())
        }).collect::<Vec<_>>();
        (drawn.about.results.iter().map(|result| result.label.clone()).collect::<Vec<_>>(), rows)
    })));
    view! {
        <div class="dna-whatif-wide">{move || rows.get().map(|(results, rows)| view! {
            <table>
                <thead><tr><th scope="col"></th><th scope="col">"over"</th>{results.into_iter().map(|label| view! { <th scope="col">{label}</th> }).collect_view()}</tr></thead>
                <tbody>{rows.into_iter().map(|(at, label, ends, moves)| view! {
                    <tr>{cell(session, at, label)}<td>{ends}</td>{moves.into_iter().map(|text| view! { <td>{text}</td> }).collect_view()}</tr>
                }).collect_view()}</tbody>
            </table>
        })}</div>
    }
}

/// The target of each result, and the value of each input that alone brings it there.
fn takes(session: Session, state: State, drawn: Picture) -> impl IntoView {
    let results = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().map(|drawn| {
        drawn.about.results.iter().zip(&drawn.now.results).map(|(result, now)| (result.clone(), now.text.clone())).collect::<Vec<_>>()
    })).unwrap_or_default());
    let rows = Memo::new(move |_| drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        let aimed: Vec<usize> = (0..drawn.about.results.len()).filter(|at| drawn.about.targets.get(*at).copied().flatten().is_some()).collect();
        (!aimed.is_empty()).then(|| drawn.about.inputs.iter().enumerate().map(|(input, own)| {
            (own.at, own.label.clone(), (0..drawn.about.results.len()).map(|at| aimed.contains(&at).then(|| answers::turn(drawn, input, at))).collect::<Vec<_>>())
        }).collect::<Vec<_>>())
    }));
    view! {
        <div class="dna-whatif-wide">
            <table>
                <thead>
                    <tr><th scope="col"></th>{move || results.get().into_iter().map(|(result, _)| view! { <th scope="col">{result.label}</th> }).collect_view()}</tr>
                    <tr>
                        <th scope="row">"Target"</th>
                        {move || results.get().into_iter().map(|(result, now)| {
                            let (at, like) = (result.at, now.clone());
                            let target = Memo::new(move |_| state.setting.with(|setting| setting.targets.get(&at).copied()));
                            view! {
                                <td class="target"><input type="text" inputmode="decimal" placeholder=format!("now {now}") data-what-if-target=address(at) aria-label=format!("What {} should come to", result.label)
                                    prop:value=move || target.get().map(|target| answers::said(target, &like)).unwrap_or_default() on:keydown=keys
                                    on:change=move |event| {
                                        let text = event_target_value(&event);
                                        match (text.trim().is_empty(), model::typed_for(&now, &text)) {
                                            (true, _) => state.set(session, |setting| { setting.targets.remove(&at); }),
                                            (_, Some(value)) => state.set(session, |setting| { setting.targets.insert(at, value); }),
                                            _ => told(session, Err(format!("{text} is not a number."))),
                                        }
                                    } /></td>
                            }
                        }).collect_view()}
                    </tr>
                </thead>
                <tbody>{move || rows.get().map(|rows| rows.into_iter().map(|(at, label, ways)| view! {
                    <tr>
                        {cell(session, at, label)}
                        {ways.into_iter().map(|ways| view! { <td>{match ways {
                            None => ().into_any(),
                            Some(ways) if ways.is_empty() => view! { <span class="none">"not in its range"</span> }.into_any(),
                            Some(ways) => ways.into_iter().map(|(value, text)| view! {
                                <button type="button" class="dna-whatif-way-to" data-what-if="turn-to" title="Try this value" on:click=move |_| state.try_value(at, value)>{text}</button>
                            }).collect_view().into_any(),
                        }}</td> }).collect_view()}
                    </tr>
                }).collect_view())}</tbody>
            </table>
        </div>
    }
}

/// Between which values each result lies in 8 of 10 runs, for each case; and the inputs that are not sure.
fn sure(session: Session, state: State, reading: Reading) -> impl IntoView {
    let drawn = reading.drawn;
    let bands = Memo::new(move |_| drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        drawn.sure.as_ref()?;
        let trial = drawn.trial.clone().map(|line| (Which::Trial, line));
        let rows: Vec<_> = lines(drawn).into_iter().chain(trial).filter_map(|(which, _)| {
            let spreads = answers::spreads(drawn, &which)?;
            let name = match which { Which::Now => "Now".into(), Which::Case(name) => name, Which::Trial => "You try".into() };
            Some((name, spreads.iter().enumerate().map(|(at, spread)| {
                let band = spread.most().filter(|_| spread.moves()).map_or_else(|| "does not vary".into(), |[low, high]| format!("{} to {}{}", low.1, high.1, if spread.without > 0 { ", of the runs with a number" } else { "" }));
                (band, drawn.about.targets.get(at).copied().flatten().filter(|_| spread.moves()).and_then(|target| spread.reaching(target)))
            }).collect::<Vec<_>>()))
        }).collect();
        Some((drawn.about.results.iter().map(|result| result.label.clone()).collect::<Vec<_>>(), rows))
    }));
    let writable = edits::writable(session);
    let table = Memo::new(move |_| reading.ranges.with(|ranges| ranges.as_ref().is_some_and(|ranges| ranges.table.is_some())));
    let faults = Memo::new(move |_| {
        reading.runs.refused.get().into_iter().chain(reading.ranges.with(|ranges| ranges.as_ref().map(|ranges| ranges.faults.clone())).unwrap_or_default()).collect::<Vec<_>>()
    });
    view! {
        {move || bands.get().map(|(results, rows)| view! {
            <div class="dna-whatif-wide"><table>
                <thead><tr><th scope="col">"8 times in 10"</th>{results.into_iter().map(|label| view! { <th scope="col">{label}</th> }).collect_view()}</tr></thead>
                <tbody>{rows.into_iter().map(|(name, bands)| view! {
                    <tr><th scope="row">{name}</th>{bands.into_iter().map(|(band, share)| view! {
                        <td>{band}{share.map(|share| view! { <small>{format!("target reached in {share} of 100")}</small> })}</td>
                    }).collect_view()}</tr>
                }).collect_view()}</tbody>
            </table></div>
        })}
        {move || faults.get().into_iter().map(|fault| view! { <p class="fault" role="alert">{fault}</p> }).collect_view()}
        {move || if table.get() { ranges_of(session, state, reading, writable).into_any() } else if writable { view! {
            <button type="button" data-what-if="unsure-all" on:click=move |_| told(session, ranges::make(session, reading.ranges.get_untracked().as_ref(), reading.plan.with_untracked(|plan| plan.as_ref().map(|plan| plan.inputs.clone())).unwrap_or_default()))>"Give each input a range"</button>
            <small class="dna-whatif-hint">"It makes an ordinary table on a new worksheet, Uncertainty. You can change it here or there."</small>
        }.into_any() } else { ().into_any() }}
    }
}

fn ranges_of(session: Session, _: State, reading: Reading, writable: bool) -> impl IntoView {
    let ranges = Memo::new(move |_| reading.ranges.get().unwrap_or_default());
    let offered = Memo::new(move |_| reading.offer.with(|offer| offer.as_ref().map(|offer| offer.inputs.clone())).unwrap_or_default());
    let others = Memo::new(move |_| offered.get().into_iter().filter(|input| ranges.with(|ranges| ranges.of(input.at).is_none())).map(|input| (input.at, input.label)).collect::<Vec<_>>());
    let keys_of = Memo::new(move |_| ranges.with(|ranges| ranges.rows.iter().map(|row| row.at).collect::<Vec<_>>()));
    view! {
        <div class="dna-whatif-wide"><table class="ranges">
            <thead><tr><th scope="col">"Not sure of"</th><th scope="col">"Low"</th><th scope="col">"Most likely"</th><th scope="col">"High"</th><th></th></tr></thead>
            <tbody><For each=move || keys_of.get() key=|at| *at children=move |at| {
                let own = Memo::new(move |_| ranges.with(|ranges| ranges.of(at).cloned()));
                let input = Memo::new(move |_| offered.with(|inputs| inputs.iter().find(|input| input.at == at).cloned()));
                view! {
                    <tr data-what-if-range=address(at)>
                        {move || cell(session, at, own.get().map(|own| own.name).unwrap_or_default())}
                        {[(Side::Low, "low"), (Side::Likely, "most likely"), (Side::High, "high")].map(|(side, said)| {
                            let text = Memo::new(move |_| own.get().zip(input.get()).map(|(own, input)| {
                                answers::said(match side { Side::Low => own.low, Side::Likely => own.likely, Side::High => own.high }, &input.text)
                            }).unwrap_or_default());
                            view! {
                                <td><input type="text" inputmode="decimal" data-what-if-side=said readonly=!writable aria-label=move || format!("{}, {said}", own.get().map(|own| own.name).unwrap_or_default())
                                    prop:value=text on:keydown=keys
                                    on:change=move |event| told(session, change(session, &ranges.get_untracked(), input.get_untracked(), at, side, &event_target_value(&event))) /></td>
                            }
                        })}
                        <td>{writable.then(|| view! { <button type="button" data-what-if="sure" title="Be sure of this input again: it leaves the table" on:click=move |_| unsure_or_not(session, reading, at)>"×"</button> })}</td>
                    </tr>
                }
            } /></tbody>
        </table></div>
        <p class="dna-whatif-hint">
            {move || (writable && !others.with(Vec::is_empty)).then(|| view! {
                <select data-what-if="unsure-of" aria-label="Another input that is not sure" on:keydown=|event| event.stop_propagation() on:change=move |event| {
                    if let Some((at, _)) = event_target_value(&event).parse::<usize>().ok().and_then(|place| others.get_untracked().into_iter().nth(place)) {
                        unsure_or_not(session, reading, at);
                    }
                }>
                    <option value="">"Add an input…"</option>
                    {others.get().into_iter().enumerate().map(|(place, (_, label))| view! { <option value=place.to_string()>{label}</option> }).collect_view()}
                </select>
            })}
            " 1 time in 10 an input is below its low value, and 1 time in 10 above its high value. Each moves by itself; inputs with the same name in the table move together. "
            {move || ranges.with(|ranges| ranges.table).map(|(area, _)| view! {
                <button type="button" class="dna-whatif-name" on:click=move |_| session.select_cell(area.0)>"The table Uncertainty"</button>
            })}
        </p>
    }
}

fn change(session: Session, ranges: &Ranges, input: Option<Input>, at: Key, side: Side, text: &str) -> Result<(), String> {
    let (own, input) = ranges.of(at).zip(input).ok_or("This input is not there any more.")?;
    let value = match side {
        Side::Likely if text.trim().is_empty() => None,
        Side::Likely => {
            let value = model::typed_for(&input.text, text).ok_or_else(|| format!("{text} is not a number."))?;
            if !(own.low..=own.high).contains(&value) {
                return Err("The most likely value must lie between the low and the high value.".into());
            }
            Some(value)
        }
        side => Some(limit(&input, side == Side::Low, text, own)?),
    };
    ranges::set(session, ranges, at, &[(side, value)])
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "reviewed.rs"]
mod reviewed;
