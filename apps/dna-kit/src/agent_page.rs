//! The page a person's agent shows beside the workbook (dc-uzzx8). The agent names cells and says how to show them;
//! the workbook gives what they hold, and the parts here draw it. Values the person tries stay on the page until they put them in the
//! workbook, which is one step of the history. A question about a part goes to the agent, and the page can be kept as a page of the
//! workbook's App. Closed, it is gone.
use crate::commands::{CommandId, Invocation};
use crate::{Live, Session};
use calc_skin::{AgentCase, AgentCell, AgentCompared, AgentDoor, AgentLane, AgentLine, AgentOffer, AgentPage, AgentPart, AgentPartBody, AgentSent, AgentTry, Batch, Budget, Change, ModelChange, Operation, query};
use leptos::prelude::*;
use serde_json::json;
use std::collections::BTreeMap;

/// Makes a page of the App from `{ "title", "parts": [{ "as", "label", "at" or "text" }] }`.
pub const KEEP: &str = "app.keep-page";
const BUDGET: Budget = Budget { cells: 65_536, nodes: 65_536, edges: 65_536, bytes: 8 * 1024 * 1024, millis: 1_500 };
const MOST_DOTS: usize = 24;

#[derive(Clone, Copy)]
struct Shown {
    session: Session,
    page: Memo<Option<AgentPage>>,
    /// Entries the person tries, by cell. `None` is what the agent began with.
    tried: RwSignal<Option<Vec<(String, String)>>>,
    /// The part a question is about: its number on the page, from 1, and what the page calls it.
    about: RwSignal<Option<(usize, String)>>,
    /// What became of Keep.
    kept: RwSignal<Option<String>>,
    ask: NodeRef<leptos::html::Input>,
}

fn with_entry(tried: &[AgentTry], place: &str, entry: String) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = tried.iter().filter(|one| one.place != place).map(|one| (one.place.clone(), one.entry.clone())).collect();
    all.push((place.to_owned(), entry));
    all
}

/// What the person tries on the page that came instead: their entries for the inputs it still has, unless it begins with its own.
fn carried(tried: Option<Vec<(String, String)>>, page: &AgentPage) -> Option<Vec<(String, String)>> {
    let kept: Vec<_> = tried?.into_iter()
        .filter(|(place, _)| page.parts.iter().any(|part| part.place == *place && matches!(part.body, AgentPartBody::Input { .. }))).collect();
    (!kept.is_empty()).then_some(kept)
}

impl Shown {
    fn part(self, at: usize) -> Memo<Option<AgentPart>> {
        Memo::new(move |_| self.page.with(|page| page.as_ref()?.parts.get(at).cloned()))
    }

    fn attempt(self, place: &str, entry: String) {
        let next = self.page.with_untracked(|page| page.as_ref().map(|page| with_entry(&page.tried, place, entry)));
        self.tried.set(next);
    }

    fn put_in(self) {
        let Some(stamp) = untrack(|| self.session.stamp()) else { return };
        let changes: Vec<Change> = self.page.with_untracked(|page| page.iter().flat_map(|page| &page.tried)
            .map(|one| Change::Model(ModelChange::Enter { at: one.at, text: one.entry.clone(), over: false })).collect());
        if changes.is_empty() {
            return;
        }
        let batch = Batch {
            id: String::new(), workbook: Some(stamp.workbook), base: Some(stamp.model), expects: Vec::new(), selection_seq: None,
            label: Some("Values tried on a page".into()), changes,
        };
        self.session.submit_then(batch, move || self.tried.set(Some(Vec::new())));
    }

    fn keep(self) {
        let Some(page) = self.page.get_untracked() else { return };
        let mut left: Vec<&str> = Vec::new();
        let parts: Vec<_> = page.parts.iter().filter_map(|part| {
            let mut kept = match &part.body {
                AgentPartBody::Text { text } => return Some(json!({ "as": "text", "text": text })),
                AgentPartBody::Value { .. } => json!({ "as": "value" }),
                AgentPartBody::Input { .. } => json!({ "as": "input" }),
                AgentPartBody::Table { .. } => json!({ "as": "table" }),
                AgentPartBody::Chart { bars, .. } => json!({ "as": "chart", "bars": bars }),
                AgentPartBody::Board { by, table: Some(table), .. } => json!({ "as": "board", "table": table, "by": by }),
                AgentPartBody::Board { .. } => { left.push("A board stayed out, because its list is not a table."); return None }
                AgentPartBody::Compare { .. } => { left.push("The comparison stayed out: an App shows the workbook as it is."); return None }
                AgentPartBody::Record { .. } | AgentPartBody::Missing { .. } => return None,
            };
            kept["label"] = json!(part.label);
            kept["at"] = json!(part.area);
            Some(kept)
        }).collect();
        left.dedup();
        let kept = self.session.run(&Invocation { command: CommandId::new(KEEP), args: json!({ "title": page.title, "parts": parts }) });
        self.kept.set(Some(match kept {
            Ok(()) => std::iter::once("This is now a page of the workbook’s App, in the Views menu.").chain(left).collect::<Vec<_>>().join(" "),
            Err(reason) => self.session.command_error(&reason),
        }));
    }
}

/// The number of the page, and which of its parts stand side by side: values that follow each other, and inputs.
type Layout = (u64, Vec<(&'static str, Vec<usize>)>);

fn kind(body: &AgentPartBody) -> &'static str {
    match body {
        AgentPartBody::Text { .. } => "text",
        AgentPartBody::Value { .. } => "value",
        AgentPartBody::Input { .. } => "input",
        AgentPartBody::Table { .. } => "table",
        AgentPartBody::Chart { .. } => "chart",
        AgentPartBody::Compare { .. } => "compare",
        AgentPartBody::Board { .. } => "board",
        AgentPartBody::Record { .. } => "record",
        AgentPartBody::Missing { .. } => "missing",
    }
}

fn layout(page: &AgentPage) -> Layout {
    let mut groups: Vec<(&'static str, Vec<usize>)> = Vec::new();
    for (at, part) in page.parts.iter().enumerate() {
        let kind = kind(&part.body);
        match groups.last_mut().filter(|(last, _)| *last == kind && matches!(kind, "value" | "input")) {
            Some((_, group)) => group.push(at),
            None => groups.push((kind, vec![at])),
        }
    }
    (page.number, groups)
}

fn called(part: &AgentPart) -> Option<String> {
    (part.label != part.place).then(|| part.label.clone())
}

/// The name of a part, which leads to its cells, and the button to ask about it.
fn head(shown: Shown, at: usize, part: Memo<Option<AgentPart>>) -> impl IntoView {
    let label = Memo::new(move |_| part.with(|part| part.as_ref().map(|part| part.label.clone()).unwrap_or_default()));
    view! {
        <div class="dna-agent-part-head">
            <button type="button" class="dna-agent-part-name" title=move || part.with(|part| part.as_ref().filter(|part| part.area.is_some()).map(|part| format!("Go to {}", part.place)))
                on:click=move |_| if let Some(at) = part.with_untracked(|part| part.as_ref()?.area) { shown.session.navigate_cell(at.0); }>{move || label.get()}</button>
            <button type="button" class="dna-agent-part-ask" data-dnacalc="agent-page-about" aria-label=move || format!("Ask about {}", label.get()) on:click=move |_| {
                shown.about.set(part.with_untracked(|part| part.as_ref().map(|part| (at + 1, part.label.clone()))));
                if let Some(field) = shown.ask.get_untracked() {
                    let _ = field.focus();
                }
            }>"Ask"</button>
        </div>
    }
}

fn value(shown: Shown, at: usize, part: Memo<Option<AgentPart>>) -> impl IntoView {
    let text = Memo::new(move |_| part.with(|part| match part.as_ref().map(|part| &part.body) {
        Some(AgentPartBody::Value { cell }) => cell.text.clone(),
        _ => String::new(),
    }));
    view! {
        <div class="dna-agent-value" data-part="value">
            {head(shown, at, part)}
            <output class:is-long=move || text.with(|text| text.chars().count() > 20)>{move || text.with(|text| if text.is_empty() { "(empty)".into() } else { text.clone() })}</output>
        </div>
    }
}

fn input(shown: Shown, at: usize, part: Memo<Option<AgentPart>>) -> impl IntoView {
    let facts = Memo::new(move |_| part.with(|part| match part.as_ref().map(|part| &part.body) {
        Some(AgentPartBody::Input { cell, min, max, step }) => Some((cell.clone(), *min, *max, *step)),
        _ => None,
    }));
    let text = Memo::new(move |_| facts.with(|facts| facts.as_ref().map(|facts| facts.0.text.clone()).unwrap_or_default()));
    let place = Memo::new(move |_| part.with(|part| part.as_ref().map(|part| part.place.clone()).unwrap_or_default()));
    let label = Memo::new(move |_| part.with(|part| part.as_ref().map(|part| part.label.clone()).unwrap_or_default()));
    let tried = Memo::new(move |_| shown.page.with(|page| page.as_ref().is_some_and(|page| page.tried.iter().any(|one| one.place == place.get()))));
    let range = Memo::new(move |_| facts.with(|facts| {
        let (_, Some(min), Some(max), step) = facts.as_ref()? else { return None };
        (max > min).then(|| (*min, *max, step.filter(|step| *step > 0.).unwrap_or((max - min) / 100.)))
    }));
    let field = NodeRef::<leptos::html::Input>::new();
    view! {
        <div class="dna-agent-input" data-part="input" class:is-tried=move || tried.get()>
            {head(shown, at, part)}
            <input type="text" node_ref=field data-dna-action-field autocomplete="off" aria-label=move || label.get() prop:value=move || text.get()
                on:change=move |event| {
                    let typed = event_target_value(&event);
                    if text.with_untracked(|text| *text != typed) {
                        shown.attempt(&place.get_untracked(), typed);
                    }
                }
                on:keydown=move |event| if event.key() == "Escape" && let Some(field) = field.get_untracked() {
                    event.stop_propagation();
                    field.set_value(&text.get_untracked());
                }/>
            {move || range.get().map(|(min, max, step)| view! {
                <input type="range" min=min.to_string() max=max.to_string() step=step.to_string() aria-label=move || label.get() aria-valuetext=move || text.get()
                    prop:value=move || facts.with(|facts| facts.as_ref().and_then(|facts| facts.0.number).unwrap_or(min).to_string())
                    on:input=move |event| shown.attempt(&place.get_untracked(), event_target_value(&event))/>
            })}
        </div>
    }
}

fn grid(rows: Vec<Vec<AgentCell>>, label: String) -> impl IntoView {
    let name = label.clone();
    let numbers: Vec<bool> = rows.get(1).map(|row| row.iter().map(|cell| cell.number.is_some()).collect()).unwrap_or_default();
    let mut rows = rows.into_iter();
    let heads = rows.next().unwrap_or_default();
    view! {
        <div class="dna-agent-table" tabindex="0" role="group" aria-label=label>
            <table aria-label=name>
                <thead><tr>{heads.into_iter().enumerate().map(|(at, cell)| view! { <th class:is-number=numbers.get(at).copied().unwrap_or(false)>{cell.text}</th> }).collect_view()}</tr></thead>
                <tbody>{rows.map(|row| view! { <tr>{row.into_iter().map(|cell| view! { <td class:is-number=cell.number.is_some()>{cell.text}</td> }).collect_view()}</tr> }).collect_view()}</tbody>
            </table>
        </div>
    }
}

fn table(shown: Shown, at: usize, part: Memo<Option<AgentPart>>) -> impl IntoView {
    view! {
        <section data-part="table">
            {head(shown, at, part)}
            {move || part.get().and_then(|part| match part.body {
                AgentPartBody::Table { rows } => Some(view! {
                    {grid(rows, part.label)}
                    {part.more.then(|| view! { <p class="dna-agent-quiet">"More rows follow in the workbook."</p> })}
                }),
                _ => None,
            })}
        </section>
    }
}

const WIDE: f64 = 400.;
const HIGH: f64 = 210.;

/// The values of the axis, from the lowest to the highest.
fn ticks(low: f64, high: f64) -> Vec<f64> {
    let rough = (high - low) / 4.;
    let ten = 10f64.powf(rough.log10().floor());
    let step = [1., 2., 2.5, 5., 10.].into_iter().map(|one| one * ten).find(|step| *step >= rough * 0.999).unwrap_or(rough);
    let from = (low / step).floor();
    let mut all = Vec::new();
    for count in 0..10 {
        // A whole count times the step, so that 0.3 is not 0.30000000000000004.
        all.push((from + f64::from(count)) * step);
        if all[all.len() - 1] >= high - step * 1e-9 {
            break;
        }
    }
    all
}

/// `1.5M`, `250K`, `0.25`: short, and enough to tell the ticks apart. `most` is the largest of them.
fn short(number: f64, step: f64, most: f64) -> String {
    let (by, unit) = match most {
        most if most >= 1e12 => return format!("{number:e}"),
        most if most >= 1e9 => (1e9, "B"),
        most if most >= 1e6 => (1e6, "M"),
        most if most >= 1e4 => (1e3, "K"),
        _ => (1., ""),
    };
    let digits = (0..8).find(|digits| {
        let shown = step / by * 10f64.powi(*digits);
        (shown - shown.round()).abs() < 1e-6 * shown.max(1.)
    }).unwrap_or(8);
    let text = format!("{:.*}", usize::try_from(digits).unwrap_or(0), number / by);
    if text.trim_start_matches(['-', '0', '.']).is_empty() { "0".into() } else { format!("{text}{unit}") }
}

fn plot(bars: bool, labels: Vec<String>, lines: Vec<AgentLine>, name: String) -> impl IntoView {
    let numbers = || lines.iter().flat_map(|line| &line.points).filter_map(|point| point.number);
    let (mut low, mut high) = (numbers().fold(f64::INFINITY, f64::min), numbers().fold(f64::NEG_INFINITY, f64::max));
    if bars || low > 0. && low < high * 0.5 {
        low = low.min(0.);
    }
    if bars {
        high = high.max(0.);
    }
    if low >= high {
        (low, high) = (low - 1., high + 1.);
    }
    let marks = ticks(low, high);
    let (from, to) = (marks[0], marks[marks.len() - 1]);
    let names: Vec<String> = marks.iter().map(|mark| short(*mark, marks.get(1).map_or(1., |next| next - marks[0]), from.abs().max(to.abs()))).collect();
    let longest = |texts: &[String]| texts.iter().map(|text| text.chars().count()).max().unwrap_or(0) as f64 * 6.5;
    let (left, top, bottom, right) = (12. + longest(&names), 8., 22., 8.);
    let count = labels.len();
    let room = WIDE - left - right;
    let wide = room / if bars { count as f64 } else { count.saturating_sub(1).max(1) as f64 };
    let x = move |at: usize| left + if bars { (at as f64 + 0.5) * wide } else if count == 1 { room / 2. } else { at as f64 * wide };
    let y = move |number: f64| top + (to - number) / (to - from) * (HIGH - top - bottom);
    let every = (((longest(&labels) + 12.) * count as f64 / room).ceil() as usize).max(1);
    let each = (wide * 0.76 / lines.len() as f64).min(44.);
    let at = RwSignal::new(None::<usize>);
    let drawn = lines.iter().enumerate().map(|(nth, line)| {
        let color = format!("var(--dna-agent-{nth})");
        if bars {
            line.points.iter().enumerate().filter_map(|(index, point)| {
                let end = y(point.number?);
                let start = x(index) - each * lines.len() as f64 / 2. + nth as f64 * each + 1.;
                Some(view! { <rect x=start y=end.min(y(0.)) width=(each - 2.).max(1.) height=(end - y(0.)).abs() rx="2" style:fill=color.clone()/> })
            }).collect_view().into_any()
        } else {
            let mut path = String::new();
            let mut pen = false;
            for (index, point) in line.points.iter().enumerate() {
                if let Some(number) = point.number {
                    path.push_str(&format!("{}{:.2},{:.2}", if pen { "L" } else { "M" }, x(index), y(number)));
                }
                pen = point.number.is_some();
            }
            let dots = (count <= MOST_DOTS).then(|| line.points.iter().enumerate().filter_map(|(index, point)| {
                Some(view! { <circle cx=x(index) cy=y(point.number?) r="3.5" style:fill=color.clone()/> })
            }).collect_view());
            view! { <path d=path fill="none" style:stroke=color.clone() stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>{dots} }.into_any()
        }
    }).collect_view();
    let words = StoredValue::new((labels.clone(), lines.clone()));
    let svg = NodeRef::<leptos::svg::Svg>::new();
    view! {
        <div class="dna-agent-chart"
            on:pointermove=move |event| if let Some(svg) = svg.get_untracked() {
                let space = svg.get_bounding_client_rect();
                let over = (f64::from(event.client_x()) - space.left()) * WIDE / space.width().max(1.);
                let near = ((over - left) / wide - if bars { 0.5 } else { 0. }).round().clamp(0., count.saturating_sub(1) as f64);
                at.set(Some(near as usize));
            }
            on:pointerleave=move |_| at.set(None)>
            <svg node_ref=svg viewBox=format!("0 0 {WIDE} {HIGH}") role="img" aria-label=name>
                {marks.iter().zip(names).map(|(mark, name)| view! {
                    <line class="dna-agent-grid" x1=left x2=WIDE - right y1=y(*mark) y2=y(*mark)/>
                    <text x=left - 6. y=y(*mark) + 4. text-anchor="end">{name}</text>
                }).collect_view()}
                {labels.into_iter().enumerate().step_by(every).map(|(index, label)| {
                    let anchor = if bars || count == 1 { "middle" } else if index == 0 { "start" } else if index == count - 1 { "end" } else { "middle" };
                    view! { <text x=x(index) y=HIGH - 5. text-anchor=anchor>{label}</text> }
                }).collect_view()}
                {drawn}
                {move || at.get().filter(|_| !bars).map(|at| view! { <line class="dna-agent-grid" x1=x(at) x2=x(at) y1=top y2=HIGH - bottom/> })}
            </svg>
            {move || at.get().map(|at| words.with_value(|(labels, lines)| {
                let side = x(at) / WIDE * 100.;
                let (left, right) = if side > 50. { (None, Some(format!("calc({}% + 10px)", 100. - side))) } else { (Some(format!("calc({side}% + 10px)")), None) };
                view! {
                    <div class="dna-agent-tip" style:left=left style:right=right>
                        <b>{labels.get(at).cloned()}</b>
                        {lines.iter().map(|line| {
                            let text = line.points.get(at).map(|point| point.text.clone()).unwrap_or_default();
                            view! { <span>{if lines.len() > 1 { format!("{}: {text}", line.name) } else { text }}</span> }
                        }).collect_view()}
                    </div>
                }
            }))}
        </div>
    }
}

/// A chart with the names of its lines and its numbers as a table.
pub(crate) fn chart_body(bars: bool, labels: Vec<String>, lines: Vec<AgentLine>, name: String, open: RwSignal<bool>) -> impl IntoView {
    let plain = |text: &str| AgentCell { text: text.into(), number: None };
    let rows: Vec<Vec<AgentCell>> = std::iter::once(std::iter::once(plain("")).chain(lines.iter().map(|line| plain(&line.name))).collect())
        .chain(labels.iter().enumerate().map(|(at, label)| std::iter::once(plain(label))
            .chain(lines.iter().map(|line| line.points.get(at).cloned().unwrap_or_default())).collect())).collect();
    let legend = (lines.len() > 1).then(|| view! {
        <div class="dna-agent-legend">{lines.iter().enumerate().map(|(at, line)| view! {
            <span><i style:background=format!("var(--dna-agent-{at})")></i>{line.name.clone()}</span>
        }).collect_view()}</div>
    });
    view! {
        {legend}
        {plot(bars, labels, lines, name.clone())}
        <details prop:open=open.get_untracked() on:toggle=move |event| open.set(event_target::<leptos::web_sys::Element>(&event).has_attribute("open"))>
            <summary>"Show the numbers"</summary>{grid(rows, name)}
        </details>
    }
}

fn chart(shown: Shown, at: usize, part: Memo<Option<AgentPart>>) -> impl IntoView {
    let open = RwSignal::new(false);
    view! {
        <section data-part="chart">
            {head(shown, at, part)}
            {move || part.get().and_then(|part| match part.body {
                AgentPartBody::Chart { bars, labels, lines } => Some(chart_body(bars, labels, lines, part.label, open)),
                _ => None,
            })}
        </section>
    }
}

/// The cases beside each other. The name of a case tries its values on the page.
fn cases(shown: Shown, name: String, cases: Vec<AgentCase>, rows: Vec<AgentCompared>) -> impl IntoView {
    let session = shown.session;
    let tries = move |set: &[(String, String)]| {
        let tried = shown.page.with_untracked(|page| page.as_ref().map(|page| page.tried.clone())).unwrap_or_default();
        let mut all: Vec<(String, String)> = tried.into_iter().filter(|one| set.iter().all(|(place, _)| *place != one.place))
            .map(|one| (one.place, one.entry)).collect();
        all.extend_from_slice(set);
        shown.tried.set(Some(all));
    };
    let about = name.clone();
    view! {
        <div class="dna-agent-table dna-agent-cases" tabindex="0" role="group" aria-label=about>
            <table aria-label=name>
                <thead><tr><th></th>{cases.into_iter().map(|case| {
                    let said = case.set.iter().map(|(place, entry)| format!("{place} = {entry}")).collect::<Vec<_>>().join(", ");
                    let set = case.set;
                    view! { <th class="is-number">{if set.is_empty() { case.name.into_any() } else {
                        view! { <button type="button" title=format!("Try {said}") on:click=move |_| tries(&set)>{case.name}</button> }.into_any()
                    }}</th> }
                }).collect_view()}</tr></thead>
                <tbody>{rows.into_iter().map(|row| {
                    let first = row.cells.first().map(|cell| cell.text.clone());
                    let at = row.at;
                    view! { <tr>
                        <th scope="row"><button type="button" title=format!("Go to {}", row.place) on:click=move |_| { session.navigate_cell(at); }>{row.label}</button></th>
                        {row.cells.into_iter().map(|cell| {
                            let other = first.as_ref() != Some(&cell.text);
                            view! { <td class:is-number=cell.number.is_some() class:is-other=other>{cell.text}</td> }
                        }).collect_view()}
                    </tr> }
                }).collect_view()}</tbody>
            </table>
        </div>
    }
}

fn lanes(shown: Shown, by: String, lanes: Vec<AgentLane>) -> impl IntoView {
    let session = shown.session;
    view! {
        <div class="dna-agent-board" tabindex="0" role="group" aria-label=format!("Lanes by {by}")>
            {lanes.into_iter().map(|lane| {
                let name = if lane.name.is_empty() { "(empty)".to_owned() } else { lane.name };
                let title = name.clone();
                let more = lane.count as usize - lane.cards.len().min(lane.count as usize);
                view! {
                    <section aria-label=name>
                        <h3>{title}<span>{lane.count}</span></h3>
                        <ul>{lane.cards.into_iter().map(|card| {
                            let at = card.at;
                            view! { <li><button type="button" on:click=move |_| { session.navigate_cell(at); }>
                                <b>{if card.title.is_empty() { "(empty)".to_owned() } else { card.title }}</b>
                                {card.facts.into_iter().map(|(head, text)| view! { <span><i>{head}</i>" "{text}</span> }).collect_view()}
                            </button></li> }
                        }).collect_view()}</ul>
                        {(more > 0).then(|| view! { <p class="dna-agent-quiet">{format!("and {more} more")}</p> })}
                    </section>
                }
            }).collect_view()}
        </div>
    }
}

fn outcome(offer: &AgentOffer) -> String {
    [(offer.accepted, "accepted"), (offer.dismissed, "dismissed"), (offer.waiting, "waiting for you")].into_iter()
        .filter(|(count, _)| *count > 0).map(|(count, what)| if offer.accepted + offer.dismissed + offer.waiting == 1 { what.to_owned() } else { format!("{count} {what}") })
        .collect::<Vec<_>>().join(", ")
}

fn record(read: Vec<AgentSent>, offered: Vec<AgentOffer>) -> impl IntoView {
    let none = read.is_empty() && offered.is_empty();
    view! {
        <div class="dna-agent-record">
            {none.then(|| view! { <p class="dna-agent-quiet">"Your agent has read nothing and offered no changes."</p> })}
            {(!offered.is_empty()).then(|| view! {
                <h3>"Changes it offered"</h3>
                <ul>{offered.into_iter().map(|offer| view! { <li>{offer.intent.clone()}<span>{outcome(&offer)}</span></li> }).collect_view()}</ul>
            })}
            {(!read.is_empty()).then(|| view! {
                <h3>"What it read"</h3>
                <ul>{read.iter().rev().map(|one| view! { <li>{crate::agent_mark::sent_line(one)}</li> }).collect_view()}</ul>
            })}
        </div>
    }
}

/// A part without controls of its own state: it is drawn anew when it changes.
fn plain(shown: Shown, kind: &'static str, at: usize, part: Memo<Option<AgentPart>>) -> impl IntoView {
    view! {
        <section data-part=kind>
            {head(shown, at, part)}
            {move || part.get().map(|part| match part.body {
                AgentPartBody::Compare { cases: all, rows } => cases(shown, part.label, all, rows).into_any(),
                AgentPartBody::Board { by, lanes: all, .. } => view! {
                    {lanes(shown, by, all)}
                    {part.more.then(|| view! { <p class="dna-agent-quiet">"More rows follow in the workbook."</p> })}
                }.into_any(),
                AgentPartBody::Record { read, offered } => record(read, offered).into_any(),
                _ => ().into_any(),
            })}
        </section>
    }
}

fn drawn(shown: Shown, kind: &'static str, at: usize) -> AnyView {
    let part = shown.part(at);
    match kind {
        "value" => value(shown, at, part).into_any(),
        "input" => input(shown, at, part).into_any(),
        "table" => table(shown, at, part).into_any(),
        "chart" => chart(shown, at, part).into_any(),
        "compare" | "board" | "record" => plain(shown, kind, at, part).into_any(),
        _ => (move || part.get().map(|part| match &part.body {
            AgentPartBody::Text { text } => view! { <p data-part="text">{text.clone()}</p> }.into_any(),
            AgentPartBody::Missing { reason } => view! { <p class="dna-agent-quiet" data-part="missing">{called(&part).map(|name| format!("{name}: "))}{reason.clone()}</p> }.into_any(),
            _ => ().into_any(),
        })).into_any(),
    }
}

/// The question about a part or the page, and what the agent said since.
fn asking(shown: Shown) -> impl IntoView {
    let session = shown.session;
    let agent = crate::agent_mark::following(session);
    let here = Memo::new(move |_| agent.with(|agent| matches!(agent.door, AgentDoor::Open { .. }) && agent.agent.is_some()));
    let last = move || agent.with_untracked(|agent| agent.lines.last().map_or(0, |line| line.number));
    let asked = RwSignal::new(None::<u64>);
    let reply = Memo::new(move |_| agent.with(|agent| {
        let after = asked.get()?;
        let line = agent.lines.iter().rev().find(|line| line.number > after && line.agent.is_some());
        Some(match line {
            Some(line) => line.text.clone(),
            None if agent.listening => "Your agent is waiting for what you write.".into(),
            None => "Sent. If nothing comes, your agent may not be listening: ask it in its own window to look at the messages in DNA Calc.".into(),
        })
    }));
    view! {
        <Show when=move || here.get()>
            <form class="dna-agent-ask" on:submit=move |event: leptos::ev::SubmitEvent| {
                event.prevent_default();
                let Some(field) = shown.ask.get_untracked() else { return };
                let words = field.value();
                if words.trim().is_empty() {
                    return;
                }
                // The agent's own word for it and the part's place on the page. The address may say what it may not read, such as where
                // the cells of a name stand or how many there are.
                let about = match shown.about.get_untracked() {
                    Some((number, _)) => match shown.page.with_untracked(|page| page.as_ref().and_then(|page| called(page.parts.get(number - 1)?))) {
                        Some(name) => format!("part {number} of the page ({name})"),
                        None => format!("part {number} of the page"),
                    },
                    None => format!("the page “{}”", shown.page.with_untracked(|page| page.as_ref().map(|page| page.title.clone()).unwrap_or_default())),
                };
                let before = last();
                session.operate_then(Operation::Say { text: format!("About {about}: {}", words.trim()) }, None, move |result| match result {
                    Ok(_) => asked.set(Some(before)),
                    Err(reason) => session.say(crate::refusal_text(reason)),
                });
                field.set_value("");
            }>
                <label>
                    <span>{move || shown.about.get().map_or_else(|| "Ask about this page".to_owned(), |(_, label)| format!("Ask about {label}"))}</span>
                    <input type="text" node_ref=shown.ask data-dna-action-field data-dnacalc="agent-page-ask" autocomplete="off" placeholder="Split this by year"/>
                </label>
                <button type="submit">"Ask"</button>
            </form>
            {move || reply.get().map(|reply| view! { <p class="dna-agent-quiet" role="status" data-dnacalc="agent-page-reply">{reply}</p> })}
        </Show>
    }
}

fn panel(shown: Shown) -> impl IntoView {
    let session = shown.session;
    let title = Memo::new(move |_| shown.page.with(|page| page.as_ref().map(|page| page.title.clone()).unwrap_or_default()));
    let trouble = Memo::new(move |_| shown.page.with(|page| page.as_ref().and_then(|page| page.trouble.clone())));
    let arranged = Memo::new(move |_| shown.page.with(|page| page.as_ref().map(layout)));
    let trying = Memo::new(move |_| shown.page.with(|page| page.as_ref().is_some_and(|page| !page.tried.is_empty())));
    // The agent can begin with a value for a cell that isn't on the page. What is put in the workbook has to be seen.
    let unseen = Memo::new(move |_| shown.page.with(|page| page.iter().flat_map(|page| page.tried.iter()
        .filter(|one| !page.parts.iter().any(|part| part.place == one.place && matches!(part.body, AgentPartBody::Input { .. }))))
        .map(|one| format!("{} = {}", one.place, one.entry)).collect::<Vec<_>>().join(", ")));
    view! {
        <aside class="dna-agent-page" data-dnacalc="agent-page" aria-label=move || title.get()>
            <header>
                <h2>{move || title.get()}</h2>
                <button type="button" data-dnacalc="agent-page-keep" title="Make it a page of this workbook’s App" on:click=move |_| shown.keep()>"Keep"</button>
                <button type="button" data-dnacalc="agent-page-close" on:click=move |_| session.operate(Operation::CloseAgentPage, None)>"Close"</button>
            </header>
            <div class="dna-agent-parts">
                {move || trouble.get().map(|trouble| view! { <p role="alert">{trouble}</p> })}
                {move || arranged.get().map(|(_, groups)| groups.into_iter().map(|(kind, group)| {
                    let parts = group.into_iter().map(|at| drawn(shown, kind, at)).collect_view();
                    if matches!(kind, "value" | "input") { view! { <div class=format!("dna-agent-{kind}s")>{parts}</div> }.into_any() } else { parts.into_any() }
                }).collect_view())}
            </div>
            <footer>
                {move || shown.kept.get().map(|kept| view! { <p class="dna-agent-kept" role="status" data-dnacalc="agent-page-kept">{kept}</p> })}
                <Show when=move || trying.get()>
                    <div class="dna-agent-trying">
                        <p role="status">"You are trying values. The workbook hasn’t changed."{move || unseen.with(|unseen| (!unseen.is_empty()).then(|| format!(" Also tried: {unseen}.")))}</p>
                        <button type="button" data-dnacalc="agent-page-back" on:click=move |_| shown.tried.set(Some(Vec::new()))>"Put back"</button>
                        <button type="button" class="is-primary" data-dnacalc="agent-page-put" on:click=move |_| shown.put_in()>"Put in the workbook"</button>
                    </div>
                </Show>
                {asking(shown)}
            </footer>
        </aside>
    }
}

/// The page beside the workbook, while the agent shows one.
pub fn view(session: Session) -> impl IntoView {
    let following = session.following_with_budget::<query::AgentPageOf>(BUDGET);
    let tried = RwSignal::new(None);
    let page = Memo::new(move |before: Option<&Option<AgentPage>>| match following.at(Some(query::AgentPageOf { tried: tried.get() })) {
        Live::Ready(answer) => answer.body,
        Live::Refused(_) => None,
        _ => before.cloned().flatten(),
    });
    let shown = Shown { session, page, tried, about: RwSignal::new(None), kept: RwSignal::new(None), ask: NodeRef::new() };
    let number = Memo::new(move |_| page.with(|page| page.as_ref().map(|page| page.number)));
    Effect::new(move |before: Option<Option<u64>>| {
        let now = number.get();
        if before.is_some_and(|before| before != now) {
            shown.about.set(None);
            shown.kept.set(None);
            let next = page.with_untracked(|page| page.as_ref().and_then(|page| carried(tried.get_untracked(), page)));
            if tried.with_untracked(|tried| *tried != next) {
                tried.set(next);
            }
        }
        now
    });
    view! { <Show when=move || number.get().is_some()>{panel(shown)}</Show> }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: plain arithmetic, the same on every target.
    #[test]
    fn dc_uzzx8__an_axis_has_round_values_and_short_names() {
        let names = |low, high| {
            let ticks = ticks(low, high);
            let step = ticks[1] - ticks[0];
            ticks.iter().map(|tick| short(*tick, step, ticks[0].abs().max(ticks[ticks.len() - 1].abs()))).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(names(0., 1_114_990.), "0 0.5M 1.0M 1.5M");
        assert_eq!(names(0., 0.9), "0 0.25 0.50 0.75 1.00");
        assert_eq!(names(-3., 5.), "-4 -2 0 2 4 6");
        assert_eq!(names(0., 80.), "0 20 40 60 80");
    }

    #[test]
    fn dc_uzzx8__what_is_tried_stays_when_the_page_comes_again_with_the_same_input() {
        let part = |place: &str, body| AgentPart { label: place.into(), place: place.into(), area: None, more: false, body };
        let input = || AgentPartBody::Input { cell: AgentCell::default(), min: None, max: None, step: None };
        let page = AgentPage {
            number: 2, title: "Loan".into(), tried: Vec::new(), trouble: None,
            parts: vec![part("Loan!B2", input()), part("Loan!B3", input()), part("Loan!B4", AgentPartBody::Value { cell: AgentCell::default() })],
        };
        let entry = |place: &str| (place.to_owned(), "5%".to_owned());
        assert_eq!(carried(Some(vec![entry("Loan!B2"), entry("Loan!B4"), entry("Gone!A1")]), &page), Some(vec![entry("Loan!B2")]));
        assert_eq!(carried(Some(vec![entry("Gone!A1")]), &page), None);
        assert_eq!(carried(None, &page), None);
        assert_eq!(layout(&page), (2, vec![("input", vec![0, 1]), ("value", vec![2])]));
    }
}
