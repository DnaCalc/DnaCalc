//! The lanes and their cards.

use crate::edits;
use crate::model::{Axis, Card, Field, Group, Place, grouped};
use crate::reading::{Drawn, OTHER, Reading};
use crate::state::State;
use crate::row;
use dna_kit::Session;
use dna_kit::changes::told;
use leptos::prelude::*;
use leptos::web_sys;
use leptos::wasm_bindgen::JsCast;
use std::sync::Arc;

/// How many more cards a lane shows each time.
const MORE: u32 = 50;

pub(crate) fn page(session: Session, state: State, reading: Reading) -> impl IntoView {
    let drawn = reading.drawn;
    let across = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().is_some_and(|drawn| drawn.plan.bands.is_some())));
    let count = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().map_or(1, |drawn| shown_lanes(drawn).len())));
    // The box that scrolls stays while what is in it is drawn anew.
    view! {
        {move || reading.gone.get().map(|name| view! { <p class="dna-board-note" role="status" data-board="gone">{format!("The list {name} of this board has no rows now, or it is not in the workbook any more. Its cards come back with its rows. You can choose another list above.")}</p> })}
        {move || reading.refused.get().map(|reason| view! { <p class="dna-board-note" role="alert">{reason}</p> })}
        {move || drawn.with(|drawn| drawn.as_ref().and_then(|drawn| note(session, drawn))).map(|note| view! { <p class="dna-board-note" role="status" data-board="stays">{note}</p> })}
        <div class="dna-board-lanes" class:dna-board-across=move || across.get() style:--lanes=move || count.get().to_string()
            aria-busy=move || drawn.with(Option::is_none).to_string()>
            {move || reading.gone.with(Option::is_none).then(|| drawn.get()).flatten().map(|drawn| if drawn.plan.bands.is_some() {
                bands(session, state, Arc::new(drawn)).into_any()
            } else {
                plain(session, state, Arc::new(drawn)).into_any()
            })}
        </div>
    }
}

/// Why cards can't be moved, where they can't.
fn note(session: Session, drawn: &Drawn) -> Option<String> {
    let told = |axis: Axis| edits::hold(session, drawn, axis).map(|hold| hold.told(&drawn.source, axis.column));
    let Some(bands) = drawn.plan.bands else { return told(drawn.plan.lanes) };
    let (lanes, across) = (told(drawn.plan.lanes), told(bands));
    match (lanes, across) {
        (Some(lanes), None) => Some(format!("{lanes} A card can still go to another row across.")),
        (lanes, across) => lanes.or(across),
    }
}

/// The lanes that are drawn: with their places in the answer. The last one of the answer has all other values, and
/// is drawn when there are any.
fn shown_lanes(drawn: &Drawn) -> Vec<(usize, Option<&Group>)> {
    let own = drawn.lanes.iter().enumerate().map(|(at, lane)| (at, Some(lane)));
    let other = drawn.places.last().is_some_and(|places| places.iter().any(|place| place.count > 0)) || !drawn.other.is_empty();
    own.chain(other.then_some((drawn.lanes.len(), None))).collect()
}

fn lane_name(drawn: &Drawn, lane: Option<&Group>) -> String {
    match lane {
        Some(lane) => shortened(edits::called(&lane.text)),
        None => format!("{} more values", drawn.other.len().max(1)),
    }
}

/// The name of a lane can be a whole paragraph of its column.
fn shortened(text: &str) -> String {
    if text.chars().count() <= 90 { text.to_owned() } else { text.chars().take(80).chain(['…']).collect() }
}

fn head(state: State, drawn: &Drawn, at: usize, lane: Option<&Group>) -> impl IntoView + use<> {
    let place = if drawn.plan.bands.is_some() { drawn.lane_sums.get(at) } else { drawn.places.get(at).and_then(|places| places.first()) };
    let count = place.map_or(0, |place| place.count);
    let total = drawn.plan.total.and(place).map(|place| place.total.clone());
    let of = drawn.plan.total.map(|column| format!("Total of {}", drawn.source.columns[column]));
    let every = lane.is_none().then(|| drawn.other.len() + drawn.lanes.len() <= 60);
    let figures = lane.map(|lane| crate::figures::lane(lane.entry.clone()));
    view! {
        <header>
            <strong>{lane_name(drawn, lane)}</strong>
            <span class="dna-board-count">{grouped(count)}</span>
            {total.map(|total| view! { <span class="dna-board-total" data-board-total title=of>{total}</span> })}
            {(every == Some(true)).then(|| view! {
                <button type="button" class="dna-board-quiet" data-board="every" on:click=move |_| state.every.set(true)>"Show each"</button>
            })}
        </header>
        {figures}
    }
}

fn plain(session: Session, state: State, drawn: Arc<Drawn>) -> impl IntoView {
    let lanes = shown_lanes(&drawn).into_iter().map(|(at, lane)| {
        let place = drawn.places.get(at).and_then(|places| places.first()).cloned().unwrap_or_default();
        let inside = view! {
            {head(state, &drawn, at, lane)}
            {cards(session, state, &drawn, at, lane, None, &place)}
        }.into_any();
        lane_box(session, state, drawn.clone(), lane.cloned(), None, inside)
    }).collect_view();
    view! { {lanes}{new_lane(session, state, drawn.clone())} }
}

/// The board with rows across the lanes, one for each value of a second column.
fn bands(session: Session, state: State, drawn: Arc<Drawn>) -> impl IntoView {
    let lanes = shown_lanes(&drawn);
    let heads = lanes.iter().map(|(at, lane)| view! {
        <div class="dna-board-head" data-board-head=lane_name(&drawn, *lane)>{head(state, &drawn, *at, *lane)}</div>
    }).collect_view();
    let other = drawn.places.iter().any(|places| places.last().is_some_and(|place| place.count > 0));
    let rows = drawn.bands.iter().map(Some).chain(other.then_some(None)).enumerate().map(|(index, band)| {
        let index = if band.is_some() { index } else { drawn.bands.len() };
        let name = band.map_or_else(|| format!("{} more values", drawn.other_bands.len().max(1)), |band| shortened(edits::called(&band.text)));
        let sum = drawn.band_sums.get(index).cloned().unwrap_or_default();
        let total = drawn.plan.total.map(|_| sum.total);
        let places = lanes.iter().map(|(at, lane)| {
            let place = drawn.places.get(*at).and_then(|places| places.get(index)).cloned().unwrap_or_default();
            let total = drawn.plan.total.is_some().then(|| place.total.clone()).filter(|_| place.count > 0);
            let inside = view! {
                {(place.count > 0).then(|| view! {
                        <p class="dna-board-place"><span class="dna-board-count">{grouped(place.count)}</span>
                            {total.map(|total| view! { <span class="dna-board-total" data-board-total>{total}</span> })}</p>
                })}
                {cards(session, state, &drawn, *at, *lane, Some((index, band)), &place)}
            }.into_any();
            lane_box(session, state, drawn.clone(), lane.cloned(), Some((index, band.cloned())), inside)
        }).collect_view();
        view! {
            <h2 class="dna-board-band" data-board-band=name.clone()><span>{name.clone()}<small>{grouped(sum.count)}</small>{total.map(|total| view! { <small>{total}</small> })}</span>
                {band.map(|band| crate::figures::across(band.entry.clone()))}</h2>
            {places}
        }
    }).collect_view();
    view! { {heads}{rows} }
}

/// A lane, or the part of one in a band: cards are dropped on it.
fn lane_box(
    session: Session, state: State, drawn: Arc<Drawn>, lane: Option<Group>, band: Option<(usize, Option<Group>)>, inside: AnyView,
) -> impl IntoView {
    let name = lane_name(&drawn, lane.as_ref());
    let over = RwSignal::new(false);
    let open = lane.is_some() && !matches!(band, Some((_, None)));
    let lanes_take = edits::hold(session, &drawn, drawn.plan.lanes).is_none();
    let bands_take = drawn.plan.bands.is_some_and(|axis| edits::hold(session, &drawn, axis).is_none());
    // Where only one of the two can be changed, a card goes along that one.
    let here = drawn.places.iter().zip(&drawn.lanes).find(|(_, own)| Some(*own) == lane.as_ref())
        .map(|(places, _)| places.iter().flat_map(|place| place.rows.iter().copied()).collect::<Vec<u32>>()).unwrap_or_default();
    view! {
        <section class="dna-board-lane" class:dna-board-over=move || over.get() class:dna-board-rest=lane.is_none()
            aria-label=name.clone() data-board-lane=name.clone()
            on:dragover=move |event| if open && state.dragging.get_untracked().is_some_and(|row| lanes_take || bands_take && here.contains(&row)) {
                event.prevent_default();
                over.set(true);
            }
            on:dragleave=move |_| over.set(false)
            on:drop=move |event| {
                event.prevent_default();
                over.set(false);
                if let (Some(row), Some(lane)) = (state.dragging.get_untracked(), &lane) {
                    state.dragging.set(None);
                    edits::move_card(session, state, &drawn, row, lane, band.as_ref().and_then(|(_, band)| band.as_ref()));
                }
            }>
            {inside}
        </section>
    }
}

fn cards(
    session: Session, state: State, drawn: &Arc<Drawn>, at: usize, lane: Option<&Group>, band: Option<(usize, Option<&Group>)>, place: &Place,
) -> impl IntoView + use<> {
    let cards = place.rows.iter().filter_map(|row| drawn.cards.get(row))
        .map(|card| self::card(session, state, drawn, at, band.map(|(index, _)| index), card)).collect_view();
    let rest = place.count.saturating_sub(place.rows.len() as u32);
    let key = lane.map_or_else(|| OTHER.to_owned(), |lane| lane.text.clone());
    let (now, last) = (place.rows.len() as u32, place.rows.last().copied());
    let first = at == 0 && band.is_none_or(|(index, _)| index == 0);
    let room = lane.is_some_and(|lane| edits::adds(drawn.plan.lanes, lane))
        && band.is_none_or(|(_, band)| band.zip(drawn.plan.bands).is_some_and(|(band, axis)| edits::adds(axis, band))) && edits::grows(session, drawn) && !drawn.plan.lanes.month;
    view! {
        {cards}
        {(rest > 0).then(|| view! {
            <button type="button" class="dna-board-quiet" data-board="more"
                on:click=move |_| state.more.update(|more| { more.insert(key.clone(), now + MORE); })>
                {format!("Show {} more of {}", grouped(rest.min(MORE)), grouped(rest))}
            </button>
        })}
        {room.then(|| new_card(session, state, drawn.clone(), lane.cloned().unwrap_or_default(), band.and_then(|(_, band)| band.cloned()), first, last))}
    }
}

/// The end of a lane: a button, and the field it opens. Enter adds the card and leaves the field open for the next.
fn new_card(session: Session, state: State, drawn: Arc<Drawn>, lane: Group, band: Option<Group>, first: bool, last: Option<u32>) -> impl IntoView {
    let spot = (lane.text.clone(), band.as_ref().map(|band| band.text.clone()).unwrap_or_default());
    let known = |spot: &(String, String)| drawn.lanes.iter().any(|lane| lane.text == spot.0)
        && (drawn.plan.bands.is_none() || drawn.bands.iter().any(|band| band.text == spot.1));
    // A card asked for with the keyboard goes to the lane of the last card; where that is gone, to the first.
    let open = state.adding.get().is_some_and(|adding| adding == spot || first && !known(&adding));
    let title = drawn.source.columns[drawn.plan.title].clone();
    if !open {
        let name = edits::called(&lane.text).to_owned();
        return view! {
            <button type="button" class="dna-board-add" data-board-add=name.clone() aria-label=format!("Add a card to {name}") on:click=move |_| {
                state.draft.set(String::new());
                state.adding.set(Some(spot.clone()));
            }>"+ Card"</button>
        }.into_any();
    }
    let field = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| if let Some(field) = field.get() { let _ = field.focus(); });
    let add = move || {
        let text = state.draft.get_untracked();
        if text.trim().is_empty() {
            state.adding.set(None);
            return;
        }
        match edits::add_card(session, state, &drawn, text.trim(), &lane, band.as_ref()) {
            Ok(()) => {}
            Err(reason) => told(session, Err(reason)),
        }
    };
    view! {
        <input type="text" class="dna-board-new" node_ref=field data-board="new-card" placeholder=format!("{title}, then Enter") aria-label=format!("{title} of the new card")
            prop:value=move || state.draft.get()
            on:input=move |event| state.draft.set(event_target_value(&event))
            on:keydown=move |event| {
                event.stop_propagation();
                match event.key().as_str() {
                    "Enter" => { event.prevent_default(); add(); }
                    // The keys go on from the last card of the lane.
                    "Escape" => {
                        event.prevent_default();
                        state.follow.set(last);
                        state.adding.set(None);
                    }
                    _ => {}
                }
            } />
    }.into_any()
}

/// The last thing on the board: a new lane.
fn new_lane(session: Session, state: State, drawn: Arc<Drawn>) -> Option<impl IntoView> {
    let open = edits::takes(&drawn, drawn.plan.lanes) && edits::grows(session, &drawn);
    open.then(|| view! {
        <div class="dna-board-lane dna-board-lane-new">
            {move || if state.naming_lane.get() {
                let field = NodeRef::<leptos::html::Input>::new();
                Effect::new(move |_| if let Some(field) = field.get() { let _ = field.focus(); });
                let drawn = drawn.clone();
                view! {
                    <input type="text" class="dna-board-new" node_ref=field data-board="new-lane" placeholder="Name of the lane, then Enter" aria-label="Name of the new lane"
                        on:keydown=move |event| {
                            event.stop_propagation();
                            match event.key().as_str() {
                                "Enter" => {
                                    event.prevent_default();
                                    match edits::add_lane(session, state, &drawn, &event_target_value(&event)) {
                                        Ok(()) => state.naming_lane.set(false),
                                        Err(reason) => told(session, Err(reason)),
                                    }
                                }
                                "Escape" => { event.prevent_default(); state.naming_lane.set(false); }
                                _ => {}
                            }
                        } />
                }.into_any()
            } else {
                view! { <button type="button" class="dna-board-add" data-board="add-lane" on:click=move |_| state.naming_lane.set(true)>"+ Lane"</button> }.into_any()
            }}
        </div>
    })
}

/// A field with what the worksheet's conditional formatting makes of its cell.
fn value(field: &Field) -> AnyView {
    let text = field.text.clone();
    let Some(rule) = field.rule.as_deref() else { return view! { <dd>{text}</dd> }.into_any() };
    let color = |[red, green, blue]: [u8; 3]| format!("rgb({red} {green} {blue})");
    // On a color of the worksheet the text is dark, as it is there, unless the rule says another.
    let ink = rule.fill.map(|_| rule.ink.map_or_else(|| "#1a1a1a".to_owned(), color));
    let bar = rule.bar.as_ref().map(|bar| {
        let (from, wide) = match bar.axis {
            Some(axis) if bar.negative => ((axis - bar.fraction * axis).max(0.0), bar.fraction * axis),
            Some(axis) => (axis, bar.fraction * (1.0 - axis)),
            None => (0.0, bar.fraction),
        };
        view! { <i style:left=format!("{:.1}%", from * 100.0) style:width=format!("{:.1}%", wide * 100.0) style:background=color(bar.rgb)></i> }
    });
    let icon = rule.icon.as_ref().and_then(dna_grid::icon_image).map(|image| view! { <b style:background-image=image></b> });
    view! { <dd class="dna-board-rule" style:background=rule.fill.map(color) style:color=ink data-board-rule>{bar}{icon}<span>{(!rule.hides_text).then_some(text)}</span></dd> }.into_any()
}

fn card(session: Session, state: State, drawn: &Arc<Drawn>, at: usize, band: Option<usize>, card: &Card) -> impl IntoView + use<> {
    let row = card.row;
    let source = &drawn.source;
    let Axis { column, .. } = drawn.plan.lanes;
    let stays = edits::stays(session, drawn, card);
    // A single card with a formula says so itself. What is so for all of them stands above the lanes.
    let why = stays.clone().filter(|_| edits::hold(session, drawn, drawn.plan.lanes).is_none());
    // The color the sheet gives the group's cell, by hand or by a rule.
    let fill = card.fields[column].fill.map(|[red, green, blue]| format!("rgb({red} {green} {blue})"));
    let cell = source.cell(row, column);
    let heading = match card.fields[drawn.plan.title].text.as_str() {
        "" => format!("Row {row}"),
        text => text.to_owned(),
    };
    let fields = drawn.plan.fields.iter().filter(|field| !card.fields[**field].text.is_empty())
        .map(|field| view! { <dt>{source.columns[*field].clone()}</dt>{value(&card.fields[*field])} })
        .collect_view();
    let active = Memo::new(move |_| session.active().is_some_and(|own| (own.0, own.1, own.2) == (cell.0, cell.1, cell.2)));
    let element = NodeRef::<leptos::html::Article>::new();
    Effect::new(move |_| {
        // The card may be drawn more than once for a change. Each time the element that has the keys goes, or becomes another card.
        // A person who types one card after the other, or is in the Row panel, keeps them where they are.
        if let Some(element) = element.get() && state.follow.get() == Some(row) && state.adding.get_untracked().is_none()
            && document().active_element().is_none_or(|active| active.tag_name() == "BODY" || active.has_attribute("data-board-card"))
        {
            let _ = element.focus();
        }
    });
    let spot = (
        drawn.lanes.get(at).map_or_else(|| OTHER.to_owned(), |lane| lane.text.clone()),
        band.map(|band| drawn.bands.get(band).map_or_else(|| OTHER.to_owned(), |band| band.text.clone())).unwrap_or_default(),
    );
    let own = drawn.clone();
    view! {
        <article class="dna-board-card" node_ref=element tabindex="0" data-board-card=row
            draggable=stays.is_none().to_string() title=why style:border-inline-start-color=fill aria-current=move || active.get().to_string()
            on:focus=move |_| {
                state.here.set(Some(spot.clone()));
                state.follow.set(Some(row));
                session.select_cell(cell);
            }
            on:dblclick=move |_| row::open(session)
            on:dragstart=move |_| state.dragging.set(Some(row))
            on:dragend=move |_| state.dragging.set(None)
            on:keydown=move |event| if keys(session, state, &own, at, band, row, stays.as_deref(), &event) {
                event.prevent_default();
                event.stop_propagation();
            }>
            <h3>{heading}</h3>
            {crate::figures::card(row)}
            <dl>{fields}</dl>
        </article>
    }
}

/// The keys of a card: arrows go to the next one, and with Ctrl they take it along to the next lane.
#[allow(clippy::too_many_arguments)]
fn keys(session: Session, state: State, drawn: &Drawn, at: usize, band: Option<usize>, row: u32, stays: Option<&str>, event: &web_sys::KeyboardEvent) -> bool {
    if event.alt_key() || event.meta_key() || event.shift_key() {
        return false;
    }
    let sideways = match event.key().as_str() { "ArrowLeft" => -1, "ArrowRight" => 1, _ => 0 };
    let along = match event.key().as_str() { "ArrowUp" => -1, "ArrowDown" => 1, _ => 0 };
    let own = band.unwrap_or(0);
    if event.ctrl_key() {
        if sideways == 0 {
            return false;
        }
        if let Some(reason) = stays {
            told(session, Err(reason.to_owned()));
            return true;
        }
        if let Some(lane) = at.checked_add_signed(sideways).and_then(|next| drawn.lanes.get(next)) {
            edits::move_card(session, state, drawn, row, lane, None);
        }
        return true;
    }
    if event.key() == "Enter" {
        row::open(session);
        return true;
    }
    let next = if along != 0 {
        // Up and down go on in the next band.
        let lane: Vec<u32> = drawn.places[at].iter().flat_map(|place| place.rows.iter().copied()).collect();
        lane.iter().position(|own| *own == row).and_then(|place| lane.get(place.checked_add_signed(along)?)).copied()
    } else if sideways != 0 {
        let place = drawn.places[at][own].rows.iter().position(|own| *own == row).unwrap_or(0);
        let lanes: Vec<usize> = if sideways < 0 { (0..at).rev().collect() } else { (at + 1..drawn.places.len()).collect() };
        lanes.into_iter().map(|lane| &drawn.places[lane][own].rows).find(|rows| !rows.is_empty()).map(|rows| rows[place.min(rows.len() - 1)])
    } else {
        return false;
    };
    if let Some(next) = next && let Some(element) = event.current_target().and_then(|element| element.dyn_into::<web_sys::Element>().ok())
        && let Ok(Some(board)) = element.closest(".dna-board")
        && let Ok(Some(card)) = board.query_selector(&format!("[data-board-card='{next}']"))
    {
        let _ = card.unchecked_into::<web_sys::HtmlElement>().focus();
    }
    true
}

