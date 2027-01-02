//! The bar above the lanes: which list, what makes the lanes, and what a card shows.

use crate::model::{self, Fact, Source, grouped};
use crate::reading::{Read, Reading};
use crate::row;
use crate::state::{BOARDS, Fixed, Named, State};
use dna_kit::Session;
use leptos::prelude::*;

/// A column as a choice of the bar: a date stands for its months.
fn value(source: &Source, column: usize, fact: &Fact) -> (String, String) {
    let name = &source.columns[column];
    if fact.date { (format!("month:{name}"), format!("{name}, by month")) } else { (format!("value:{name}"), name.clone()) }
}

fn named(value: &str) -> Option<Named> {
    let (kind, column) = value.split_once(':')?;
    Some(Named { column: column.into(), month: kind == "month" })
}

pub(crate) fn bar(session: Session, state: State, reading: Reading) -> impl IntoView {
    let lists = Memo::new(move |_| reading.lists.with(|lists| {
        lists.as_ref().map(|lists| lists.all.iter().map(|list| (list.name.clone(), list.rows())).collect::<Vec<_>>()).unwrap_or_default()
    }));
    let own = Memo::new(move |_| reading.read.with(|read| read.as_ref().map(|read| read.source.name.clone())));
    // The choices are made anew for another list or other columns, and stay while cards move.
    let read = Memo::new(move |_| reading.read.with(|read| read.as_ref().map(|read| {
        (read.source.name.clone(), read.source.columns.clone(), read.facts.iter().map(|fact| (fact.date, fact.lanes(), fact.adds())).collect::<Vec<_>>())
    })));
    let search = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |before: Option<u32>| {
        let now = state.find.get();
        if before.is_some_and(|before| before != now) && let Some(search) = search.get_untracked() {
            let _ = search.focus();
            search.select();
        }
        now
    });
    let count = move || reading.read.with(|read| read.as_ref().map(|read| model::rows_text(&read.source, &read.facts))).map(|all| {
        let found = state.only.with(|only| !only.all()).then(|| reading.drawn.with(|drawn| drawn.as_ref().map(|drawn| drawn.rows()))).flatten();
        match found {
            Some(found) => format!("{} of {all}", grouped(found)),
            None => all,
        }
    });
    view! {
        <div class="dna-board-tools">
            {(!state.own).then(|| view! {
                {dna_kit::kept::switcher(session, BOARDS)}
                <label>"List "
                    <select data-board="table" on:change=move |event| match event_target_value(&event) {
                        // The page that makes a new list says how it is kept.
                        new if new.is_empty() => state.go(Some(new)),
                        name => {
                            state.choose(name);
                            state.keep(session);
                        }
                    }>
                        {move || lists.get().into_iter().map(|(name, _)| {
                            let selected = own.get().as_ref() == Some(&name);
                            view! { <option value=name.clone() prop:selected=selected>{name.clone()}</option> }
                        }).collect_view()}
                        {move || reading.gone.get().map(|name| view! { <option value=name.clone() prop:selected=true>{name.clone()}</option> })}
                        <option value="">"New list…"</option>
                    </select>
                </label>
            })}
            {move || read.get().map(|_| choices(session, state, reading))}
            <label class="dna-board-search">
                <input type="search" node_ref=search data-board="search" placeholder="Find cards" aria-label="Find cards with this text"
                    prop:value=move || state.only.with(|only| only.search.clone())
                    on:input=move |event| state.only.update(|only| only.search = event_target_value(&event))
                    on:keydown=move |event| if event.key() == "Escape" {
                        event.stop_propagation();
                        state.only.update(|only| only.search.clear());
                    } />
            </label>
            {move || state.only.with(|only| only.value.clone()).map(|(column, value)| {
                let name = read.with(|read| read.as_ref().and_then(|(_, columns, _)| columns.get(column).cloned())).unwrap_or_default();
                let text = if value.is_empty() { "(Blank)".to_owned() } else { value.trim_start_matches('\'').to_owned() };
                view! {
                    <button type="button" class="dna-board-chip" data-board="only" title="Show all rows again"
                        on:click=move |_| state.only.update(|only| only.value = None)>{format!("Only {name}: {text} ")}<span aria-hidden="true">"×"</span></button>
                }
            })}
            <span class="dna-board-more" data-board="rows" role="status">{count}</span>
            <span class="dna-board-gap"></span>
            {move || read.get().map(|_| fields(session, state, reading))}
            {(!state.own).then(|| move || read.get().map(|_| crate::figures::menu(session, state, reading)))}
            <button type="button" data-board="columns" aria-pressed=move || state.overview.get().to_string()
                title="What each column holds, and what could make lanes" on:click=move |_| state.overview.update(|overview| *overview = !*overview)>"Columns"</button>
            <button type="button" data-board="row-panel" aria-pressed=move || row::shown(session).to_string()
                title="All fields of the chosen card, to read and change" on:click=move |_| row::toggle(session)>"Row panel"</button>
        </div>
    }
}

fn now(reading: Reading) -> Option<Read> {
    reading.read.get_untracked()
}

/// What makes the lanes, the rows across them, and the total.
fn choices(session: Session, state: State, reading: Reading) -> impl IntoView {
    let Read { source, facts, .. } = now(reading)?;
    let axes: Vec<_> = facts.iter().enumerate().filter(|(_, fact)| fact.date || fact.different <= model::VALUES)
        .map(|(column, fact)| (column, value(&source, column, fact))).collect();
    let plan = reading.plan;
    // The column that is added up is always among them.
    let mut numbers = model::numbers(&facts);
    if let Some(own) = plan.with_untracked(|plan| plan.as_ref().and_then(|plan| plan.total)) && !numbers.contains(&own) {
        numbers.push(own);
        numbers.sort_unstable();
    }
    let numbers: Vec<_> = numbers.into_iter().map(|column| source.columns[column].clone()).collect();
    let lanes = Memo::new(move |_| plan.with(|plan| plan.as_ref().map(|plan| plan.lanes)));
    let bands = Memo::new(move |_| plan.with(|plan| plan.as_ref().and_then(|plan| plan.bands)));
    let options = move |axes: Vec<(usize, (String, String))>, chosen: Memo<Option<model::Axis>>, without: Option<Memo<Option<model::Axis>>>| move || {
        axes.iter().filter(|(column, _)| without.is_none_or(|without| without.get().is_none_or(|axis| axis.column != *column)))
            .map(|(column, (value, text))| view! {
                <option value=value.clone() prop:selected=chosen.get().is_some_and(|axis| axis.column == *column)>{text.clone()}</option>
            }).collect_view()
    };
    let (for_lanes, for_bands, for_total) = (source.clone(), source.clone(), source.clone());
    let total = Memo::new(move |_| state.setting(&source).total);
    Some(view! {
        <label>"Lanes "
            <select data-board="group" on:change=move |event| {
                let named = named(&event_target_value(&event));
                state.every.set(false);
                state.more.set(Default::default());
                state.overview.set(false);
                state.set(session, &for_lanes, |setting| { setting.lanes = named; setting.added.clear(); });
            }>
                {move || lanes.get().is_none().then(|| view! { <option value="" prop:selected=true>"Choose a column"</option> })}
                {options(axes.clone(), lanes, None)}
            </select>
        </label>
        <label title="A second column, as rows across the lanes">"Across "
            <select data-board="across" on:change=move |event| {
                let named = named(&event_target_value(&event));
                state.set(session, &for_bands, |setting| setting.bands = named);
            }>
                <option value="" prop:selected=move || bands.get().is_none()>"None"</option>
                {options(axes, bands, Some(lanes))}
            </select>
        </label>
        {(!numbers.is_empty()).then(|| view! {
            <label title="The sum of a column for each lane">"Total "
                <select data-board="total" on:change=move |event| {
                    let name = Some(event_target_value(&event)).filter(|name| !name.is_empty());
                    state.set(session, &for_total, |setting| setting.total = name);
                }>
                    <option value="">"None"</option>
                    {numbers.into_iter().map(|name| {
                        let own = name.clone();
                        view! { <option value=name.clone() prop:selected=move || total.get().as_ref() == Some(&own)>{name.clone()}</option> }
                    }).collect_view()}
                </select>
            </label>
        })}
    })
}

fn tick(id: &'static str, text: &'static str, on: Memo<bool>, set: impl Fn(bool) + 'static) -> impl IntoView {
    view! {
        <label class="dna-board-check"><input type="checkbox" data-board=id prop:checked=move || on.get() on:change=move |event| set(event_target_checked(&event)) />{text}</label>
    }
}

/// What a card shows, and what may be changed on the board.
fn fields(session: Session, state: State, reading: Reading) -> impl IntoView {
    let Read { source, facts, .. } = now(reading)?;
    let source = StoredValue::new(source);
    let plan = reading.plan;
    let title = Memo::new(move |_| plan.with(|plan| plan.as_ref().map(|plan| plan.title)));
    let shown = Memo::new(move |_| plan.with(|plan| plan.as_ref().map(|plan| plan.fields.clone()).unwrap_or_default()));
    let columns: Vec<_> = source.with_value(|source| source.columns.iter().take(facts.len()).cloned().enumerate().collect());
    let set = move |change: Box<dyn FnOnce(&mut crate::state::Setting)>| source.with_value(|source| state.set(session, source, change));
    let titles = columns.iter().map(|(column, name)| {
        let column = *column;
        view! { <option value=name.clone() prop:selected=move || title.get() == Some(column)>{name.clone()}</option> }
    }).collect_view();
    let boxes = columns.into_iter().map(|(column, name)| view! {
        <label class="dna-board-check"><input type="checkbox" data-board-field=name.clone() disabled=move || { title.get() == Some(column) }
            prop:checked=move || shown.with(|shown| shown.contains(&column))
            on:change=move |event| {
                let on = event_target_checked(&event);
                let names = source.with_value(|source| {
                    let mut fields = shown.get_untracked();
                    fields.retain(|own| *own != column);
                    if on { fields.push(column); fields.sort_unstable(); }
                    fields.into_iter().map(|field| source.columns[field].clone()).collect::<Vec<_>>()
                });
                set(Box::new(move |setting| setting.fields = Some(names)));
            } />{name}</label>
    }).collect_view();
    let fixed_of = move |of: fn(&Fixed) -> bool| Memo::new(move |_| plan.with(|plan| plan.as_ref().is_some_and(|plan| of(&plan.fixed))));
    let set_fixed = move |change: fn(&mut Fixed, bool)| move |on: bool| set(Box::new(move |setting| change(&mut setting.fixed, on)));
    // What the workbook itself doesn't take no tick can change.
    let held = Memo::new(move |_| reading.drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        let hold = crate::edits::hold(session, drawn, drawn.plan.lanes).filter(|hold| *hold != model::Hold::Off)?;
        Some(hold.told(&drawn.source, drawn.plan.lanes.column))
    }));
    Some(view! {
        <details class="dna-board-card-menu" data-board="card-menu">
            <summary title="What a card shows, and what can be changed on this board">"Cards"</summary>
            <div>
                <label>"Title " <select data-board="title" on:change=move |event| {
                    let name = event_target_value(&event);
                    set(Box::new(move |setting| setting.title = Some(name)));
                }>{titles}</select></label>
                <fieldset><legend>"Fields on the card"</legend>{boxes}</fieldset>
                <label class="dna-board-check"><input type="checkbox" data-board="hide-empty"
                    prop:checked=move || plan.with(|plan| plan.as_ref().is_some_and(|plan| plan.hide_empty))
                    on:change=move |event| {
                        let on = event_target_checked(&event);
                        set(Box::new(move |setting| setting.hide_empty = on));
                    } />"Hide lanes without a row"</label>
                <fieldset><legend>"On this board"</legend>
                    {tick("move-cards", "Cards can be moved", fixed_of(|fixed| !fixed.cards), set_fixed(|fixed, on| fixed.cards = !on))}
                    {tick("new-cards", "Cards and lanes can be added", fixed_of(|fixed| !fixed.new), set_fixed(|fixed, on| fixed.new = !on))}
                    {tick("change-values", "Values above the lanes can be changed", fixed_of(|fixed| !fixed.values), set_fixed(|fixed, on| fixed.values = !on))}
                    {move || held.get().map(|reason| view! { <p class="dna-board-aside">{reason}</p> })}
                </fieldset>
            </div>
        </details>
    })
}
