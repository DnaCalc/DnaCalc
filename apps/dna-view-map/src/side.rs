//! What is beside the canvas: the chosen block with the cells and formulas it stands for, and the loops of the
//! model with how each one is calculated.

use super::*;
use crate::blocks::{Block, Kind, Loop, Picture};
use crate::board::{button, open_button};
use crate::canvas::chosen;
use crate::recording::short;
use crate::studio::{Reading, number};
use calc_skin::IterationStop;
use calc_skin::query::CalcIteration;

pub(super) fn panel(session: Session, state: MapState, reading: Reading) -> impl IntoView {
    view! {
        <aside class="dna-canvas-side" aria-label="Map selection">
            {selection(session, state, reading)}
            {loops(session, state, reading)}
            {sheets(session)}
        </aside>
    }
}

fn selection(session: Session, state: MapState, reading: Reading) -> impl IntoView {
    let studio = state.studio;
    let chosen = chosen(session, reading);
    // The panel is built again for another block or another formula, never for another value.
    let block = Memo::new(move |_| reading.picture.with(|picture| {
        let picture = picture.as_ref()?;
        let block = picture.blocks.get(chosen.get()?)?.clone();
        let cells = cells(picture, &block);
        Some((block, cells))
    }));
    view! {
        <section class="dna-side-block" data-map-chosen>
            {move || match block.get() {
                None => view! { <p class="dna-side-hint">"Choose a block to see its formula and its cells. F2 changes it, Delete removes it, and N starts a new one."</p> }.into_any(),
                Some((block, cells)) => {
                    let at = block.at();
                    let label = block.name.clone().unwrap_or_else(|| extent(block.area));
                    let value = move || reading.values.with(|values| values.get(&at).map(|cell| cell.text.clone())).unwrap_or_default();
                    let on_scope = move || studio.probes.with(|probes| probes.contains(&at));
                    let kind = block.kind;
                    view! {
                        <h2>{label}<small>{told(kind)}</small></h2>
                        <p class="dna-map-reading"><strong data-map-chosen-value>{value}</strong></p>
                        <div class="dna-map-tools">
                            {(kind != Kind::Clock).then(|| button(session, "map.edit", if kind.remembers() { "Change what comes next" } else { "Change block" }))}
                            {block.single().then(|| view! {
                                <button type="button" data-command="map.probe" on:click=move |_| invoke(session, "map.probe", at)>{move || if on_scope() { "Off the scope" } else { "On the scope" }}</button>
                            })}
                            {matches!(kind, Kind::Value | Kind::Formula).then(|| button(session, "map.remember", "Make it remember"))}
                            {kind.remembers().then(|| button(session, "map.forget", "Make it forget"))}
                            {(kind != Kind::Clock).then(|| button(session, "map.remove", "Remove block"))}
                            {button(session, "view.classic", "Show in the grid")}
                        </div>
                        <h3>"In the workbook"</h3>
                        <dl class="dna-side-cells">
                            {cells.into_iter().map(|(what, at, name)| {
                                let input = Memo::new(move |_| reading.values.with(|values| values.get(&at).map(|cell| cell.input.clone())));
                                let place = format!("{}!{}", sheet_name(session, Sheet(at.0, at.1)), a1(at));
                                view! {
                                    <div>
                                        <dt><button type="button" data-command="map.select" title="Select this cell" on:click=move |_| invoke(session, "map.select", at)>{place}</button>{what}</dt>
                                        <dd>{name.map(|name| view! { <b>{name}</b> })}<code>{move || input.get().unwrap_or_default()}</code></dd>
                                    </div>
                                }
                            }).collect_view()}
                        </dl>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// The way from the model to the map of one worksheet.
fn sheets(session: Session) -> impl IntoView {
    view! {
        <section class="dna-side-loops">
            <h2>"Worksheets"</h2>
            <div class="dna-map-tools">
                {move || session.summary().map(|summary| summary.sheets).unwrap_or_default().into_iter().filter(|sheet| sheet.worksheet)
                    .map(|sheet| open_button(session, sheet.name, Scope::Sheet(sheet.sheet))).collect_view()}
            </div>
        </section>
    }
}

fn told(kind: Kind) -> &'static str {
    match kind {
        Kind::Value => "value",
        Kind::Formula => "formula",
        Kind::Stock => "stock: adds to itself with each tick",
        Kind::Memory => "memory: the value of one tick ago",
        Kind::Clock => "clock",
        Kind::Range => "range",
        Kind::Run => "filled formula",
        Kind::Table => "table",
        Kind::Missing => "missing",
    }
}

/// The cells a block stands for: what each is for, where it is and its name.
fn cells(picture: &Picture, block: &Block) -> Vec<(&'static str, Key, Option<String>)> {
    let own = |what: &'static str, at: Option<Key>| at.map(|at| (what, at, picture.name_of(at).map(str::to_owned)));
    if let Some(memory) = block.memory {
        return [
            own("shows", Some(memory.now)), own("starts at", memory.start), own("next", Some(memory.next)),
            own("kept on odd ticks", Some(memory.odd)), own("kept on even ticks", Some(memory.even)),
        ].into_iter().flatten().collect();
    }
    if let Some(clock) = picture.clock.filter(|_| block.kind == Kind::Clock) {
        return [
            own("time", clock.time), own("counts", Some(clock.tick)), own("size of a tick", clock.step), own("speed", clock.rate), own("running", clock.running),
            own("stop when", clock.stop), own("steps by hand", clock.by_hand), own("starts again", clock.resets),
        ].into_iter().flatten().collect();
    }
    own("", Some(block.at()).filter(|_| block.single())).into_iter().collect()
}

fn loops(session: Session, state: MapState, reading: Reading) -> impl IntoView {
    let iteration = session.following::<CalcIteration>();
    let found = Memo::new(move |_| reading.picture.with(|picture| picture.as_ref().map(|picture| picture.loops.clone()).unwrap_or_default()));
    let settings = Memo::new(move |_| session.summary().and_then(|summary| summary.iteration));
    let within = Memo::new(move |_| found.with(|loops| loops.iter().any(|held| !held.through_time)));
    let settled = move || {
        let answer = iteration.at(within.get().then_some(CalcIteration));
        let Live::Ready(answer) = answer else { return None };
        evidence(answer.body)
    };
    view! {
        <section class="dna-side-loops" data-map-loops=move || found.with(Vec::len).to_string()>
            <h2>"Feedback"</h2>
            {move || found.with(Vec::is_empty).then(|| view! {
                <p class="dna-side-hint">"Nothing in this model feeds back into itself. Draw a wire from a block to one before it, and the loop is listed here."</p>
            })}
            {move || {
                let on = settings.get().is_some_and(|settings| settings.enabled);
                within.get().then(|| if on {
                    let told = settled().map(|facts| {
                        let left = facts.residual_bits.map_or(0.0, f64::from_bits);
                        match facts.stop {
                            IterationStop::Converged | IterationStop::NoNumericSample => format!("The circles settled after {}.", passes(facts.passes)),
                            IterationStop::MaximumIterations => format!("Not settled: after {} a value still changed by {}.", passes(facts.passes), short(left)),
                        }
                    });
                    view! { <p class="dna-side-settled" data-map-settled role="status">{told}</p> }.into_any()
                } else {
                    view! {
                        <div class="dna-side-choice" data-map-circle-choice role="status">
                            <p><strong>"A circle that Excel does not calculate."</strong>" Its values are not an answer. Either Excel repeats the calculation until it settles, or a block in the circle remembers, so that each round takes one tick."</p>
                            {button(session, "map.iterate", "Repeat until it settles")}
                        </div>
                    }.into_any()
                })
            }}
            <ol class="dna-side-list">
                {move || found.get().into_iter().enumerate().map(|(index, circle)| one(session, state, reading, index, circle)).collect_view()}
            </ol>
            {move || (!found.with(Vec::is_empty)).then(|| view! {
                <p class="dna-side-hint">"R feeds a change, B works against it, as the formulas stand at the present values. At ? the formulas do not say which."</p>
            })}
        </section>
    }
}

fn passes(count: u32) -> String {
    if count == 1 { "1 pass".into() } else { format!("{count} passes") }
}

fn one(session: Session, state: MapState, reading: Reading, index: usize, circle: Loop) -> impl IntoView {
    let studio = state.studio;
    let picture = reading.picture.get_untracked().unwrap_or_default();
    let label = |at: usize| picture.blocks.get(at).map(|block| block.name.clone().unwrap_or_else(|| extent(block.area))).unwrap_or_default();
    let mut path: Vec<_> = circle.blocks.iter().map(|at| label(*at)).collect();
    path.push(path[0].clone());
    let path = path.join(" → ");
    let sense = {
        let (picture, circle) = (picture.clone(), circle.clone());
        Memo::new(move |_| reading.values.with(|values| picture.feeds_itself(&circle, &|at| values.get(&at).and_then(number))))
    };
    let remembering = (!circle.through_time).then(|| {
        circle.blocks.iter().filter_map(|at| picture.blocks.get(*at)).filter(|block| block.kind == Kind::Formula && block.name.is_some()).take(3).map(|block| {
            let at = block.at();
            let name = block.name.clone().unwrap_or_default();
            view! { <button type="button" data-command="map.remember" data-map-remember=name.clone()
                on:click=move |_| invoke(session, "map.remember", at)>{format!("Make {name} remember")}</button> }
        }).collect_view()
    });
    let time = circle.through_time;
    view! {
        <li data-map-loop=if time { "time" } else { "calculation" } class:dna-side-lit=move || studio.lit.get() == Some(index)
            on:pointerenter=move |_| studio.lit.set(Some(index)) on:pointerleave=move |_| studio.lit.set(None)>
            <button type="button" aria-pressed=move || (studio.lit.get() == Some(index)).to_string()
                on:focus=move |_| studio.lit.set(Some(index)) on:blur=move |_| studio.lit.set(None)>
                {move || {
                    let (letter, about) = match sense.get() {
                        Some(true) => ("R", "Reinforcing: a change comes back in its own direction"),
                        Some(false) => ("B", "Balancing: a change comes back the other way"),
                        None => ("?", "The view cannot tell from these formulas whether it feeds a change or works against it"),
                    };
                    view! { <i class="dna-side-sense" data-map-sense=letter title=about>{letter}</i> }
                }}
                <span>{path}</span>
            </button>
            <small>{if time { "One round takes a tick" } else { "Within one calculation" }}</small>
            {remembering.map(|buttons| view! { <div class="dna-map-tools">{buttons}</div> })}
        </li>
    }
}
