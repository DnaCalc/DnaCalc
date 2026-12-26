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
    let input_rows = move || view! {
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
    // dc-5z659: one line, 'Inputs · none', until an input has a name or value (a link's
    // `in.<name>` included), the formula uses a name, or the reader asks with Add.
    let open = Memo::new(move |_| {
        bench.inputs_open.get()
            || inputs.with(|rows| rows.iter().any(|row| !row.name.trim().is_empty() || !row.constant.trim().is_empty()))
            || formula.with(|text| uses_a_name(text))
    });
    let form = move || open.get().then(|| view! {
        <p class="fx-hint">"Give a name a value, such as 6.5%, \"text\", TRUE or {1,2;3,4}, and use the name in the formula."</p>
        {input_rows()}
    });
    let add = move |_| {
        if open.get_untracked() {
            inputs.update(|rows| rows.push(empty()));
        } else {
            bench.inputs_open.set(true);
        }
        focus_last_input_name();
    };
    let inputs_panel = view! {
        <section class="fx-panel fx-inputs" aria-labelledby="dna-fe-inputs-heading" data-panel="inputs">
            <h2 id="dna-fe-inputs-heading">"Inputs"{move || (!open.get()).then(|| view! { <span class="fx-none" data-skin0="inputs-none">" · none"</span> })}</h2>
            {form}
            <button type="button" data-skin0="add-input" on:click=add>"Add input"</button>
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
            let registered = assist.scope().with(|scope| scope.descriptor(&name).map(|function| {
                format!("{}: {}", function.signature(), if function.description.is_empty() { &function.origin } else { &function.description })
            }));
            let description = one_line_description(&name).or(registered).unwrap_or_else(|| "DNA Calc knows no function by this name".to_owned());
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
        // The registered functions first: they are few, and the person brought them.
        let wanted = needle.trim().to_lowercase();
        let own: Vec<String> = assist.scope().with(|scope| scope.described.iter()
            .filter(|function| function.name.to_lowercase().contains(&wanted) || function.description.to_lowercase().contains(&wanted))
            .map(|function| function.name.clone())
            .collect());
        Some(
            own.into_iter()
                .chain(dna_formula_ui::editor::browse(&needle).into_iter().map(|entry| entry.spelling().to_owned()))
                .take(12)
                .map(|name| {
                    let shown = name.clone();
                    view! {
                        <li><button type="button" data-skin0="find-result" on:click=move |_| assist.insert_function(&name)>{shown}</button></li>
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

/// After Add, the Name field of the last input row takes focus once the row is drawn.
fn focus_last_input_name() {
    #[cfg(target_arch = "wasm32")]
    request_animation_frame(|| {
        use leptos::wasm_bindgen::JsCast;
        if let Some(field) = leptos::web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.query_selector("[data-skin0=input-row]:last-of-type input").ok().flatten())
            .and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok())
        {
            let _ = field.focus();
        }
    });
}

/// A1-style cell reference such as `B2` or `$XFD$1048576` (in capitals): a column up to XFD and
/// a row from 1 to 1048576.
fn is_cell_reference(upper: &str) -> bool {
    let text = upper.strip_prefix('$').unwrap_or(upper);
    let letters = text.chars().take_while(char::is_ascii_uppercase).count();
    let rest = &text[letters..];
    let digits = rest.strip_prefix('$').unwrap_or(rest);
    if !(1..=3).contains(&letters) || digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let column = text[..letters].bytes().fold(0_u32, |n, b| n * 26 + u32::from(b - b'A' + 1));
    let row = digits.parse::<u32>().unwrap_or(0);
    column <= 16_384 && (1..=1_048_576).contains(&row)
}

/// Whether `formula` uses a name an input could give a value (dc-5z659): a name that is not
/// TRUE or FALSE, a cell reference, a sheet's name or a side of a range, nor, as the last thing
/// typed, the start of a function's name (so typing `=SU` on the way to `=SUM(` opens nothing).
pub(crate) fn uses_a_name(formula: &str) -> bool {
    let runs: Vec<_> = assist::highlight(formula)
        .into_iter()
        .filter(|run| run.role != assist::TokenRole::Whitespace)
        .collect();
    let functions = std::cell::OnceCell::new();
    runs.iter().enumerate().any(|(index, run)| {
        if run.role != assist::TokenRole::Name {
            return false;
        }
        let upper = run.text.to_ascii_uppercase();
        let next = runs.get(index + 1).map(|run| run.text.as_str());
        let before = index.checked_sub(1).and_then(|i| runs.get(i)).map(|run| run.text.as_str());
        if upper == "TRUE" || upper == "FALSE" || is_cell_reference(&upper) || next == Some("!") || next == Some(":") || before == Some(":") {
            return false;
        }
        let typing = next.is_none()
            && functions
                .get_or_init(|| dna_formula_ui::editor::browse(""))
                .iter()
                .any(|target| target.spelling().starts_with(upper.as_str()));
        !typing
    })
}

/// Where the bench's link came from, as (kind, id): `daily:<puzzle>`, `handbook:<function>`,
/// `plate:<plate>` or `start:<step>`. `None` once the context bar is closed.
pub(crate) fn context_of(bench: Bench) -> Option<(String, String)> {
    let from = bench.arrival.with(|a| a.link.as_ref().and_then(|link| link.from.clone()))?;
    let (kind, id) = from.split_once(':')?;
    Some((kind.to_owned(), id.to_owned()))
}

/// The accessible name of a context bar's close button.
pub(crate) fn close_label(kind: &str) -> Option<&'static str> {
    match kind {
        "daily" => Some("Close the puzzle"),
        "handbook" => Some("Close the Handbook example"),
        "plate" => Some("Close the gallery plate"),
        _ => None,
    }
}

/// Closes the bar (dc-4lz0c). Closed from the keyboard, focus goes to the formula, so the place
/// is not lost with the bar; a tap leaves it alone (no on-screen keyboard pops up).
fn close(bench: Bench, keyboard: bool) {
    bench.close_context();
    #[cfg(target_arch = "wasm32")]
    if keyboard {
        use leptos::wasm_bindgen::JsCast;
        if let Some(field) = leptos::web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("formula"))
            .and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok())
        {
            let _ = field.focus();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = keyboard;
}

/// A bar's close button: a visible ×, named for what it closes, reached with Tab.
fn close_button(bench: Bench, kind: &str) -> impl IntoView {
    let label = close_label(kind).unwrap_or("Close");
    view! {
        <button type="button" class="fx-close" data-skin0="close-context" aria-label=label title=label
            on:click=move |event| close(bench, event.detail() == 0)>
            <span aria-hidden="true">"×"</span>
        </button>
    }
}

/// Escape inside a bar closes it, as its close button does.
fn escape_closes(bench: Bench) -> impl Fn(leptos::ev::KeyboardEvent) + 'static {
    move |event| {
        if event.key() == "Escape" {
            event.prevent_default();
            close(bench, true);
        }
    }
}

/// The bar above the formula for a link that came from somewhere: the daily puzzle (with
/// guess-first), the Handbook (with the way back), a gallery plate or a Start here step.
pub(crate) fn context_bar(bench: Bench, open: Callback<Trial>) -> impl IntoView {
    move || {
        let link = bench.arrival.with(|a| a.link.clone())?;
        let (kind, id) = context_of(bench)?;
        let id = id.as_str();
        match kind.as_str() {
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
                    <nav class="fx-context" data-skin0="context-handbook" aria-label="Where you came from"
                        on:keydown=escape_closes(bench)>
                        <a href=href data-skin0="back-to-handbook"><span aria-hidden="true">"← "</span>{label}</a>
                        <span class="fx-hint">"The example from the Handbook's Try it box. Change it and the answer follows."</span>
                        {close_button(bench, "handbook")}
                    </nav>
                }.into_any())
            }
            "plate" => {
                let plate = gallery::plates().into_iter().find(|p| p.id == id)?;
                Some(plate_bar(bench, open, plate).into_any())
            }
            _ => None,
        }
    }
}

/// Excel's recorded answer to a plate, and the plate's formula when the box holds another one
/// (dc-hmmmg): the recorded answer is for the plate's formula, never for an edit of it.
pub(crate) fn plate_recorded(plate: &gallery::Plate, formula: &str) -> (String, Option<String>) {
    let other = (formula != plate.formula).then(|| plate.formula.clone());
    (gallery::recorded_text(plate), other)
}

/// The bar for a link from a gallery plate: its room, its title and what Excel recorded for its
/// formula. Once the formula differs from the plate's (an edit, or a hand-made link), the bar names
/// the plate's formula, says the answer below is DNA Calc's for the formula in the box, and offers
/// the plate back, as the puzzle bar does (fxi1 pick 13).
fn plate_bar(bench: Bench, open: Callback<Trial>, plate: gallery::Plate) -> impl IntoView {
    let room = gallery::room_route(&plate.category);
    let title = plate.title.clone();
    let line = {
        let plate = plate.clone();
        Memo::new(move |_| bench.formula.with(|text| plate_recorded(&plate, text)))
    };
    let restore = plate.formula.clone();
    view! {
        <nav class="fx-context" data-skin0="context-plate" aria-label="Where you came from"
            on:keydown=escape_closes(bench)>
            <a href=room><span aria-hidden="true">"← "</span>"Back to the gallery room"</a>
            {move || {
                let (recorded, other) = line.get();
                let tail = match other {
                    None => view! { " for this formula." }.into_any(),
                    Some(formula) => view! { " for the plate's formula " <code>{formula}</code> "." }.into_any(),
                };
                view! { <span><b>{title.clone()}</b>" · Excel recorded "<code>{recorded}</code>{tail}</span> }
            }}
            {move || line.with(|(_, other)| other.is_some()).then(|| {
                let restore = restore.clone();
                view! {
                    <p class="fx-hint fx-context-note" data-skin0="plate-edited">"You changed the plate's formula: the answer below is calculated by DNA Calc for your formula, not Excel's recorded one."</p>
                    <button type="button" data-skin0="restore-plate"
                        on:click=move |_| open.run(Trial { formula: restore.clone(), ..Trial::default() })>"Restore plate"</button>
                }
            })}
            {close_button(bench, "plate")}
        </nav>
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
    // "Puzzle of the day · Newcomer level · Coercion" (dc-vmsqt): today's puzzle as the daily
    // page picks it, by whole UTC days since 1970.
    let day = (crate::now_ms() / 86_400_000.0).floor() as i64;
    let today = daily::id_of_day(day).is_some_and(|id| id == puzzle.id);
    let heading = puzzle.heading(today);
    let (title, rest) = heading
        .split_once(" · ")
        .map(|(title, rest)| (title.to_owned(), rest.to_owned()))
        .unwrap_or_default();
    let label = title.clone();
    view! {
        <section class="fx-context fx-daily" data-skin0="context-daily" aria-label=label
            on:keydown=escape_closes(bench)>
            <p class="fx-daily-head" data-skin0="daily-meta"><b>{title}</b>" · "{rest}</p>
            <p class="fx-daily-head" data-skin0="daily-question">{puzzle.question.clone()}</p>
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
            {close_button(bench, "daily")}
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
    use crate::bench::write_link;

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

    /// A bench opened on the link `fragment`, as the page arrives on it.
    fn arrived(fragment: &str) -> Bench {
        let link = calc_skin::ExplorerLink::parse(fragment).expect("a link");
        let bench = crate::test_bench(link.formula.as_deref().unwrap_or_default());
        bench.arrive(link);
        bench
    }

    /// dc-4lz0c: closing the puzzle bar before a guess releases the held-back answer, and the
    /// address (what Share copies and a reload opens) no longer carries the puzzle.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_4lz0c_closing_the_puzzle_before_a_guess_releases_the_answer_and_drops_the_context() {
        let bench = arrived("#f=%3D1%2BTRUE&from=daily:newcomer-01&guess=1");
        assert!(bench.guess_held());
        assert_eq!(context_of(bench), Some(("daily".to_owned(), "newcomer-01".to_owned())));
        assert_eq!(write_link(bench), "#f=%3D1%2BTRUE&from=daily%3Anewcomer-01&guess=1");
        bench.close_context();
        assert!(!bench.guess_held(), "closing releases the held-back answer");
        assert_eq!(context_of(bench), None, "no bar after closing");
        assert_eq!(write_link(bench), "#f=%3D1%2BTRUE");
    }

    /// dc-4lz0c: after a guess, closing drops the guess (`g`) from the address with the puzzle.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_4lz0c_closing_the_puzzle_after_a_guess_drops_the_guess() {
        let bench = arrived("#f=%3D1%2BTRUE&from=daily:newcomer-01&guess=1");
        bench.choice.set(Some(2));
        assert_eq!(write_link(bench), "#f=%3D1%2BTRUE&from=daily%3Anewcomer-01&g=2");
        bench.close_context();
        assert_eq!(bench.choice.get_untracked(), None);
        assert_eq!(write_link(bench), "#f=%3D1%2BTRUE");
    }

    /// dc-4lz0c: the Handbook and gallery plate bars close the same way, and an unrelated formula
    /// typed afterwards is shared without their context.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_4lz0c_the_handbook_and_plate_bars_close_the_same_way() {
        for (fragment, kind) in [
            ("#f=%3DROUND%28-7.25%2C1%29&from=handbook:ROUND", "handbook"),
            ("#f=%3D1&from=plate:lambda-factorial", "plate"),
        ] {
            let bench = arrived(fragment);
            assert_eq!(context_of(bench).map(|(k, _)| k).as_deref(), Some(kind));
            bench.formula.set("=SUM(1,2)".to_owned());
            assert!(write_link(bench).contains("&from="), "{kind}: kept until closed");
            bench.close_context();
            assert_eq!(context_of(bench), None, "{kind}");
            assert_eq!(write_link(bench), "#f=%3DSUM%281%2C2%29", "{kind}");
        }
    }

    /// dc-hmmmg: Excel's recorded answer is for the plate's own formula; once the box holds
    /// another, the bar names the plate's formula with it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_hmmmg_the_plate_bar_names_the_plates_formula_once_the_box_differs() {
        let plate = gallery::plates()
            .into_iter()
            .find(|p| p.id == "point-one-plus-point-two")
            .expect("the plate");
        assert_eq!(
            plate_recorded(&plate, "=0.1+0.2"),
            ("0.30000000000000004".to_owned(), None),
            "the plate's own formula"
        );
        assert_eq!(
            plate_recorded(&plate, "=0.1+0.2=0.3"),
            ("0.30000000000000004".to_owned(), Some("=0.1+0.2".to_owned())),
            "another formula"
        );
    }

    /// dc-5z659: a formula uses a name an input could give a value; a function name being typed,
    /// TRUE, FALSE and cell references are not such names.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_5z659_which_formulas_use_a_name() {
        for formula in ["", "=0.3", "=SU", "=sum", "=SUM(1,2)", "=1+TRUE", "=false", "=A1*2", "=$B$2+XFD1048576", "=Sheet1!A1"] {
            assert!(!uses_a_name(formula), "{formula}");
        }
        for formula in ["=TaxRate*2", "=Rate2+1", "=XFE1+1", "=A1048577", "=SUM(cost,1)", "=price*2"] {
            assert!(uses_a_name(formula), "{formula}");
        }
    }

    /// dc-4lz0c: each bar's close button says what it closes.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_4lz0c_each_close_button_names_its_bar() {
        assert_eq!(close_label("daily"), Some("Close the puzzle"));
        assert_eq!(close_label("handbook"), Some("Close the Handbook example"));
        assert_eq!(close_label("plate"), Some("Close the gallery plate"));
        assert_eq!(close_label("start"), None, "Start here draws no bar");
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
