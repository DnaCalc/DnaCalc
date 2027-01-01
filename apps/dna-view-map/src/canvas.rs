//! The modelling canvas: blocks and wires from left to right, with the time bar
//! above them, the scope below and what is chosen beside it.

use super::*;
use crate::blocks::{self, Block, Into, Kind, Picture, Round, Wire};
use crate::examples::EXAMPLES;
use crate::layout::{self, WIDTH};
use crate::levels::Drawn;
use crate::memories::NewMemory;
use crate::model::{Level, Model, Role, Step};
use crate::studio::{Form, Reading, Values, number};
use crate::{add, captions, director, recording, scope, side, time};
use calc_skin::{Interest, WorkbookCell};
use leptos::web_sys;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// The most cells of one filled formula that its block draws as a line, and of all of them together.
const LINE_CELLS: u64 = 120;
const ALL_LINE_CELLS: u64 = 6_000;

/// What the workbook answered about cells: which ones, and those of them that hold something.
#[derive(Clone, Debug, Default, PartialEq)]
struct Cells {
    pub workbook: Option<WorkbookId>,
    pub areas: Vec<Area>,
    pub values: Values,
}

/// The cells whose values the blocks show: single cells, the first or all cells of a filled formula, and the text
/// beside cells without a name.
fn shows(model: &Model) -> Vec<Area> {
    let mut left = ALL_LINE_CELLS;
    let mut areas = Vec::new();
    for item in &model.items {
        let Area(first, last) = item.area;
        let count = u64::from(last.2 - first.2 + 1) * u64::from(last.3 - first.3 + 1);
        match item.role {
            Role::Run if count <= LINE_CELLS.min(left) => {
                left -= count;
                areas.push(item.area);
            }
            Role::Run => areas.push(Area(first, first)),
            _ if first == last => areas.push(item.area),
            _ => {}
        }
        areas.extend(captions::places(item));
    }
    areas
}

/// Joins the answers into the picture. It changes with an edit, and the values with each calculation.
pub(super) fn read(session: Session, state: MapState, source: Memo<Option<Drawn>>) -> Reading {
    let studio = state.studio;
    let values = session.following::<query::Cells>();
    let model = Memo::new(move |_| source.with(|drawn| drawn.as_ref().map(|drawn| (drawn.workbook, drawn.model.clone()))));
    let cells = Memo::new(move |before: Option<&Option<Cells>>| {
        let (workbook, model) = model.get()?;
        let areas = shows(&model);
        if areas.is_empty() {
            values.at(None);
            return Some(Cells { workbook, ..Cells::default() });
        }
        match values.at(Some(query::Cells { interest: Interest::Areas(areas) })) {
            Live::Ready(answer) => Some(Cells {
                workbook,
                areas: answer.body.areas,
                values: Arc::new(answer.body.cells.into_iter().map(|cell| (cell.at, cell)).collect()),
            }),
            _ => before.cloned().flatten().filter(|cells| cells.workbook == workbook),
        }
    });
    let entries = Memo::new(move |_| {
        cells.get().map(|Cells { areas, values, .. }| {
            let failing: BTreeSet<Key> = values.values().filter(|cell| {
                matches!(cell.shown.value, calc_skin::RawValue::Error(_)) && cell.text == "#NAME?"
            }).map(|cell| cell.at).collect();
            (areas, values.iter().map(|(at, cell)| (*at, cell.input.clone())).collect::<BTreeMap<_, _>>(), failing)
        })
    });
    let drawn = Memo::new(move |before: Option<&Option<(Option<WorkbookId>, Arc<Picture>)>>| {
        let (workbook, model) = model.get()?;
        let before = || before.cloned().flatten().filter(|(held, _)| *held == workbook);
        entries.with(|entries| {
            let Some((areas, entries, failing)) = entries else { return before() };
            // The cells of a new model arrive after its shape.
            if model.items.iter().any(|item| item.area.0 == item.area.1 && !areas.iter().any(|area| contains(*area, item.area.0))) {
                return before();
            }
            let missing = blocks::missing(&model, entries, &|at| failing.contains(&at), &|_| false);
            let sheets = session.summary().map(|summary| summary.sheets).unwrap_or_default();
            let sheet = |name: &str| sheets.iter().find(|entry| entry.name.eq_ignore_ascii_case(name)).map(|entry| entry.sheet);
            Some((workbook, Arc::new(blocks::picture(&model, entries, &missing, &sheet))))
        })
    });
    // A cell that keeps its own value as text is no memory that the view can read. The engine tells which of them
    // waited for the clock.
    let iteration = session.following::<query::CalcIteration>();
    let delays = Memo::new(move |before: Option<&BTreeSet<Key>>| {
        let circles = drawn.with(|drawn| drawn.as_ref().is_some_and(|(_, picture)| picture.clock.is_some() && picture.loops.iter().any(|circle| circle.round == Round::Calculation)));
        match iteration.at(circles.then_some(query::CalcIteration)) {
            Live::Ready(answer) => evidence(answer.body).map(|facts| facts.clock_delays.iter().map(|delay| delay.state).collect()).unwrap_or_default(),
            Live::Idle => BTreeSet::new(),
            _ => before.cloned().unwrap_or_default(),
        }
    });
    let picture = Memo::new(move |_| {
        let (_, picture) = drawn.get()?;
        let delays = delays.get();
        if delays.is_empty() {
            return Some(picture);
        }
        let mut picture = Picture::clone(&picture);
        for circle in &mut picture.loops {
            if circle.blocks.iter().any(|index| delays.contains(&picture.blocks[*index].at())) {
                circle.round = Round::Tick;
            }
        }
        Some(Arc::new(picture))
    });
    let beyond = beyond(session, studio, source, drawn.into(), cells);
    let picture = Memo::new(move |_| {
        let picture = picture.get()?;
        match beyond.get() {
            Some(Beyond { clock: Some(clock), .. }) if picture.clock.is_none() => Some(Arc::new(Picture { clock: Some(clock), ..Picture::clone(&picture) })),
            _ => Some(picture),
        }
    });
    let values = Memo::new(move |_| {
        let values = cells.get().map(|cells| cells.values).unwrap_or_default();
        beyond.with(|beyond| match beyond {
            Some(beyond) if !beyond.values.is_empty() => {
                let mut all = BTreeMap::clone(&values);
                all.extend(beyond.values.iter().map(|(at, cell)| (*at, cell.clone())));
                Arc::new(all)
            }
            _ => values,
        })
    });
    let layout = Memo::new(move |_| {
        let Some(picture) = picture.get() else { return Arc::default() };
        let moved = studio.moved.with(|moved| (0..picture.blocks.len()).filter_map(|index| Some((index, *moved.get(&word(picture.level, &picture.blocks[index]))?))).collect());
        Arc::new(layout::layout(&picture, &moved))
    });
    let captions = Memo::new(move |_| {
        let Some((_, model)) = model.get() else { return Arc::default() };
        values.with(|values| Arc::new(model.items.iter().filter_map(|item| Some((item.area, captions::read(item, values)?))).collect::<HashMap<_, _>>()))
    });
    let reading = Reading { picture, values, layout, captions };
    studio.reading.set(Some(reading));
    on_cleanup(move || {
        if let Some(true) = studio.reading.try_with_untracked(|held| held.is_some_and(|held| held.picture == picture)) {
            let _ = studio.reading.try_set(None);
        }
    });
    // Everything the canvas shows is recorded, so a block that goes on the scope later has its past already.
    Effect::new(move |before: Option<(Values, Option<Arc<Picture>>)>| {
        let (values, picture) = (values.get(), picture.get());
        let seen = (values.clone(), picture.clone());
        let (Some(picture), Some(stamp)) = (picture, session.stamp()) else { return seen };
        // A large workbook may have its clock outside this part: that comes a moment later.
        if values.is_empty() || beyond.with(Option::is_none)
            || before.is_some_and(|(before, drawn)| Arc::ptr_eq(&before, &values) && drawn.is_some_and(|drawn| Arc::ptr_eq(&drawn, &picture)))
        {
            return seen;
        }
        if studio.held.with_untracked(|held| held.as_ref().is_some_and(|held| held.workbook != Some(stamp.workbook))) {
            studio.held.set(None);
        }
        follow_cells(studio, stamp.workbook, &picture, &values, &captions.get());
        let tick = picture.clock.map(|clock| values.get(&clock.tick).and_then(number));
        // A clock that shows no number (a workbook just opened, a lost server) has no tick to record at.
        if tick != Some(None) {
            let value = |at: &Key| values.get(at).and_then(number).unwrap_or(f64::NAN);
            let mut shown: BTreeMap<Key, f64> = picture.cells().into_iter().map(|at| (at, value(&at))).collect();
            // A block on the scope may stand outside this part: what has not come yet is no gap.
            for at in studio.probes.get_untracked() {
                if values.contains_key(&at) {
                    shown.entry(at).or_insert_with(|| value(&at));
                }
            }
            let shown: Vec<_> = shown.into_iter().collect();
            studio.recording.update(|recording| recording.take(stamp.workbook, tick.flatten(), shown));
        }
        seen
    });
    reading
}

/// What a part of a large workbook needs from outside it: its clock, and the blocks on the scope.
#[derive(Clone, Debug, Default, PartialEq)]
struct Beyond {
    clock: Option<time::Clock>,
    values: Values,
}

/// `None` while it is being read.
fn beyond(
    session: Session, studio: crate::studio::Studio, source: Memo<Option<Drawn>>, drawn: Signal<Option<(Option<WorkbookId>, Arc<Picture>)>>,
    cells: Memo<Option<Cells>>,
) -> Memo<Option<Beyond>> {
    let values = session.following::<query::Cells>();
    Memo::new(move |before: Option<&Option<Beyond>>| {
        let workbook = source.with(|drawn| drawn.as_ref().and_then(|drawn| drawn.workbook));
        let own = drawn.with(|drawn| drawn.as_ref().is_none_or(|(_, picture)| picture.clock.is_some() || picture.level == Level::Whole));
        let sheets = session.summary().map(|summary| summary.sheets).unwrap_or_default();
        let sheet = |name: &str| sheets.iter().find(|entry| entry.name.eq_ignore_ascii_case(name)).map(|entry| entry.sheet);
        // The rows around the place where the clock was, else those of a new one.
        let clock = (!own).then(|| {
            let known = studio.known.with(|known| known.clock.filter(|_| known.workbook == workbook)).filter(|clock| sheets.iter().any(|entry| entry.sheet == Sheet(clock.tick.0, clock.tick.1)));
            known.map(|clock| clock.tick).or_else(|| Some(time::cell(sheet(time::SHEET)?, 2, 2)))
        }).flatten().map(|at| {
            Area(Key(at.0, at.1, at.2.saturating_sub(10).max(1), at.3.saturating_sub(2).max(1)), Key(at.0, at.1, at.2 + 20, at.3 + 2))
        });
        let away = studio.probes.with(|probes| probes.iter().copied()
            .filter(|at| cells.with(|cells| cells.as_ref().is_none_or(|cells| !cells.areas.iter().any(|area| contains(*area, *at)))))
            .collect::<Vec<_>>());
        let areas: Vec<_> = clock.into_iter().chain(away.into_iter().map(|at| Area(at, at))).collect();
        if areas.is_empty() {
            values.at(None);
            return Some(Beyond::default());
        }
        match values.at(Some(query::Cells { interest: Interest::Areas(areas) })) {
            Live::Ready(answer) => {
                let values: BTreeMap<_, _> = answer.body.cells.into_iter().map(|cell| (cell.at, cell)).collect();
                let words = time::Words { names: &|_| None, sheet: &sheet };
                let formulas = || values.values().filter(|cell| cell.input.starts_with('='));
                let clock = (!own).then(|| formulas().find_map(|cell| time::clock(cell.at, &cell.input, &words))).flatten().map(|mut clock| {
                    if let Some((at, step)) = formulas().find_map(|cell| Some((cell.at, time::clock_time(cell.at, &cell.input, &clock, &words)?))) {
                        (clock.time, clock.step) = (Some(at), Some(step));
                    }
                    clock
                });
                Some(Beyond { clock, values: Arc::new(values) })
            }
            Live::Refused(_) => Some(Beyond::default()),
            _ => before.cloned().flatten(),
        }
    })
}

/// Keeps what the blocks are called, and takes the recording and the scope along when rows or columns came or went.
fn follow_cells(studio: crate::studio::Studio, workbook: WorkbookId, picture: &Picture, values: &Values, captions: &HashMap<Area, String>) {
    let mut names: BTreeMap<Key, String> = picture.names.iter().map(|(name, at)| (*at, name.clone())).collect();
    for (Area(first, last), text) in captions {
        if first == last {
            names.entry(*first).or_insert_with(|| text.clone());
        }
    }
    let mut counts = BTreeMap::<String, usize>::new();
    for name in names.values() {
        *counts.entry(name.to_lowercase()).or_default() += 1;
    }
    names.retain(|_, name| counts[&name.to_lowercase()] == 1);
    let mut known = studio.known.get_untracked();
    if known.workbook != Some(workbook) {
        known = crate::studio::Known { workbook: Some(workbook), ..Default::default() };
    }
    let before = known.names.clone();
    if let Some(to) = crate::studio::moves(&before, &names) {
        studio.recording.update(|recording| recording.moved(&to));
        studio.held.update(|held| if let Some(held) = held { held.moved(&to) });
        studio.probes.update(|probes| *probes = probes.iter().filter_map(|at| to(*at)).collect());
        for held in [&mut known.names, &mut known.defined] {
            *held = std::mem::take(held).into_iter().filter_map(|(at, name)| Some((to(at)?, name))).collect();
        }
    }
    known.names.extend(names);
    let drawn = picture.cells();
    known.defined.retain(|at, _| !drawn.contains(at));
    known.defined.extend(picture.names.iter().map(|(name, at)| (*at, name.clone())));
    known.clock = picture.clock.or(known.clock);
    if let Some(steps) = picture.clock.and_then(|clock| clock.by_hand).and_then(|at| values.get(&at)).and_then(number) {
        known.steps = known.steps.max(steps);
    }
    if studio.known.with_untracked(|held| *held != known) {
        studio.known.set(known);
    }
}

/// How a block is known from one session to the next: its name, else its place. On the picture of a worksheet it
/// has a place of its own.
fn word(level: Level, block: &Block) -> String {
    let word = block.name.clone().unwrap_or_else(|| places::spot(block.area));
    match level {
        Level::Whole | Level::Sheets => word,
        Level::Part(area) => format!("{}/{word}", places::spot(area)),
    }
}

pub(super) fn view(session: Session, state: MapState, reading: Reading, drawn: Memo<Option<Drawn>>) -> impl IntoView {
    let studio = state.studio;
    let level = Memo::new(move |_| reading.picture.with(|picture| picture.as_ref().map(|picture| picture.level)));
    let clock = Memo::new(move |_| reading.picture.with(|picture| picture.as_ref().is_some_and(|picture| picture.clock.is_some())));
    let bare = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().is_none_or(|drawn| drawn.bare)));
    let formulas = Signal::derive(move || drawn.with(|drawn| drawn.as_ref().map_or(0, |drawn| drawn.formulas)));
    let empty = Memo::new(move |_| reading.picture.with(|picture| picture.as_ref().is_none_or(|picture| picture.blocks.is_empty())));
    view! {
        <div class="dna-canvas" data-map-canvas>
            // Time belongs to the whole model. A part of a large workbook shows it when there is a clock.
            <Show when=move || level.get() == Some(Level::Whole) || clock.get()>{director::bar(session, state, reading)}</Show>
            <div class="dna-canvas-middle">
                <div class="dna-canvas-main">
                    {tools(session, state, level)}
                    {move || match empty.get() {
                        true if level.get() == Some(Level::Whole) => start(session, bare.get()).into_any(),
                        true => view! { <p class="dna-map-status">"This part of the workbook has no formulas, tables or names."</p> }.into_any(),
                        false => board(session, state, reading, formulas).into_any(),
                    }}
                </div>
                {side::panel(session, state, reading)}
            </div>
            <Show when=move || studio.scope.get()>{scope::dock(session, state, reading)}</Show>
        </div>
    }
}

/// The row that adds to the model.
fn tools(session: Session, state: MapState, level: Memo<Option<Level>>) -> impl IntoView {
    let form = state.studio.form;
    let pick = move |kind: Form, title: &'static str, about: &'static str| view! {
        <button type="button" title=about data-map-add-kind=title aria-expanded=move || (form.get() == Some(kind)).to_string()
            on:click=move |_| form.update(|form| *form = if *form == Some(kind) { None } else { Some(kind) })>{title}</button>
    };
    let writes = Memo::new(move |_| session.offers_command("map.add"));
    let whole = move || writes.get() && level.get() == Some(Level::Whole);
    let moved = Memo::new(move |_| state.opens(session) != places::opens(session));
    view! {
        <div class="dna-canvas-tools">
            {dna_kit::kept::switcher(session, places::MAPS)}
            <Show when=move || writes.get() && moved.get()>
                <button type="button" data-map-keep="open-here" title="This map opens from now on at this part of the workbook, with these values on the scope"
                    on:click=move |_| dna_kit::changes::told(session, places::open_here(session, state))>"Open this map here"</button>
            </Show>
            <Show when=move || writes.get() && level.get() != Some(Level::Sheets)>{add::form(session, state)}</Show>
            <Show when=whole>
                {pick(Form::Stock, "Stock…", "Something that fills and drains over time: a tank, a balance, a population")}
                {pick(Form::Memory, "Memory…", "Shows what another block was one tick ago: a sensor that is late, a delay")}
            </Show>
            <span class="dna-canvas-zoom">
                <button type="button" data-command="map.connections" title="Every connection as a list"
                    aria-pressed=move || state.listing.get().to_string() on:click=move |_| { let _ = session.command("map.connections"); }>"Connections"</button>
                <button type="button" data-command="map.zoom" aria-label="Smaller" on:click=move |_| invoke(session, "map.zoom", "out")>"−"</button>
                <button type="button" data-command="map.zoom" title="Fit the model in the window" on:click=move |_| invoke(session, "map.zoom", "fit")>
                    {move || format!("{}%", (state.studio.zoom.get() * 100.0).round())}
                </button>
                <button type="button" data-command="map.zoom" aria-label="Larger" on:click=move |_| invoke(session, "map.zoom", "in")>"+"</button>
                <Show when=move || writes.get()>
                    <button type="button" data-command="map.tidy" title="Put every block back where the wires lead"
                        disabled=move || { state.studio.moved.with(BTreeMap::is_empty) } on:click=move |_| { let _ = session.command("map.tidy"); }>"Tidy up"</button>
                </Show>
            </span>
        </div>
        {move || form.get().filter(|_| whole()).map(|kind| memory_form(session, state, kind))}
    }
}

fn memory_form(session: Session, state: MapState, kind: Form) -> impl IntoView {
    let name = NodeRef::<leptos::html::Input>::new();
    let start = NodeRef::<leptos::html::Input>::new();
    let next = NodeRef::<leptos::html::Input>::new();
    let text = |field: NodeRef<leptos::html::Input>| field.get_untracked().map(|field| field.value()).unwrap_or_default();
    let stock = kind == Form::Stock;
    name.on_load(|field| request_animation_frame(move || { let _ = field.focus(); }));
    view! {
        <form class="dna-canvas-form" data-map-form=if stock { "stock" } else { "memory" }
            on:submit=move |event| {
                event.prevent_default();
                invoke(session, "map.add-memory", NewMemory { name: text(name), start: text(start), next: text(next), stock });
            }
            on:keydown=move |event| if event.key() == "Escape" {
                event.stop_propagation();
                state.studio.form.set(None);
            }>
            <label>"Name"<input node_ref=name data-dna-action-field="" autocomplete="off" placeholder=if stock { "Level" } else { "Sensor" }/></label>
            <label>"Starts at"<input node_ref=start data-dna-action-field="" autocomplete="off" placeholder="0" size="8"/></label>
            <label class="dna-canvas-form-next">
                {if stock { "Gains in one unit of time" } else { "Shows, one tick later" }}
                <input node_ref=next data-dna-action-field="" autocomplete="off" spellcheck="false" placeholder=if stock { "Inflow - Outflow" } else { "Level" }/>
            </label>
            <button type="submit">{if stock { "Add stock" } else { "Add memory" }}</button>
        </form>
    }
}

/// A workbook without names and formulas says how to begin, and an empty one has models to look at.
fn start(session: Session, bare: bool) -> impl IntoView {
    view! {
        <div class="dna-canvas-start" data-map-start>
            <h2>"Build a model from blocks and wires"</h2>
            {(!bare).then(|| view! { <p>"This workbook has values, but no names, tables or formulas yet, so there is nothing to draw. Give a cell a name in the grid and it is a block here."</p> })}
            <p>"Type a line above, such as "<code>"Price = 120"</code>", and then "<code>"Revenue = Price * Units"</code>
                ". Each line is a block, and each name a formula reads is a wire. The blocks are named cells of this workbook."</p>
            <p>"For something that changes over time, add a stock. The model then gets a clock that you run, pause and step."</p>
            <h3>"Or start from a model that runs"</h3>
            <ul>
                {EXAMPLES.iter().map(|example| view! {
                    <li><button type="button" data-command="map.example" data-map-example=example.id
                        on:click=move |_| invoke(session, "map.example", example.id)>
                        <strong>{example.title}</strong><span>{example.about}</span>
                    </button></li>
                }).collect_view()}
            </ul>
        </div>
    }
}

/// What the pointer drags: a block, or a wire that starts at one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Block { index: usize, from: (f64, f64), at: (f64, f64), far: bool },
    Wire { from: usize, end: (f64, f64) },
}

fn board(session: Session, state: MapState, reading: Reading, formulas: Signal<u64>) -> impl IntoView {
    let studio = state.studio;
    let sheet = NodeRef::<leptos::html::Div>::new();
    let drag = RwSignal::new(None::<Drag>);
    // Where the pointer is on the canvas, in the canvas' own units.
    let point = move |x: i32, y: i32| sheet.get_untracked().map(|sheet| {
        let place = web_sys::Element::from(web_sys::HtmlElement::from(sheet)).get_bounding_client_rect();
        let zoom = studio.zoom.get_untracked();
        ((f64::from(x) - place.left()) / zoom, (f64::from(y) - place.top()) / zoom)
    }).unwrap_or_default();
    let moving = move |event: leptos::ev::PointerEvent| {
        let Some(now) = drag.get_untracked() else { return };
        let to = point(event.client_x(), event.client_y());
        match now {
            Drag::Block { index, from, at, far } => {
                let far = far || (to.0 - from.0).hypot(to.1 - from.1) > 5.0;
                drag.set(Some(Drag::Block { index, from, at, far }));
                if far && let Some(block) = reading.picture.with_untracked(|picture| picture.as_ref().and_then(|picture| picture.blocks.get(index).map(|block| word(picture.level, block)))) {
                    let place = ((at.0 + to.0 - from.0).max(4.0).round(), (at.1 + to.1 - from.1).max(4.0).round());
                    // A model that changes size under the hand is hard to arrange.
                    studio.fits.set(false);
                    studio.moved.update(|moved| { moved.insert(block, place); });
                }
            }
            Drag::Wire { from, .. } => drag.set(Some(Drag::Wire { from, end: to })),
        }
    };
    let drop = move |event: leptos::ev::PointerEvent| {
        let Some(done) = drag.get_untracked() else { return };
        drag.set(None);
        let to = point(event.client_x(), event.client_y());
        match done {
            // The click that ends the drag chooses the block. A change that is on its way then would be refused, so it comes after.
            Drag::Block { far: true, .. } => request_animation_frame(move || dna_kit::changes::soon(session, move || {
                let _ = session.command("map.keep-places");
                Ok(())
            })),
            Drag::Block { .. } => {}
            Drag::Wire { from, .. } => {
                let Some(picture) = reading.picture.get_untracked() else { return };
                let under = reading.layout.with_untracked(|layout| layout.places.iter().position(|place| {
                    (place.x..place.x + WIDTH).contains(&to.0) && (place.y..place.y + place.height).contains(&to.1)
                }));
                if under != Some(from) {
                    invoke(session, "map.connect", (picture.blocks[from].at(), under.map(|index| picture.blocks[index].at())));
                }
            }
        }
    };
    Effect::new(move |_| {
        reading.layout.with(|layout| (layout.width, layout.height));
        studio.scope.track();
        if studio.fits.get() {
            // The dock takes or gives its room first.
            request_animation_frame(move || fit(state));
        }
    });
    view! {
        <div class="dna-canvas-scroll" tabindex="0" aria-label="Model canvas" data-map-coverage="model" data-map-formulas=move || formulas.get()
            on:wheel=move |event| if event.ctrl_key() && event.delta_y() != 0.0 {
                event.prevent_default();
                invoke(session, "map.zoom", if event.delta_y() < 0.0 { "in" } else { "out" });
            }>
            <div class="dna-canvas-room" style:width=move || format!("{}px", reading.layout.with(|layout| layout.width) * studio.zoom.get())
                style:height=move || format!("{}px", reading.layout.with(|layout| layout.height) * studio.zoom.get())>
                <div class="dna-canvas-sheet" node_ref=sheet style:transform=move || format!("scale({})", studio.zoom.get())
                    style:width=move || format!("{}px", reading.layout.with(|layout| layout.width))
                    style:height=move || format!("{}px", reading.layout.with(|layout| layout.height))
                    data-map-node-count=move || reading.picture.with(|picture| picture.as_ref().map_or(0, |picture| picture.blocks.len()))
                    data-map-edge-count=move || reading.picture.with(|picture| picture.as_ref().map_or(0, |picture| picture.wires.len()))
                    on:pointermove=moving on:pointerup=drop on:pointercancel=move |_| drag.set(None)>
                    {wires(session, state, reading)}
                    <svg class="dna-canvas-wires" aria-hidden="true">
                        {move || drag.get().and_then(|drag| match drag {
                            Drag::Wire { from, end } => {
                                let place = reading.layout.with_untracked(|layout| layout.places.get(from).copied())?;
                                let (x, y) = (place.x + WIDTH, place.y + place.height / 2.0);
                                Some(view! { <path class="dna-wire dna-wire-new" d=format!("M{x} {y} C{} {y} {} {} {} {}", x + 50.0, end.0 - 50.0, end.1, end.0, end.1)/> })
                            }
                            Drag::Block { .. } => None,
                        })}
                    </svg>
                    <div class="dna-canvas-blocks" role="list" aria-label="Blocks">
                        {move || reading.picture.get().map(|picture| {
                            (0..picture.blocks.len()).map(|index| block(session, state, reading, &picture, index, drag, point)).collect::<Vec<_>>()
                        })}
                    </div>
                </div>
            </div>
        </div>
        {move || {
            let notes = reading.picture.with(|picture| picture.as_ref().map(|picture| picture.notes.clone())).unwrap_or_default();
            (!notes.is_empty()).then(|| view! {
                <div class="dna-canvas-notes">{notes.into_iter().map(|note| view! { <p data-map-note>{note}</p> }).collect_view()}</div>
            })
        }}
        {move || state.listing.get().then(|| connections(reading))}
    }
}

/// How a wire's value arrives, where that is not at once.
fn told(wire: &Wire) -> Option<&'static str> {
    match (wire.into, wire.step) {
        (Into::Next, _) => Some(" (next tick)"),
        (_, Some(Step::Before)) => Some(" (from the cell before)"),
        (_, Some(Step::After)) => Some(" (from the cell after)"),
        _ => None,
    }
}

/// The wires as sentences, for reading without the picture.
fn connections(reading: Reading) -> impl IntoView {
    let picture = reading.picture.get().unwrap_or_default();
    let label = |index: usize| picture.blocks[index].name.clone().unwrap_or_else(|| extent(picture.blocks[index].area));
    let count = picture.wires.len();
    let entries = picture.wires.iter().map(|wire| view! {
        <li>{label(wire.from)}<span aria-label="feeds">" → "</span>{label(wire.to)}{told(wire)}</li>
    }).collect_view();
    view! {
        <section class="dna-map-list dna-canvas-list" aria-label="Workbook connections"><h2>{format!("{count} connections")}</h2><ul>{entries}</ul></section>
    }
}

/// The block that the workbook's selection is on.
pub(super) fn chosen(session: Session, reading: Reading) -> Memo<Option<usize>> {
    Memo::new(move |_| {
        let at = session.active()?;
        reading.picture.with(|picture| picture.as_ref()?.block_at(at))
    })
}

fn wires(session: Session, state: MapState, reading: Reading) -> impl IntoView {
    let chosen = chosen(session, reading);
    let studio = state.studio;
    let lit = move |wire: Wire| {
        let circle = studio.lit.get()?;
        reading.picture.with(|picture| {
            let blocks = &picture.as_ref()?.loops.get(circle)?.blocks;
            let at = blocks.iter().position(|index| *index == wire.from)?;
            (blocks[(at + 1) % blocks.len()] == wire.to).then_some(())
        })
    };
    view! {
        <svg class="dna-canvas-wires" aria-hidden="true">
            {move || reading.picture.get().map(|picture| (0..picture.wires.len()).map(|index| {
                let wire = picture.wires[index];
                // A wire that closes a circle within one calculation looks different from one that waits for a tick.
                let circle = picture.loops.iter().any(|held| held.round == Round::Calculation && {
                    held.blocks.iter().position(|at| *at == wire.from).is_some_and(|at| held.blocks[(at + 1) % held.blocks.len()] == wire.to)
                });
                let path = Memo::new(move |_| reading.layout.with(|layout| layout.wires.get(index).cloned().unwrap_or_default()));
                view! {
                    <g class="dna-wire-group" class:dna-wire-circle=circle class:dna-wire-next={wire.into == Into::Next} class:dna-wire-dynamic=wire.dynamic
                        class:dna-wire-back=move || path.with(|path| path.back)
                        class:dna-wire-lit=move || lit(wire).is_some()
                        class:dna-wire-near=move || chosen.get().is_some_and(|at| at == wire.from || at == wire.to)>
                        <path class="dna-wire" d=move || path.with(|path| path.line.clone())/>
                        <path class="dna-wire-head" d=move || path.with(|path| format!("M{} {}l-8 -4.5v9z", path.end.0, path.end.1))/>
                    </g>
                }
            }).collect_view())}
        </svg>
    }
}

fn block<P: Fn(i32, i32) -> (f64, f64) + Copy + 'static>(
    session: Session, state: MapState, reading: Reading, picture: &Picture, index: usize, drag: RwSignal<Option<Drag>>,
    point: P,
) -> impl IntoView + use<P> {
    let studio = state.studio;
    let held = picture.blocks[index].clone();
    let at = held.at();
    let kind = held.kind;
    let (area, fails) = (held.area, held.fails);
    let known = held.name.clone().unwrap_or_else(|| place(session, held.area));
    // What the block is called: its name, else the text beside its cells with their address after it.
    let caption = Memo::new(move |_| reading.captions.with(|captions| captions.get(&held.area).cloned()));
    let label = { let known = known.clone(); move || caption.get().unwrap_or_else(|| known.clone()) };
    let beside = { let known = known.clone(); move || caption.get().map(|_| known.clone()) };
    let chosen = chosen(session, reading);
    let lit = move || studio.lit.get().is_some_and(|circle| {
        reading.picture.with(|picture| picture.as_ref().and_then(|picture| picture.loops.get(circle)).is_some_and(|held| held.blocks.contains(&index)))
    });
    let spot = Memo::new(move |_| reading.layout.with(|layout| layout.places.get(index).copied().unwrap_or_default()));
    let cell = move |at: Key| reading.values.with(|values| values.get(&at).cloned());
    let single = held.single() && kind != Kind::Missing;
    let shown = Memo::new(move |_| single.then(|| cell(at)).flatten().map(|cell| (said(&cell), matches!(cell.shown.value, calc_skin::RawValue::Error(_)))));
    let under = described(picture, &held);
    let channel = Memo::new(move |_| studio.probes.with(|probes| probes.iter().position(|probe| *probe == at)));
    let missing = held.name.clone().filter(|_| kind == Kind::Missing);
    let scope = match kind {
        Kind::Sheet => Some(Scope::Sheet(Sheet(at.0, at.1))),
        Kind::Region | Kind::Table => Some(Scope::Block(held.area)),
        _ => None,
    };
    // A hidden worksheet can't be selected, so a press opens it.
    let hidden = kind == Kind::Sheet && session.summary().is_some_and(|summary| summary.sheets.iter().any(|entry| entry.sheet == Sheet(at.0, at.1) && !entry.visible));
    let command = if missing.is_some() { "map.define" } else if hidden { "map.open" } else { "map.select" };
    let title = format!("{known}\n{}", if missing.is_some() { "A formula reads this name. Press to add it.".into() } else if single { format!("{} · {}", place(session, held.area), held.entry) } else { under.clone() });
    let spark = move || {
        let shows = kind.remembers() || channel.get().is_some();
        let line = if kind == Kind::Run {
            // A filled formula is a series of its own: along the row or down the column.
            reading.values.with(|values| {
                let cells = (held.area.0.2..=held.area.1.2).flat_map(|row| (held.area.0.3..=held.area.1.3).map(move |column| Key(at.0, at.1, row, column)));
                let series: Vec<f64> = cells.take(LINE_CELLS as usize + 1).map(|at| values.get(&at).and_then(number).unwrap_or(f64::NAN)).collect();
                (series.len() as u64 <= LINE_CELLS && series.iter().filter(|value| value.is_finite()).count() > 1).then(|| recording::spark(&series))
            })
        } else {
            shows.then(|| studio.recording.with(|recording| recording.now.series.get(&at).map(|series| recording::spark(series)))).flatten()
        };
        view! { <svg class="dna-block-spark" viewBox="0 0 100 20" preserveAspectRatio="none" aria-hidden="true"><path d=line.unwrap_or_default()/></svg> }
    };
    let name = known.clone();
    view! {
        <div class=format!("dna-block dna-block-{}", kind.word()) role="listitem" class:dna-block-chosen=move || chosen.get() == Some(index) class:dna-block-lit=lit
            style:left=move || format!("{}px", spot.get().x) style:top=move || format!("{}px", spot.get().y)
            style:width=format!("{WIDTH}px") style:height=move || format!("{}px", spot.get().height)>
            <button type="button" class="dna-block-face" title=title data-command=command data-map-node=kind_word(kind) data-map-name=name
                aria-pressed=move || (chosen.get() == Some(index)).to_string()
                on:pointerdown=move |event| if event.button() == 0 {
                    let place = spot.get_untracked();
                    drag.set(Some(Drag::Block { index, from: point(event.client_x(), event.client_y()), at: (place.x, place.y), far: false }));
                }
                on:dblclick=move |_| match scope {
                    Some(scope) => invoke(session, "map.open", scope),
                    None => if single && kind != Kind::Clock { let _ = session.command("map.edit"); },
                }
                on:click=move |_| match (&missing, scope) {
                    (Some(name), _) => invoke(session, "map.define", name),
                    (_, Some(scope)) if hidden => invoke(session, "map.open", scope),
                    // A worksheet keeps the cell that is selected on it.
                    (_, Some(Scope::Sheet(sheet))) => session.navigate(Target::Source(SourceRef::Sheet(sheet))),
                    _ if single => invoke(session, "map.select", at),
                    _ => invoke(session, "map.select", area),
                }>
                <span class="dna-block-head"><strong>{label}</strong>{move || beside().map(|place| view! { <small>{place}</small> })}{mark(kind).map(|mark| view! { <i aria-hidden="true">{mark}</i> })}</span>
                {single.then(|| view! {
                    <b class="dna-map-value" class:dna-map-error=move || shown.get().is_some_and(|(_, error)| error) data-map-value>
                        {move || shown.get().map(|(text, _)| text)}
                    </b>
                })}
                <span class="dna-block-under" class:dna-map-error=fails>{under}</span>
                {(kind.remembers() || kind == Kind::Run).then_some(spark)}
            </button>
            {(!kind.remembers() && single && kind != Kind::Clock).then(|| view! { <span class="dna-block-corner">{spark}</span> })}
            {scope.map(|scope| view! {
                <button type="button" class="dna-block-open" data-command="map.open" title="Open it on a picture of its own (Enter)"
                    aria-label=format!("Open {known}") on:click=move |_| invoke(session, "map.open", scope)>"⤢"</button>
            })}
            {single.then(|| {
                let own = held.name.clone().unwrap_or_else(|| a1(at));
                view! {
                    <button type="button" class="dna-block-port" data-map-probe=own.clone() data-command="map.probe" title="Click: put on the scope. Drag: draw a wire"
                        aria-label=format!("Put {own} on the scope") aria-pressed=move || channel.get().is_some().to_string()
                        data-channel=move || channel.get().map(|channel| (channel + 1).to_string())
                        on:pointerdown=move |event| if event.button() == 0 {
                            event.stop_propagation();
                            drag.set(Some(Drag::Wire { from: index, end: point(event.client_x(), event.client_y()) }));
                        }
                        on:click=move |_| invoke(session, "map.probe", at)></button>
                }
            })}
        </div>
    }
}

/// An address as the picture needs it: a picture of one worksheet doesn't repeat that worksheet's name on every block.
fn place(session: Session, area: Area) -> String {
    let whole = session.local::<MapState>().scope(session) == Scope::Book;
    let several = session.summary().is_some_and(|summary| summary.sheets.iter().filter(|entry| entry.worksheet).count() > 1);
    if whole && several { format!("{}!{}", sheet_name(session, Sheet(area.0.0, area.0.1)), extent(area)) } else { extent(area) }
}

/// What the cell shows, and "Empty" for nothing. A long number has fewer digits, as Excel shows it in a narrow
/// column, so that it can be read while it changes. The panel has the cell's own text.
fn said(cell: &WorkbookCell) -> String {
    const DIGITS: f64 = 9.0;
    if cell.text.is_empty() {
        return "Empty".into();
    }
    Some(&cell.text).filter(|_| cell.general_number)
        .and_then(|text| calc_skin::narrow_general(text, DIGITS, &|text| text.chars().count() as f64))
        .unwrap_or_else(|| cell.text.clone())
}

fn mark(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Stock => Some("Σ"),
        Kind::Memory => Some("z⁻¹"),
        Kind::Clock => Some("◷"),
        Kind::Formula => Some("ƒ"),
        Kind::Run => Some("ƒ…"),
        Kind::Table => Some("▤"),
        _ => None,
    }
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Value => "port",
        kind => kind.word(),
    }
}

/// The line below a block's value.
fn described(picture: &Picture, block: &Block) -> String {
    let name = block.name.as_deref().unwrap_or_default();
    match block.kind {
        Kind::Value => String::new(),
        Kind::Formula => block.entry.clone(),
        Kind::Stock => {
            let adds = blocks::added(&block.entry, name).unwrap_or_default();
            // The size of a tick is the same for every stock, so the block leaves it out.
            let step = picture.clock.and_then(|clock| clock.step).and_then(|step| picture.name_of(step));
            let plain = step.and_then(|step| adds.strip_prefix('+')?.trim_start().strip_prefix(step)?.trim_start().strip_prefix('*')).map(|text| {
                let text = text.trim();
                let inside = text.strip_prefix('(').and_then(|text| text.strip_suffix(')')).filter(|text| !text.contains(['(', ')']));
                format!("gains {}", inside.unwrap_or(text))
            });
            plain.unwrap_or(adds)
        }
        Kind::Memory => format!("was {} one tick ago", block.entry.trim_start_matches('=')),
        Kind::Clock => String::new(),
        Kind::Range => "Range".into(),
        Kind::Run => match block.step {
            Some(_) => format!("↻ {}", block.entry),
            None => block.entry.clone(),
        },
        Kind::Table => format!("Table, {}", block.note.as_deref().unwrap_or_default()),
        Kind::Sheet | Kind::Region => block.note.clone().unwrap_or_default(),
        Kind::Missing => "Not in the workbook yet".into(),
    }
}

/// Changes the size of the model on the canvas: `in`, `out`, or `fit` to keep it as large as the window allows.
pub(super) fn zoom(state: MapState, way: &str) {
    let studio = state.studio;
    let now = studio.zoom.get_untracked();
    studio.fits.set(!matches!(way, "in" | "out"));
    match way {
        "in" => studio.zoom.set((now * 1.15).min(2.0)),
        "out" => studio.zoom.set((now / 1.15).max(0.35)),
        _ => fit(state),
    }
}

/// A model larger than the window is drawn smaller, as long as it can still be read.
fn fit(state: MapState) {
    let size = state.studio.reading.try_get_untracked().flatten().and_then(|reading| reading.layout.try_with_untracked(|layout| (layout.width, layout.height)));
    if let Some((width, height)) = size.filter(|(width, _)| *width > 0.0)
        && let Some((across, down)) = room()
    {
        let _ = state.studio.zoom.try_set((across / width).min(down / height).clamp(0.6, 1.0));
    }
}

/// The size of the window on the canvas.
fn room() -> Option<(f64, f64)> {
    #[cfg(target_arch = "wasm32")]
    {
        let room = document().query_selector(".dna-canvas-scroll").ok()??;
        Some((f64::from(room.client_width()), f64::from(room.client_height())))
    }
    #[cfg(not(target_arch = "wasm32"))]
    None
}
