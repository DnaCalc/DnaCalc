//! What is beside the canvas: the chosen block with the cells and formulas it stands for, and the loops of the
//! model with how each one is calculated.

use super::*;
use crate::blocks::{Block, Kind, Loop, Picture, Round, feeds_itself};
use crate::levels::{button, open_button};
use crate::model::Step;
use crate::rewire;
use crate::canvas::chosen;
use crate::recording::short;
use crate::studio::Reading;
use calc_skin::IterationStop;
use calc_skin::query::{CalcIteration, ResponsesOf};

pub(super) fn panel(session: Session, state: MapState, reading: Reading) -> impl IntoView {
    view! {
        <aside class="dna-canvas-side" aria-label="Map selection">
            {selection(session, state, reading)}
            {loops(session, state, reading)}
            {sheets(session, state)}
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
        let index = chosen.get()?;
        let name = |at: usize| (picture.blocks[at].area, picture.blocks[at].name.clone(), picture.blocks[at].kind);
        let mut reads: Vec<_> = picture.wires.iter().filter(|wire| wire.to == index && wire.from != index).map(|wire| name(wire.from)).collect();
        let mut readers: Vec<_> = picture.wires.iter().filter(|wire| wire.from == index && wire.to != index).map(|wire| name(wire.to)).collect();
        // Two wires between the same blocks are one entry here.
        for list in [&mut reads, &mut readers] {
            let mut seen = std::collections::HashSet::new();
            list.retain(|(area, ..)| seen.insert(*area));
        }
        Some((block, cells, reads, readers))
    }));
    view! {
        <section class="dna-side-block" data-map-chosen>
            {move || match block.get() {
                None => view! { <p class="dna-side-hint">"Choose a block to see its formula and its cells. F2 changes it, Delete removes it, and N starts a new one."</p> }.into_any(),
                Some((block, cells, reads, readers)) => {
                    let at = block.at();
                    let place = extent(block.area);
                    let area = block.area;
                    let own = block.name.clone();
                    let label = move || own.clone().or_else(|| reading.captions.with(|captions| captions.get(&area).cloned())).unwrap_or_else(|| place.clone());
                    let value = move || reading.values.with(|values| values.get(&at).map(|cell| cell.text.clone())).unwrap_or_default();
                    let on_scope = move || studio.probes.with(|probes| probes.contains(&at));
                    let kind = block.kind;
                    view! {
                        <h2>{label}<small>{told(kind)}</small></h2>
                        {block.single().then(|| view! { <p class="dna-map-reading"><strong data-map-chosen-value>{value}</strong></p> })}
                        {(!block.single()).then(|| about(&block).into_iter().map(|line| view! { <p class="dna-side-about">{line}</p> }).collect_view())}
                        <div class="dna-map-tools">
                            {kind.opens().then(|| button(session, "map.drill", "Open"))}
                            {(block.single() && kind != Kind::Clock).then(|| button(session, "map.edit", if kind.remembers() { "Change what comes next" } else { "Change block" }))}
                            {block.single().then(|| view! {
                                <button type="button" data-command="map.probe" on:click=move |_| invoke(session, "map.probe", at)>{move || if on_scope() { "Off the scope" } else { "On the scope" }}</button>
                            })}
                            {matches!(kind, Kind::Value | Kind::Formula).then(|| button(session, "map.remember", "Make it remember"))}
                            {kind.remembers().then(|| button(session, "map.forget", "Make it forget"))}
                            {(kind == Kind::Formula).then(|| button(session, "map.rewire", "Replace a reference"))}
                            {(block.single() && kind != Kind::Clock).then(|| button(session, "map.remove", "Remove block"))}
                            {button(session, "view.classic", "Show in the grid")}
                        </div>
                        {(kind == Kind::Formula).then(|| rewire::panel(session, state, at))}
                        {joined(session, reading, "Reads", reads)}
                        {joined(session, reading, "Read by", readers)}
                        {(!cells.is_empty()).then(|| view! { <h3>"In the workbook"</h3> })}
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

/// What a block of several cells is, one sentence each.
fn about(block: &Block) -> Vec<String> {
    let Area(first, last) = block.area;
    let cells = u64::from(last.2 - first.2 + 1) * u64::from(last.3 - first.3 + 1);
    match block.kind {
        Kind::Run => {
            let way = if first.2 == last.2 { ("to its left", "to its right") } else { ("above it", "below it") };
            [
                Some(format!("One formula, filled over {cells} cells from {}.", extent(block.area))),
                block.step.map(|step| format!("Each cell reads the one {}.", if step == Step::Before { way.0 } else { way.1 })),
            ].into_iter().flatten().collect()
        }
        Kind::Range => vec![format!("{cells} cells that a formula reads, {}.", extent(block.area))],
        Kind::Table | Kind::Region => vec![format!("{} in {}.", block.note.clone().unwrap_or_default(), extent(block.area))],
        Kind::Sheet => block.note.clone().into_iter().collect(),
        _ => vec![],
    }
}

/// The blocks at the other ends of the wires. A press goes to one.
fn joined(session: Session, reading: Reading, what: &'static str, blocks: Vec<(Area, Option<String>, Kind)>) -> impl IntoView {
    (!blocks.is_empty()).then(|| view! {
        <h3>{what}</h3>
        <ul class="dna-side-joined" data-map-joined=what>
            {blocks.into_iter().map(|(area, name, kind)| {
                let place = extent(area);
                let label = move || name.clone().or_else(|| reading.captions.with(|captions| captions.get(&area).cloned())).unwrap_or_else(|| place.clone());
                match kind {
                    Kind::Missing => view! { <li>{label}</li> }.into_any(),
                    Kind::Sheet => view! { <li>{move || open_button(session, label(), Scope::Sheet(Sheet(area.0.0, area.0.1)))}</li> }.into_any(),
                    _ => view! { <li><button type="button" data-command="map.select" on:click=move |_| invoke(session, "map.select", area)>{label}</button></li> }.into_any(),
                }
            }).collect_view()}
        </ul>
    })
}

/// Every worksheet, to open its own picture.
fn sheets(session: Session, state: MapState) -> impl IntoView {
    view! {
        <section class="dna-side-loops">
            <h2>"Worksheets"</h2>
            <ul class="dna-side-joined" data-map-sheets>
                {move || {
                    let shown = state.scope(session).sheet();
                    session.summary().map(|summary| summary.sheets).unwrap_or_default().into_iter().filter(|sheet| sheet.worksheet).map(|sheet| view! {
                        <li aria-current=(shown == Some(sheet.sheet)).then_some("page")>
                            {open_button(session, sheet.name, Scope::Sheet(sheet.sheet))}{(!sheet.visible).then_some(" (hidden)")}
                        </li>
                    }).collect_view()
                }}
            </ul>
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
        Kind::Sheet => "worksheet",
        Kind::Region => "part of the worksheet",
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
    let within = Memo::new(move |_| found.with(|loops| loops.iter().any(|held| held.round == Round::Calculation)));
    let settled = move || {
        let answer = iteration.at(within.get().then_some(CalcIteration));
        let Live::Ready(answer) = answer else { return None };
        evidence(answer.body)
    };
    // The engine tries each formula of each loop with a value a little higher and a little lower.
    let answers = session.following::<ResponsesOf>();
    let steps = Memo::new(move |_| reading.picture.with(|picture| picture.as_ref().map(|picture| {
        picture.loops.iter().map(|circle| picture.steps_of(circle).unwrap_or_default()).collect::<Vec<_>>()
    }).unwrap_or_default()));
    let senses = Memo::new(move |before: Option<&Vec<Option<bool>>>| {
        let steps = steps.get();
        let mut of: Vec<_> = steps.iter().flatten().copied().collect();
        of.truncate(calc_skin::MOST_RESPONSES);
        match answers.at((!of.is_empty()).then_some(ResponsesOf { of })) {
            Live::Ready(answer) => {
                let mut left = answer.body.as_slice();
                steps.iter().map(|steps| {
                    let own = left.split_off(..steps.len()).filter(|own| !own.is_empty())?;
                    feeds_itself(own)
                }).collect()
            }
            _ => before.filter(|before| before.len() == steps.len()).cloned().unwrap_or_else(|| vec![None; steps.len()]),
        }
    });
    let closed = Memo::new(move |_| reading.picture.with(|picture| picture.as_ref().filter(|picture| picture.blocks.iter().any(|block| block.kind == Kind::Sheet)).map(|picture| picture.level)));
    view! {
        <section class="dna-side-loops" data-map-loops=move || found.with(Vec::len).to_string()>
            <h2>"Feedback"</h2>
            {move || found.with(Vec::is_empty).then(|| view! {
                <p class="dna-side-hint">{match closed.get() {
                    Some(crate::model::Level::Sheets) => "Loops are found between formulas. Open a worksheet to see its own.",
                    Some(_) => "Nothing on this worksheet feeds back into itself. A loop that goes through another worksheet is not listed here.",
                    None => "Nothing in this model feeds back into itself. Draw a wire from a block to one before it, and the loop is listed here.",
                }}</p>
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
                {move || found.get().into_iter().enumerate().map(|(index, circle)| one(session, state, reading, index, circle, senses)).collect_view()}
            </ol>
            {move || (!found.with(Vec::is_empty)).then(|| view! {
                <p class="dna-side-hint">"R feeds a change, B works against it, as the engine finds by trying each formula with a slightly different value. At ? that says nothing."</p>
            })}
        </section>
    }
}

fn passes(count: u32) -> String {
    if count == 1 { "1 pass".into() } else { format!("{count} passes") }
}

fn one(session: Session, state: MapState, reading: Reading, index: usize, circle: Loop, senses: Memo<Vec<Option<bool>>>) -> impl IntoView {
    let studio = state.studio;
    let picture = reading.picture.get_untracked().unwrap_or_default();
    let label = |at: usize| picture.blocks.get(at).map(|block| block.name.clone().unwrap_or_else(|| extent(block.area))).unwrap_or_default();
    let mut path: Vec<_> = circle.blocks.iter().map(|at| label(*at)).collect();
    path.push(path[0].clone());
    let path = path.join(" → ");
    let sense = move || senses.with(|senses| senses.get(index).copied().flatten());
    let remembering = (circle.round == Round::Calculation && picture.level == crate::model::Level::Whole).then(|| {
        circle.blocks.iter().filter_map(|at| picture.blocks.get(*at)).filter(|block| block.kind == Kind::Formula && block.name.is_some()).take(3).map(|block| {
            let at = block.at();
            let name = block.name.clone().unwrap_or_default();
            view! { <button type="button" data-command="map.remember" data-map-remember=name.clone()
                on:click=move |_| invoke(session, "map.remember", at)>{format!("Make {name} remember")}</button> }
        }).collect_view()
    });
    let round = circle.round;
    let kind = match round { Round::Tick => "time", Round::Row => "row", Round::Calculation => "calculation" };
    view! {
        <li data-map-loop=kind class:dna-side-lit=move || studio.lit.get() == Some(index)
            on:pointerenter=move |_| studio.lit.set(Some(index)) on:pointerleave=move |_| studio.lit.set(None)>
            <button type="button" aria-pressed=move || (studio.lit.get() == Some(index)).to_string()
                on:focus=move |_| studio.lit.set(Some(index)) on:blur=move |_| studio.lit.set(None)>
                {move || (round != Round::Row).then(|| {
                    let (letter, about) = match sense() {
                        Some(true) => ("R", "Reinforcing: a change comes back in its own direction"),
                        Some(false) => ("B", "Balancing: a change comes back the other way"),
                        None => ("?", "It can't be told here whether it feeds a change or works against it: a formula doesn't change with the one before, or shows no number"),
                    };
                    view! { <i class="dna-side-sense" data-map-sense=letter title=about>{letter}</i> }
                })}
                <span>{path}</span>
            </button>
            <small>{match round {
                Round::Tick => "One round takes a tick",
                Round::Row => "One round takes a row or a column: no circle",
                Round::Calculation => "Within one calculation",
            }}</small>
            {remembering.map(|buttons| view! { <div class="dna-map-tools">{buttons}</div> })}
        </li>
    }
}
