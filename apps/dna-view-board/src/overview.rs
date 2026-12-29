//! What each column of the list holds. It is where a large list without an obvious column for lanes begins: a person
//! sees the values and their sizes before choosing.

use crate::model::{self, Kind, Only, grouped};
use crate::reading::Reading;
use crate::sources::Asked;
use crate::state::{Named, State};
use dna_kit::{Live, Session};
use leptos::prelude::*;

pub(crate) fn page(session: Session, state: State, reading: Reading) -> impl IntoView {
    let asked = Asked::new(session);
    let largest = Memo::new(move |before: Option<&Vec<Vec<model::Group>>>| {
        let formula = reading.read.with(|read| read.as_ref().and_then(|read| Some((read.source.body()?.0, model::largest_of(&read.source, &read.facts)?))));
        match asked.at(formula) {
            Live::Ready(answer) => model::largest(&answer),
            _ => before.cloned().unwrap_or_default(),
        }
    });
    let choose = reading.plan.with_untracked(Option::is_none);
    let heading = move || reading.read.with(|read| read.as_ref().map(|read| {
        let source = &read.source;
        let what = match source.kind { Kind::Table => "table", Kind::Named => "named list", Kind::Plain => "worksheet" };
        format!("{} and {} columns in the {what} {}", model::rows_text(source, &read.facts), source.columns.len(), source.name.trim_end_matches(" (worksheet)"))
    }));
    view! {
        <div class="dna-board-overview" data-board="overview">
            <h2>{heading}</h2>
            <p>{if choose {
                "Choose the column whose values make the lanes. Each row becomes a card in the lane of its value."
            } else {
                "Make lanes from another column, or press a value to see only its rows."
            }}</p>
            <div class="dna-board-facts">
                {move || {
                    let largest = largest.get();
                    reading.read.get().map(|read| {
                        let source = StoredValue::new(read.source.clone());
                        read.facts.iter().enumerate().map(|(column, fact)| {
                            let name = read.source.columns[column].clone();
                            let groups = largest.get(column).cloned().unwrap_or_default();
                            let most = groups.iter().map(|group| group.count).max().unwrap_or(1).max(1);
                            let bars = groups.into_iter().map(|group| {
                                let (entry, value) = (group.entry.clone(), group.text.clone());
                                let text = if value.is_empty() { "(Blank)".to_owned() } else { value.clone() };
                                view! {
                                    <button type="button" class="dna-board-bar" data-board-value=value title="Show only these rows"
                                        style:--part=format!("{:.1}%", f64::from(group.count) * 100.0 / f64::from(most))
                                        on:click=move |_| {
                                            state.only.set(Only { value: Some((column, entry.clone())), ..Only::default() });
                                            state.overview.set(false);
                                        }>
                                        <span>{text}</span><b>{grouped(group.count)}</b>
                                    </button>
                                }
                            }).collect_view();
                            let month = fact.date;
                            let lanes = fact.date || fact.lanes();
                            let mark = name.clone();
                            let named = Named { column: name.clone(), month };
                            view! {
                                <section class="dna-board-fact" data-board-column=mark>
                                    <h3>{name}</h3>
                                    <p>{fact.told()}</p>
                                    {bars}
                                    {if lanes { view! {
                                        <button type="button" class="dna-board-lanes-from" data-board="lanes-from" on:click=move |_| {
                                            state.overview.set(false);
                                            source.with_value(|source| state.set(session, source, |setting| { setting.lanes = Some(named.clone()); setting.added.clear(); }));
                                        }>{if month { "Lanes by month" } else { "Lanes from this" }}</button>
                                    }.into_any() } else if fact.different > model::VALUES && !fact.number() { view! {
                                        <p class="dna-board-aside">"Too many different values for lanes"</p>
                                    }.into_any() } else { ().into_any() }}
                                </section>
                            }
                        }).collect_view()
                    })
                }}
            </div>
        </div>
    }
}
