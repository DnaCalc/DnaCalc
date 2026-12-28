//! The time bar: what drives the model. Without a clock the whole model is one calculation. With one it runs,
//! pauses, steps and goes back to its start, and every one of these is an entry in a cell that the bar names.

use super::*;
use crate::recording::short;
use crate::clock::Turn;
use crate::studio::{Reading, is_true, number};

/// The clock ticks at most this often: it is looked at every 50 milliseconds.
const RATES: [&str; 5] = ["1", "2", "5", "10", "20"];

pub(super) fn bar(session: Session, state: MapState, reading: Reading) -> impl IntoView {
    let clock = Memo::new(move |_| reading.picture.with(|picture| picture.as_ref().and_then(|picture| picture.clock)));
    let known = Memo::new(move |_| reading.picture.with(Option::is_some));
    let studio = state.studio;
    view! {
        <div class="dna-time" role="toolbar" aria-label="Time" data-map-time=move || if clock.get().is_some() { "clock" } else { "none" }>
            {move || match clock.get() {
                None => view! {
                    <span class="dna-time-face" aria-hidden="true">"◷"</span>
                    <p>{move || if known.get() { "No clock: the whole model is one calculation, and a change anywhere is there everywhere at once." } else { "Reading the model…" }}</p>
                    <button type="button" class="dna-time-add" data-command="map.time" hidden=move || !session.offers_command("map.time")
                        on:click=move |_| { let _ = session.command("map.time"); }>"Add time"</button>
                }.into_any(),
                Some(clock) => {
                    let cell = move |at: Option<Key>| at.and_then(|at| reading.values.with(|values| values.get(&at).cloned()));
                    let value = move |at: Option<Key>| cell(at).as_ref().and_then(number);
                    let running = Memo::new(move |_| is_true(cell(clock.running).as_ref()));
                    let stopped = Memo::new(move |_| is_true(cell(clock.stop).as_ref()));
                    let text = move |at: Option<Key>| Memo::new(move |_| cell(at).map(|cell| cell.input).unwrap_or_default());
                    let (rate, size, stop) = (text(clock.rate), text(clock.step), text(clock.stop));
                    let writable = move || session.offers_command("map.turn");
                    let press = move |turn: Turn| invoke(session, "map.turn", turn);
                    let from = move |at: Option<Key>| at.map(|at| format!("{}!{}", sheet_name(session, Sheet(at.0, at.1)), a1(at))).unwrap_or_default();
                    let status = Memo::new(move |_| match (value(Some(clock.tick)), stopped.get(), running.get()) {
                        (None, ..) => ("lost", "The clock shows no number"),
                        (_, true, _) => ("stopped", "Stopped by its condition"),
                        (_, _, true) => ("running", "Running"),
                        _ => ("paused", "Paused"),
                    });
                    view! {
                        <button type="button" class="dna-time-run" data-command="map.run" data-clock=move || if running.get() { "pause" } else { "run" }
                            title="Run or pause (R)" disabled=move || !writable() on:click=move |_| { let _ = session.command("map.run"); }>
                            {move || if running.get() && !stopped.get() { "❚❚ Pause" } else { "▶ Run" }}
                        </button>
                        <button type="button" data-command="map.step" title="One tick (S)" disabled=move || !writable()
                            on:click=move |_| { let _ = session.command("map.step"); }>"❯| Step"</button>
                        <button type="button" data-command="map.restart" title="Back to tick 0 (0)" disabled=move || !writable()
                            on:click=move |_| { let _ = session.command("map.restart"); }>"|❮ Start"</button>
                        <output class="dna-time-now" title=from(clock.time.or(Some(clock.tick))) data-map-time-now>
                            <b>{move || value(clock.time.or(Some(clock.tick))).map_or_else(|| "–".into(), short)}</b>
                            <small>{move || format!("tick {}", value(Some(clock.tick)).map_or_else(|| "–".into(), |tick| tick.to_string()))}</small>
                        </output>
                        <span class="dna-time-status" data-map-time-status=move || status.get().0>{move || status.get().1}</span>
                        {clock.rate.map(|_| view! {
                            <label title=from(clock.rate)>"Speed"
                                <select disabled=move || !writable() data-map-rate="" on:change=move |event| press(Turn::Rate(event_target_value(&event)))>
                                    {move || {
                                        let now = rate.get();
                                        let own = (!RATES.contains(&now.as_str())).then(|| now.clone());
                                        own.into_iter().chain(RATES.map(str::to_owned)).map(|text| view! {
                                            <option value=text.clone() selected=text == now>{format!("{text} a second")}</option>
                                        }).collect_view()
                                    }}
                                </select>
                            </label>
                        })}
                        {clock.step.map(|_| view! {
                            <label title=from(clock.step)>"A tick is"
                                <input size="5" disabled=move || !writable() data-dna-action-field="" data-map-size="" prop:value=move || size.get().trim_start_matches('=').to_owned()
                                    on:change=move |event| press(Turn::Size(event_target_value(&event)))/>
                            </label>
                        })}
                        {clock.stop.map(|_| view! {
                            <label class="dna-time-stop" title=from(clock.stop)>"Stop when"
                                <input disabled=move || !writable() data-dna-action-field="" data-map-stop="" placeholder="Level < 10" spellcheck="false" autocomplete="off"
                                    prop:value=move || { let text = stop.get(); if text.eq_ignore_ascii_case("false") { String::new() } else { text.trim_start_matches('=').to_owned() } }
                                    on:change=move |event| press(Turn::Stop(event_target_value(&event)))/>
                            </label>
                        })}
                    }.into_any()
                }
            }}
            <button type="button" class="dna-time-scope" data-command="map.scope" title="Show or hide the scope (O puts the chosen block on it)"
                aria-pressed=move || studio.scope.get().to_string() on:click=move |_| { let _ = session.command("map.scope"); }>"Scope"</button>
        </div>
    }
}
