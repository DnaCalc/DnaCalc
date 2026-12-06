//! The rail beside the formula (fxi1 picks 1, 14): Inputs, the function under the caret with its
//! Handbook link, the functions in this formula and Find a function; and the context bar above
//! the formula for a link that came from the daily puzzle, the Handbook, a gallery plate or Start
//! here (picks 13, 14, 16).

use crate::{Bench, Tab, daily, gallery};
use calc_formula_kernel::assist;
use calc_skin::site::{HANDBOOK, handbook_page};
use calc_skin::{TestInput, Trial};
use leptos::prelude::*;

/// The functions written in `formula`, in order of first appearance, with the span of the first.
pub(crate) fn functions_in(formula: &str) -> Vec<(String, calc_formula_kernel::TextSpan)> {
    let mut seen: Vec<(String, calc_formula_kernel::TextSpan)> = Vec::new();
    for run in assist::highlight(formula) {
        if run.role == assist::TokenRole::Function
            && !seen.iter().any(|(name, _)| name.eq_ignore_ascii_case(&run.text))
        {
            seen.push((run.text.to_ascii_uppercase(), run.span));
        }
    }
    seen
}

/// The Handbook page for a function name, an alias included: the Handbook files an alias under
/// its function's page (USDOLLAR is DOLLAR's), so an alias resolves through the catalogue's ID.
pub(crate) fn handbook_for(name: &str) -> Option<calc_skin::site::HandbookPage> {
    handbook_page(name).or_else(|| {
        let targets = dna_formula_ui::editor::browse("");
        let id = targets
            .iter()
            .find(|target| target.spelling().eq_ignore_ascii_case(name))?
            .id();
        targets
            .iter()
            .filter(|target| target.id() == id)
            .find_map(|target| handbook_page(target.spelling()))
    })
}

/// The Handbook page of the function the caret is in, else of the formula's first function.
pub(crate) fn handbook_under_caret(bench: Bench) -> Option<String> {
    let name = bench
        .assist
        .call
        .with_untracked(|site| site.as_ref().map(|site| site.callee.clone()))
        .or_else(|| {
            bench
                .formula
                .with_untracked(|text| functions_in(text).into_iter().next().map(|(n, _)| n))
        })?;
    handbook_for(&name).map(|page| page.url.to_owned())
}

fn one_line_description(name: &str) -> Option<String> {
    dna_formula_ui::editor::one_line(name)
}

pub(crate) fn view(bench: Bench) -> impl IntoView {
    let Bench {
        formula,
        inputs,
        assist,
        ..
    } = bench;
    let empty = || TestInput {
        name: String::new(),
        constant: String::new(),
    };
    let input_rows = view! {
        <For each=move || 0..inputs.with(Vec::len) key=|index| *index children=move |index| {
            let value = move || inputs.with(|rows| rows.get(index).map(|r| r.constant.clone()).unwrap_or_default());
            let name = move || inputs.with(|rows| rows.get(index).map(|r| r.name.clone()).unwrap_or_default());
            view! {
                <div class="dna-fe-input-row" data-skin0="input-row">
                    <label>"Name"
                        <input placeholder="TaxRate" prop:value=name
                            on:input=move |event| inputs.update(|rows| if let Some(row) = rows.get_mut(index) { row.name = event_target_value(&event) }) />
                    </label>
                    <label>"Value (an Excel constant)"
                        <input placeholder="0.065" prop:value=value
                            on:input=move |event| inputs.update(|rows| if let Some(row) = rows.get_mut(index) { row.constant = event_target_value(&event) }) />
                    </label>
                    <button type="button" class="fx-remove" data-skin0="remove-input"
                        aria-label=move || format!("Remove input {}", name())
                        on:click=move |_| inputs.update(|rows| {
                            if index < rows.len() { rows.remove(index); }
                            if rows.is_empty() { rows.push(empty()); }
                        })>"Remove"</button>
                </div>
            }
        }/>
    };
    let inputs_panel = view! {
        <section class="fx-panel fx-inputs" aria-labelledby="dna-fe-inputs-heading" data-panel="inputs">
            <h2 id="dna-fe-inputs-heading">"Inputs"</h2>
            <p class="fx-hint">"Give a name a value, such as 6.5%, \"text\", TRUE or {1,2;3,4}, and use the name in the formula."</p>
            {input_rows}
            <button type="button" data-skin0="add-input" on:click=move |_| inputs.update(|rows| rows.push(empty()))>"Add input"</button>
        </section>
    };
    // The function under the caret: its help, with the Handbook link (F1 opens it too).
    let card = move || {
        let callee = assist.call.with(|site| site.as_ref().map(|site| site.callee.clone()));
        let pinned = bench.arrival.with(|a| a.link.as_ref().and_then(|l| l.function.clone()));
        let name = callee.or(pinned);
        let link = name.as_deref().and_then(handbook_for).map(|page| {
            let label = format!("{} in the Handbook", page.name);
            view! {
                <a class="fx-handbook" data-skin0="handbook-link" href=page.url target="_blank" rel="noopener">
                    {label}<span aria-hidden="true">" ›"</span>
                </a>
                <span class="fx-hint">" F1"</span>
            }
        });
        view! {
            <div class="fx-fncard" data-skin0="function-card">
                {assist.help()}
                {name.is_none().then(|| view! { <p class="fx-hint">"Put the caret inside a function to see its arguments and description here."</p> })}
                {link}
            </div>
        }
    };
    let used = move || {
        formula.with(|text| functions_in(text)).into_iter().map(|(name, span)| {
            let description = one_line_description(&name).unwrap_or_else(|| "Not a function in DNA Calc's catalogue".to_owned());
            let page = handbook_for(&name);
            let label = name.clone();
            view! {
                <li data-skin0="used-function" data-function=name.clone()>
                    <button type="button" class="fx-fn" on:click=move |_| assist.focus().set(Some(span))>{label}</button>
                    <span class="fx-hint">{description}</span>
                    {page.map(|page| view! { <a href=page.url target="_blank" rel="noopener" aria-label=format!("{} in the Handbook", page.name)>"Handbook ›"</a> })}
                </li>
            }
        }).collect_view()
    };
    let filter = RwSignal::new(String::new());
    let found = move || {
        let needle = filter.get();
        if needle.trim().is_empty() {
            return None;
        }
        Some(
            dna_formula_ui::editor::browse(&needle)
                .into_iter()
                .take(12)
                .map(|entry| {
                    let name = entry.spelling();
                    view! {
                        <li><button type="button" data-skin0="find-result" on:click=move |_| assist.insert_function(name)>{name}</button></li>
                    }
                })
                .collect_view(),
        )
    };
    view! {
        <aside class="fx-rail" aria-label="What this formula contains">
            {inputs_panel}
            <section class="fx-panel fx-functions" aria-labelledby="fx-functions-heading" data-panel="functions">
                <h2 id="fx-functions-heading">"Function under the caret"</h2>
                {card}
                <h2>"In this formula"</h2>
                <ul class="fx-used" data-skin0="in-this-formula">{used}</ul>
                <label class="fx-field">"Find a function"
                    <input type="search" data-skin0="find-function" placeholder="Name or what it does"
                        on:input=move |event| filter.set(event_target_value(&event)) />
                </label>
                <ul class="dna-fe-catalogue">{found}</ul>
            </section>
        </aside>
    }
}

/// The bar above the formula for a link that came from somewhere: the daily puzzle (with
/// guess-first), the Handbook (with the way back), a gallery plate or a Start here step.
pub(crate) fn context_bar(bench: Bench, open: Callback<Trial>) -> impl IntoView {
    move || {
        let link = bench.arrival.with(|a| a.link.clone())?;
        let from = link.from.clone()?;
        let (kind, id) = from.split_once(':')?;
        match kind {
            "daily" => {
                let puzzle = daily::puzzle(id)?;
                Some(daily_bar(bench, open, puzzle, link.formula.clone()).into_any())
            }
            "handbook" => {
                let page = handbook_for(id);
                let (href, label) = match page {
                    Some(page) => (format!("{}#try-it", page.url), format!("Back to {} in the Handbook", page.name)),
                    None => (HANDBOOK.to_owned(), format!("Back to {id} in the Handbook")),
                };
                Some(view! {
                    <nav class="fx-context" data-skin0="context-handbook" aria-label="Where you came from">
                        <a href=href data-skin0="back-to-handbook"><span aria-hidden="true">"← "</span>{label}</a>
                        <span class="fx-hint">"The example from the Handbook's Try it box. Change it and the answer follows."</span>
                    </nav>
                }.into_any())
            }
            "plate" => {
                let plate = gallery::plates().into_iter().find(|p| p.id == id)?;
                let room = gallery::room_route(&plate.category);
                let recorded = gallery::recorded_text(&plate);
                Some(view! {
                    <nav class="fx-context" data-skin0="context-plate" aria-label="Where you came from">
                        <a href=room><span aria-hidden="true">"← "</span>"Back to the gallery room"</a>
                        <span><b>{plate.title}</b>" · Excel recorded "<code>{recorded}</code>" for this formula."</span>
                    </nav>
                }.into_any())
            }
            _ => None,
        }
    }
}

fn daily_bar(bench: Bench, open: Callback<Trial>, puzzle: daily::Puzzle, original: Option<String>) -> impl IntoView {
    let original = original.unwrap_or_else(|| puzzle.formula.clone());
    let back = format!("/daily/#p={}", puzzle.id);
    let restore_formula = original.clone();
    let changed = {
        let original = original.clone();
        Memo::new(move |_| bench.formula.with(|text| *text != original))
    };
    let choices = puzzle.choices.clone();
    let answer = puzzle.answer.clone();
    let choice_buttons = {
        let choices = choices.clone();
        move || {
            bench.choice.get().is_none().then(|| {
                choices.iter().enumerate().map(|(index, text)| {
                    let text = text.clone();
                    view! {
                        <button type="button" class="fx-choice" data-skin0="daily-choice"
                            on:click=move |_| {
                                bench.choice.set(Some(index as u32));
                                crate::bench::write_link(bench);
                            }>{text}</button>
                    }
                }).collect_view()
            })
        }
    };
    let verdict = {
        let choices = choices.clone();
        let answer = answer.clone();
        let explanation = puzzle.explanation.clone();
        let original = original.clone();
        move || {
            let chosen = bench.choice.get()?;
            let picked = choices.get(chosen as usize).cloned().unwrap_or_default();
            let right = picked == answer;
            Some(view! {
                <div class="fx-verdict" data-skin0="daily-verdict">
                    <p><b>{if right { "Right. " } else { "Not this time. " }}</b>
                        "You chose " <code>{picked}</code> ". Excel recorded " <code data-skin0="daily-recorded">{answer.clone()}</code>
                        " for " <code>{original.clone()}</code> "."</p>
                    <p>{explanation.clone()}</p>
                </div>
            })
        }
    };
    // Try next comes after the guess: a follow-up can give the puzzle away.
    let follow_ups = puzzle.follow_ups.clone();
    let try_next = move || {
        (!follow_ups.is_empty() && bench.choice.get().is_some()).then(|| {
            let items = follow_ups.iter().cloned().map(|text| {
                let load = text.clone();
                view! { <li><button type="button" class="fx-chip" data-skin0="try-next" on:click=move |_| { bench.formula.set(load.clone()); bench.assist.start_edit(load.clone()); }><code>{text}</code></button></li> }
            }).collect_view();
            view! { <div class="fx-try-next"><h3>"Try next"</h3><ul class="fx-chips">{items}</ul></div> }
        })
    };
    view! {
        <section class="fx-context fx-daily" data-skin0="context-daily" aria-label="Puzzle of the day">
            <p class="fx-daily-head"><b>"Puzzle · "</b>{format!("{} · {}", puzzle.tier, puzzle.topic)}": "{puzzle.question.clone()}</p>
            <div class="fx-choices" role="group" aria-label="Your guess">{choice_buttons}</div>
            {verdict}
            {move || changed.get().then(|| view! {
                <p class="fx-hint" data-skin0="daily-edited">"You changed the puzzle's formula: the answer below is calculated by DNA Calc for your formula, not Excel's recorded one."</p>
            })}
            <div class="fx-row">
                {
                    let restore_formula = restore_formula.clone();
                    move || changed.get().then(|| {
                        let restore_formula = restore_formula.clone();
                        view! {
                            <button type="button" data-skin0="restore-puzzle" on:click=move |_| open.run(Trial { formula: restore_formula.clone(), ..Trial::default() })>"Restore puzzle"</button>
                        }
                    })
                }
                <a href=back data-skin0="back-to-puzzle"><span aria-hidden="true">"← "</span>"Back to the puzzle"</a>
            </div>
            {try_next}
        </section>
    }
}

impl Bench {
    /// A daily puzzle opened with `guess=1` holds its answer back while the formula is the
    /// puzzle's own and no choice is made (fxi1 pick 13).
    pub(crate) fn guess_held(self) -> bool {
        self.arrival.with(|arrival| {
            arrival.link.as_ref().is_some_and(|link| {
                link.guess
                    && link.from.as_deref().is_some_and(|from| from.starts_with("daily:"))
                    && link.formula.as_deref().is_some_and(|f| self.formula.with(|text| text == f))
            })
        }) && self.choice.get().is_none()
    }

    /// Applies a link's view and mode on arrival.
    pub(crate) fn arrive_view(self, view: Option<&str>) {
        match view {
            Some("steps") => {
                self.steps_open.set(true);
                self.tab.set(Tab::Steps);
            }
            Some("look") => {
                self.display_open.set(true);
                self.look_open.set(true);
                self.tab.set(Tab::Display);
            }
            Some("display") => {
                self.display_open.set(true);
                self.tab.set(Tab::Display);
            }
            Some("inputs") => self.tab.set(Tab::Inputs),
            Some("functions") => self.tab.set(Tab::Functions),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// fxi1 pick 14: every function the editor offers resolves to a Handbook page through the
    /// vendored index (refresh it with tools/site/refresh-handbook-index.py), so no function link
    /// the Explorer draws points at a page the Handbook lacks.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_offered_function_has_a_handbook_page() {
        let missing: Vec<&str> = dna_formula_ui::editor::browse("")
            .into_iter()
            .map(|target| target.spelling())
            .filter(|name| handbook_for(name).is_none())
            .collect();
        // The Handbook has no page for USDOLLAR (its own catalogue entry, not filed under
        // DOLLAR); the Explorer draws no Handbook link for it. Any other gap fails here.
        assert_eq!(missing, ["USDOLLAR"], "functions without a Handbook page");
        assert_eq!(handbook_for("round").map(|page| page.name), Some("ROUND"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn functions_in_lists_each_function_once_in_order() {
        let names: Vec<String> = functions_in("=ROUND(PMT(r,n,p),2)+round(1,0)")
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["ROUND", "PMT"]);
    }
}
