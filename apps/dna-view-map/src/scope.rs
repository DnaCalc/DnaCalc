//! The scope below the canvas: traces of the blocks on its channels, one against another, and the log behind
//! them. It draws what was recorded and calculates nothing.

use super::*;
use crate::recording::{self, PLOT, Recording, Run, Trigger, short};
use crate::studio::{Face, Reading, Studio};
use std::ops::Range;

const SPANS: [(&str, Option<usize>); 5] = [("50 ticks", Some(50)), ("200 ticks", Some(200)), ("500 ticks", Some(500)), ("2000 ticks", Some(2000)), ("All", None)];
const LOGGED: usize = 200;

/// The part of the recording on the screen.
#[derive(Clone, Debug, Default, PartialEq)]
struct Screen {
    range: Range<usize>,
    /// The first and last tick of the horizontal scale.
    ticks: (f64, f64),
    /// The tick that the trigger found.
    trigger: Option<f64>,
}

fn shown(studio: Studio, with: impl FnOnce(&Recording)) {
    studio.held.with(|held| match held {
        Some(held) => with(held),
        None => studio.recording.with(with),
    });
}

fn screen(studio: Studio, run: &Run) -> Screen {
    let first = studio.probes.with(|probes| probes.first().copied());
    let span = studio.span.get();
    let (range, trigger) = recording::window(run, first, span, studio.trigger.get());
    let start = run.ticks.get(range.start).copied().unwrap_or(0.0);
    let end = run.ticks.get(range.end.saturating_sub(1)).copied().unwrap_or(start);
    // A short run doesn't stretch over the whole screen: it grows into it.
    let least = span.map_or(20.0, |span| (span as f64).min(50.0));
    Screen { range, ticks: (start, end.max(start + least)), trigger: trigger.map(|at| run.ticks[at]) }
}

pub(super) fn dock(session: Session, state: MapState, reading: Reading) -> impl IntoView {
    let studio = state.studio;
    let called = Memo::new(move |_| {
        let probes = studio.probes.get();
        let names = studio.called(session, &probes);
        probes.into_iter().zip(names).collect::<std::collections::BTreeMap<_, _>>()
    });
    let names = move |at: Key| called.with(|called| called.get(&at).cloned()).unwrap_or_else(|| a1(at));
    // How far along the plot the pointer is, from 0 to 1.
    let pointer = RwSignal::new(None::<f64>);
    let face = move |own: Face, title: &'static str| view! {
        <button type="button" aria-pressed=move || (studio.face.get() == own).to_string() data-map-face=title on:click=move |_| studio.face.set(own)>{title}</button>
    };
    let empty = move || studio.probes.with(Vec::is_empty);
    // One tick is no recording yet. What is held still can be kept.
    let nothing_yet = move || {
        let count = |recording: &Recording| recording.now.ticks.len();
        studio.held.with(|held| held.as_ref().map(count)).unwrap_or_else(|| studio.recording.with(count)) < 2
    };
    view! {
        <section class="dna-scope" aria-label="Scope" data-map-scope-dock>
            <header class="dna-scope-tools">
                <span class="dna-scope-faces">{face(Face::Traces, "Traces")}{face(Face::Orbit, "X against Y")}{face(Face::Log, "Log")}</span>
                <label>"Show"
                    <select data-map-span="" on:change=move |event| {
                        let picked = event_target_value(&event);
                        studio.span.set(SPANS.iter().find(|(title, _)| *title == picked).and_then(|(_, span)| *span));
                    }>
                        {SPANS.map(|(title, span)| view! { <option value=title selected=move || studio.span.get() == span>{title}</option> }).collect_view()}
                    </select>
                </label>
                {trigger(studio)}
                <button type="button" title="Let the picture stand still while the model goes on" data-map-hold="" aria-pressed=move || studio.held.with(Option::is_some).to_string()
                    on:click=move |_| if studio.held.with_untracked(Option::is_some) { studio.held.set(None) } else { studio.held.set(Some(studio.recording.get_untracked())) }>"Hold"</button>
                <button type="button" title="Each channel on a strip with a scale of its own" data-map-strips="" aria-pressed=move || studio.strips.get().to_string()
                    on:click=move |_| studio.strips.update(|strips| *strips = !*strips)>"Strips"</button>
                <button type="button" title="Show the run before this one behind it" data-map-compare="" aria-pressed=move || studio.compare.get().to_string()
                    on:click=move |_| studio.compare.update(|compare| *compare = !*compare)>"Run before"</button>
                <button type="button" data-command="map.keep-recording" title="Write these values on a new worksheet, with a chart"
                    disabled=move || empty() || nothing_yet() on:click=move |_| { let _ = session.command("map.keep-recording"); }>"Keep on a worksheet"</button>
                <button type="button" class="dna-scope-close" aria-label="Close the scope" on:click=move |_| studio.scope.set(false)>"×"</button>
            </header>
            <div class="dna-scope-body">
                <ul class="dna-scope-channels" aria-label="Channels">
                    {move || studio.probes.get().into_iter().enumerate().map(|(channel, at)| channel_row(session, studio, channel, at, names(at), pointer)).collect_view()}
                </ul>
                {move || match (empty(), studio.face.get()) {
                    (true, _) => view! {
                        <p class="dna-scope-empty">"Press the dot on the right edge of a block to put its value on the scope."</p>
                    }.into_any(),
                    (_, Face::Traces) => traces(studio, pointer).into_any(),
                    (_, Face::Orbit) => orbit(studio, names).into_any(),
                    (_, Face::Log) => log(studio, names).into_any(),
                }}
            </div>
            {move || {
                let missed = { let mut missed = 0; shown(studio, |recording| missed = recording.missed); missed };
                (missed > 0).then(|| view! { <p class="dna-scope-missed" role="status">{format!("This window did not see {missed} ticks of this run, so they are not drawn.")}</p> })
            }}
        </section>
    }
}

fn trigger(studio: Studio) -> impl IntoView {
    let level = RwSignal::new(String::from("0"));
    let kind = RwSignal::new("free");
    let settle = move || {
        let at = level.get_untracked().trim().replace(',', ".").parse().unwrap_or(0.0);
        studio.trigger.set(match kind.get_untracked() {
            "rises" => Trigger::Rises(at),
            "falls" => Trigger::Falls(at),
            _ => Trigger::Free,
        });
    };
    view! {
        <label title="Start the picture where channel 1 passes a level, so that a wave stands still">"Trigger"
            <select data-map-trigger="" on:change=move |event| {
                kind.set(match event_target_value(&event).as_str() { "rises" => "rises", "falls" => "falls", _ => "free" });
                settle();
            }>
                <option value="free">"off"</option>
                <option value="rises">"1 rises through"</option>
                <option value="falls">"1 falls through"</option>
            </select>
        </label>
        <Show when=move || kind.get() != "free">
            <input size="5" aria-label="Level" data-dna-action-field="" data-map-level="" prop:value=move || level.get()
                on:change=move |event| { level.set(event_target_value(&event)); settle(); }/>
        </Show>
    }
}

fn channel_row(session: Session, studio: Studio, channel: usize, at: Key, name: String, pointer: RwSignal<Option<f64>>) -> impl IntoView {
    let readings = Memo::new(move |_| {
        let mut told = (String::new(), String::new());
        shown(studio, |recording| {
            let run = &recording.now;
            let screen = screen(studio, run);
            let Some(series) = run.series.get(&at) else { return };
            // Under the pointer, or the newest value.
            let index = pointer.get().map_or(screen.range.end.saturating_sub(1), |along| nearest(run, &screen, along));
            told.0 = series.get(index).map_or_else(|| "–".into(), |value| short(*value));
            let range = screen.range.start.min(series.len())..screen.range.end.min(series.len());
            if let Some((low, high)) = recording::bounds([&series[range]]) {
                told.1 = format!("{} to {}", short(low), short(high));
            }
        });
        told
    });
    let (off, held) = (name.clone(), name.clone());
    view! {
        <li data-channel=(channel + 1).to_string() data-map-channel=held>
            <button type="button" class="dna-scope-pick" title="Select this block" on:click=move |_| invoke(session, "map.select", at)>
                <i aria-hidden="true">{channel + 1}</i><span>{name}</span>
            </button>
            <b data-map-reading-now>{move || readings.get().0}</b>
            <button type="button" aria-label=format!("Take {off} off the scope") on:click=move |_| invoke(session, "map.probe", at)>"×"</button>
            <small>{move || readings.get().1}</small>
        </li>
    }
}

/// The recorded tick at this part of the horizontal scale.
fn nearest(run: &Run, screen: &Screen, along: f64) -> usize {
    let tick = screen.ticks.0 + along * (screen.ticks.1 - screen.ticks.0);
    let ticks = &run.ticks[screen.range.clone()];
    // The value of a tick stands until the next one.
    screen.range.start + ticks.partition_point(|held| *held <= tick).saturating_sub(1)
}

/// The value of a series over the ticks of the screen, for a run that may be another one.
fn part(run: &Run, at: Key, ticks: (f64, f64)) -> (&[f64], &[f64]) {
    let Some(series) = run.series.get(&at) else { return (&[], &[]) };
    let from = run.ticks.partition_point(|tick| *tick < ticks.0);
    let to = run.ticks.partition_point(|tick| *tick <= ticks.1).min(series.len());
    if from >= to { (&[], &[]) } else { (&run.ticks[from..to], &series[from..to]) }
}

/// One strip of the plot, ready to draw.
#[derive(Clone, PartialEq)]
struct Strip {
    /// Channel, trace, and the trace of the run before.
    traces: Vec<(usize, String, String)>,
    /// Where each line of the scale is, from the top in percent, and what it says.
    lines: Vec<(f64, String)>,
}

/// What the screen draws: the strips, the first and last tick, and the tick of the trigger.
type Drawn = (Vec<Strip>, (f64, f64), Option<f64>);

fn strips(studio: Studio) -> Drawn {
    let probes = studio.probes.get();
    let groups: Vec<Vec<(usize, Key)>> = if studio.strips.get() {
        probes.iter().copied().enumerate().map(|one| vec![one]).collect()
    } else {
        vec![probes.iter().copied().enumerate().collect()]
    };
    let compare = studio.compare.get();
    let mut drawn = (Vec::new(), (0.0, 1.0), None);
    shown(studio, |recording| {
        let Screen { ticks, trigger, .. } = screen(studio, &recording.now);
        let before = recording.before.as_ref().filter(|_| compare);
        drawn.2 = trigger;
        drawn.0 = groups.iter().map(|group| {
            let parts = |run: Option<&Run>| group.iter().map(|(channel, at)| {
                let (ticks, values) = run.map_or((&[][..], &[][..]), |run| part(run, *at, ticks));
                (*channel, ticks.to_vec(), values.to_vec())
            }).collect::<Vec<_>>();
            let (now, before) = (parts(Some(&recording.now)), parts(before));
            let all = now.iter().chain(&before).map(|(_, _, values)| values.as_slice());
            let (low, high, step) = recording::scale(recording::bounds(all).unwrap_or((0.0, 1.0)));
            let count = ((high - low) / step).round() as usize;
            let every = if groups.len() > 2 { count.max(1) } else { 1 };
            Strip {
                traces: now.iter().zip(&before).map(|((channel, at, values), (_, was_at, was))| {
                    (*channel, recording::trace(at, values, ticks, (low, high)), recording::trace(was_at, was, ticks, (low, high)))
                }).collect(),
                lines: (0..=count).step_by(every).map(|line| (100.0 - line as f64 * 100.0 / count.max(1) as f64, short(low + line as f64 * step))).collect(),
            }
        }).collect();
        drawn.1 = ticks;
    });
    drawn
}

fn traces(studio: Studio, pointer: RwSignal<Option<f64>>) -> impl IntoView {
    let drawn = Memo::new(move |_| strips(studio));
    let count = Memo::new(move |_| drawn.with(|(strips, ..)| strips.len()));
    let plot = NodeRef::<leptos::html::Div>::new();
    let along = move |event: leptos::ev::PointerEvent| {
        let Some(plot) = plot.get_untracked() else { return };
        let place = leptos::web_sys::Element::from(leptos::web_sys::HtmlElement::from(plot)).get_bounding_client_rect();
        if place.width() > 0.0 {
            pointer.set(Some(((f64::from(event.client_x()) - place.left()) / place.width()).clamp(0.0, 1.0)));
        }
    };
    let axis = Memo::new(move |_| {
        let (first, last) = drawn.with(|(_, ticks, _)| *ticks);
        let (low, high, step) = recording::scale((first, last));
        // There is no half tick.
        let step = if step % 2.0 == 0.0 { step / 2.0 } else { step.ceil() };
        let (from, to) = ((low / step).floor() as i64, (high / step).ceil() as i64);
        (from..=to).map(|at| at as f64 * step).filter(|tick| (first..=last).contains(tick)).map(|tick| ((tick - first) / (last - first) * 100.0, short(tick))).collect::<Vec<_>>()
    });
    view! {
        <div class="dna-scope-plot">
            <div class="dna-scope-area" node_ref=plot data-map-plot on:pointermove=along on:pointerleave=move |_| pointer.set(None)>
                {move || (0..count.get()).map(|index| {
                    let strip = Memo::new(move |_| drawn.with(|(strips, ..)| strips.get(index).cloned()));
                    view! {
                        <div class="dna-scope-strip">
                            {move || strip.with(|strip| strip.as_ref().map(|strip| strip.lines.clone())).unwrap_or_default().into_iter().map(|(top, text)| view! {
                                <span class="dna-scope-line" style:top=format!("{top}%")><i>{text}</i></span>
                            }).collect_view()}
                            <svg viewBox=format!("0 0 {} {}", PLOT.0, PLOT.1) preserveAspectRatio="none" aria-hidden="true">
                                {move || strip.with(|strip| strip.as_ref().map(|strip| strip.traces.clone())).unwrap_or_default().into_iter().map(|(channel, now, before)| view! {
                                    <path class="dna-trace dna-trace-before" data-channel=(channel + 1).to_string() d=before/>
                                    <path class="dna-trace" data-channel=(channel + 1).to_string() d=now/>
                                }).collect_view()}
                            </svg>
                        </div>
                    }
                }).collect_view()}
                {move || drawn.with(|(_, (first, last), trigger)| trigger.map(|at| (at - first) / (last - first) * 100.0)).map(|left| view! {
                    <span class="dna-scope-trigger" style:left=format!("{left}%")>"T"</span>
                })}
                {move || pointer.get().map(|along| view! { <span class="dna-scope-pointer" style:left=format!("{}%", along * 100.0)></span> })}
            </div>
            <div class="dna-scope-axis">
                {move || axis.get().into_iter().map(|(left, text)| view! { <span style:left=format!("{left}%")>{text}</span> }).collect_view()}
                <em>{move || pointer.get().map_or_else(|| "tick".into(), |along| {
                    let mut said = String::new();
                    shown(studio, |recording| {
                        let screen = screen(studio, &recording.now);
                        if let Some(tick) = recording.now.ticks.get(nearest(&recording.now, &screen, along)) {
                            said = format!("tick {}", short(*tick));
                        }
                    });
                    said
                })}</em>
            </div>
        </div>
    }
}

/// The first two channels against each other.
fn orbit(studio: Studio, names: impl Fn(Key) -> String + Copy + Send + Sync + 'static) -> impl IntoView {
    let drawn = Memo::new(move |_| {
        let probes = studio.probes.get();
        let (Some(&across), Some(&up)) = (probes.first(), probes.get(1)) else { return None };
        let compare = studio.compare.get();
        let mut drawn = None;
        shown(studio, |recording| {
            let ticks = screen(studio, &recording.now).ticks;
            let parts = |run: &Run| (part(run, across, ticks).1.to_vec(), part(run, up, ticks).1.to_vec());
            let now = parts(&recording.now);
            let before = recording.before.as_ref().filter(|_| compare).map(parts).unwrap_or_default();
            let scale = |a: &[f64], b: &[f64]| recording::scale(recording::bounds([a, b]).unwrap_or((0.0, 1.0)));
            let (left, right, _) = scale(&now.0, &before.0);
            let (low, high, _) = scale(&now.1, &before.1);
            let head = now.0.last().zip(now.1.last()).filter(|(x, y)| x.is_finite() && y.is_finite())
                .map(|(x, y)| ((x - left) / (right - left) * 100.0, 100.0 - (y - low) / (high - low) * 100.0));
            drawn = Some((
                recording::orbit(&now.0, &now.1, (left, right), (low, high)), recording::orbit(&before.0, &before.1, (left, right), (low, high)),
                head, [short(left), short(right), short(low), short(high)],
            ));
        });
        drawn
    });
    let title = move |channel: usize| studio.probes.with(|probes| probes.get(channel).copied()).map(names).unwrap_or_default();
    view! {
        {move || match drawn.get() {
            None => view! { <p class="dna-scope-empty">"Put two blocks on the scope to draw one against the other."</p> }.into_any(),
            Some((now, before, head, [left, right, low, high])) => view! {
                <div class="dna-scope-plot dna-scope-orbit" data-map-orbit>
                    <div class="dna-scope-area">
                        <span class="dna-scope-high">{high}</span><span class="dna-scope-low">{low}</span>
                        <svg viewBox=format!("0 0 {} {}", PLOT.0, PLOT.1) preserveAspectRatio="none" aria-hidden="true">
                            <path class="dna-trace dna-trace-before" data-channel="1" d=before/><path class="dna-trace" data-channel="1" d=now/>
                        </svg>
                        {head.map(|(x, y)| view! { <i class="dna-scope-head" style:left=format!("{x}%") style:top=format!("{y}%")></i> })}
                    </div>
                    <div class="dna-scope-axis"><span class="dna-scope-left">{left}</span><em>{format!("{} across, {} up", title(0), title(1))}</em><span class="dna-scope-right">{right}</span></div>
                </div>
            }.into_any(),
        }}
    }
}

fn log(studio: Studio, names: impl Fn(Key) -> String + Copy + Send + Sync + 'static) -> impl IntoView {
    view! {
        <div class="dna-scope-log" data-map-log tabindex="0">
            {move || {
                let probes = studio.probes.get();
                let mut rows = Vec::new();
                shown(studio, |recording| {
                    let run = &recording.now;
                    rows = (0..run.ticks.len()).rev().take(LOGGED).map(|index| {
                        let values: Vec<_> = probes.iter().map(|at| run.series.get(at).and_then(|series| series.get(index)).copied().filter(|value| value.is_finite())).collect();
                        (run.ticks[index], values)
                    }).collect();
                });
                view! {
                    <table>
                        <thead><tr><th scope="col">"Tick"</th>{probes.iter().enumerate().map(|(channel, at)| view! {
                            <th scope="col" data-channel=(channel + 1).to_string()>{names(*at)}</th>
                        }).collect_view()}</tr></thead>
                        <tbody>{rows.into_iter().map(|(tick, values)| view! {
                            <tr><th scope="row">{tick.to_string()}</th>{values.into_iter().map(|value| view! { <td>{value.map(|value| value.to_string()).unwrap_or_default()}</td> }).collect_view()}</tr>
                        }).collect_view()}</tbody>
                    </table>
                }
            }}
        </div>
    }
}
