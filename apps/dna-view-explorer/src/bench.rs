//! The bench's layout: the formula card with its answer, the Display disclosure, Start here,
//! Steps, the add-ins and tools drawer, and the rail (fxi1 picks 1-5, 9-11, 22, 23).

use crate::tools::Port;
use crate::{Bench, COLD_CAPTION, COLD_START, Tab, answer, gallery, microscope, providers, rail, steps, tools};
use calc_skin::{
    CalcMode, ConditionalRule, ExplorerLink, FormulaAnswer, ProviderRequirement, Trial,
};
use dna_skin_runtime::RequestState;
use leptos::{ev::FocusEvent, prelude::*, wasm_bindgen::JsCast, web_sys::Node};

pub(crate) struct Parts {
    pub settle_auto: Callback<()>,
    pub bench: Bench,
    pub port: Port,
    pub draft: Callback<(), Trial>,
    pub open: Callback<Trial>,
    pub commit: Callback<()>,
    pub page: Callback<calc_skin::ArrayPosition>,
    pub set_rule: Callback<Option<ConditionalRule>>,
    pub compare: Box<dyn Fn(leptos::ev::MouseEvent) + 'static>,
    pub other: RwSignal<String>,
    pub other_result: RwSignal<RequestState<FormulaAnswer>>,
    pub allowance: RwSignal<String>,
    pub apply: Option<Callback<String>>,
    pub provider_requirements: Signal<Vec<ProviderRequirement>>,
    pub auto_waiting: RwSignal<bool>,
}

/// The format codes offered as one-click presets in Display.
const PRESETS: &[&str] = &[
    "General",
    "0.00",
    "#,##0",
    "0%",
    "0.00E+00",
    "yyyy-mm-dd",
    "d mmmm yyyy",
    "[h]:mm",
    "@",
];

/// The keys the narrow layout's key bar offers while editing: slow to reach on a phone keyboard.
const KEYS: &[&str] = &["=", "(", ")", ",", ";", "\"", ":", "&", "{", "}"];

pub(crate) fn view(parts: Parts) -> AnyView {
    let Parts {
        settle_auto,
        bench,
        port,
        draft,
        open,
        commit,
        page,
        set_rule,
        compare,
        other,
        other_result,
        allowance,
        apply,
        provider_requirements,
        auto_waiting,
    } = parts;
    let Bench {
        formula,
        culture,
        format,
        date_1904,
        legacy,
        mode,
        steps_open,
        display_open,
        look_open,
        tab,
        more_open,
        story,
        conditional,
        pinned,
        provider_catalogue,
        assist,
        ..
    } = bench;
    let docked = apply.is_some();
    let keys = Callback::new(move |event: leptos::ev::KeyboardEvent| {
        let key = event.key();
        if key == "Enter" && event.alt_key() && !event.ctrl_key() && !event.meta_key() {
            // A line break, as Alt+Enter gives in Excel's formula bar (a textarea ignores it).
            event.prevent_default();
            insert_at_caret(bench, "\n");
        } else if key == "Enter" && !event.shift_key() && !event.alt_key() {
            // Enter calculates (the completion list, when open, has taken Enter already);
            // Shift+Enter keeps the textarea's own line break.
            event.prevent_default();
            commit.run(());
            write_link(bench);
        } else if key == "F1" {
            if let Some(url) = rail::handbook_under_caret(bench) {
                event.prevent_default();
                open_page(&url);
            }
        }
    });
    let caption = move || {
        formula
            .with(|text| text == COLD_START)
            .then(|| view! { <p class="fx-caption" data-skin0="caption">{COLD_CAPTION}</p> })
    };
    let calc_options = calc_options(bench);
    // F9 calculates, as Calculate Now (dc-scfr4): in the formula with nothing selected (with a
    // selection the field evaluates that part, as Excel's formula bar does), and anywhere else on
    // the bench.
    let f9 = move |event: &leptos::ev::KeyboardEvent| {
        event.key() == "F9" && !event.shift_key() && !event.ctrl_key() && !event.alt_key() && !event.meta_key()
    };
    let f9_in_formula = move |event: leptos::ev::KeyboardEvent| {
        let (start, end) = assist.selection();
        if f9(&event) && start >= end {
            event.prevent_default();
            event.stop_propagation();
            commit.run(());
            write_link(bench);
        }
    };
    let f9_on_bench = move |event: leptos::ev::KeyboardEvent| {
        if f9(&event) {
            event.prevent_default();
            commit.run(());
            write_link(bench);
        }
    };
    let share_note = RwSignal::new(String::new());
    let share = move |_| {
        let fragment = write_link(bench);
        let url = format!("{}{fragment}", calc_skin::site::SitePage::Explorer.url());
        copy_text(&url);
        share_note.set("Link copied: it holds the formula, its inputs and any changed setting.".into());
    };
    let calculate = move || {
        answer::calculate_button(mode.get(), answer::current_phase(bench, auto_waiting)).map(|label| {
            view! {
                <button type="button" class="fx-primary" data-skin0="evaluate" aria-keyshortcuts="F9"
                    on:click=move |_| { commit.run(()); write_link(bench); }>{label}</button>
            }
        })
    };
    // The actions under the band, on one row with Display & settings (dc-scfr4): the toggle sits
    // between the calculation buttons and Share and takes the room left, its label cut short with
    // an ellipsis (the whole label in its title) rather than pushing the row onto two lines.
    let action_row = view! {
        <div class="fx-dline fx-toolbar" role="group" aria-label="Formula actions" data-skin0="action-row">
            {calc_options}
            {calculate}
            {apply.map(|apply| view! {
                <button type="button" data-command="explorer.apply"
                    on:click=move |_| {
                        settle_auto.run(());
                        apply.run(formula.get_untracked());
                    }>"Apply to cell"</button>
            })}
            <button type="button" class="fx-quiet fx-display-toggle" data-skin0="display-toggle"
                aria-expanded=move || display_open.get().to_string() aria-controls="fx-display"
                title=move || bench.display_label()
                on:click=move |_| display_open.update(|open| *open = !*open)>
                {move || bench.display_label()}
            </button>
            {(!docked).then(|| view! {
                <button type="button" data-skin0="share" on:click=share>"Share"</button>
            })}
            <button type="button" class="fx-more-toggle" data-skin0="more"
                aria-expanded=move || more_open.get().to_string() aria-controls="fx-more"
                on:click=move |_| more_open.update(|open| *open = !*open)>
                <span aria-hidden="true">"⋯ "</span><span class="fx-more-label">"Add-ins and tools"</span>
                <small>{move || match provider_catalogue.with(|c| c.functions.len()) { 0 => String::new(), n => format!(" · {n}") }}</small>
            </button>
        </div>
        <p class="fx-note" aria-live="polite" data-skin0="share-note">{move || share_note.get()}</p>
    };
    let keybar_open = RwSignal::new(false);
    let workbench = NodeRef::<leptos::html::Div>::new();
    let leave_workbench = move |event: FocusEvent| {
        let next = event.related_target().and_then(|target| target.dyn_into::<Node>().ok());
        // Keep the key bar in place while focus moves to an action. Collapsing it on
        // editor blur moves the buttons between pointer down and pointer up.
        if !workbench.get_untracked().is_some_and(|bench| bench.contains(next.as_ref())) {
            keybar_open.set(false);
        }
    };
    let keybar = move || {
        keybar_open.get().then(|| {
            let keys = KEYS
                .iter()
                .map(|key| {
                    view! {
                        <button type="button" tabindex="-1"
                            on:mousedown=move |event| { event.prevent_default(); insert_at_caret(bench, key); }>{*key}</button>
                    }
                })
                .collect_view();
            view! {
                <div class="fx-keybar" data-skin0="keybar" role="group" aria-label="Formula keys">
                    <div class="fx-keybar-keys">{keys}</div>
                    <button type="button" tabindex="-1" class="fx-keybar-fixed"
                        on:mousedown=move |event| { event.prevent_default(); tab.set(Tab::Functions); }>"fx"</button>
                    <button type="button" tabindex="-1" class="fx-keybar-fixed" aria-label="Calculate"
                        on:mousedown=move |event| { event.prevent_default(); commit.run(()); }>"↵"</button>
                </div>
            }
        })
    };
    assist.set_dom_id("formula");
    // dc-scfr4: the formula, then the answer band directly under it; the key bar (narrow layout,
    // while editing) belongs to the formula.
    let card = view! {
        <section class="fx-card" aria-label="Formula and answer">
            <div class="dna-fe-editor" on:focusin=move |_| keybar_open.set(true)
                on:keydown:capture=f9_in_formula>
                {assist.anchored_field(Signal::derive(Vec::new), Some(keys), 3, "=SUM(1,2,3)")}
            </div>
            {keybar}
            {answer::line(bench, port, page, auto_waiting)}
            {move || {
                let names = bench.only_in_workbook();
                (!names.is_empty()).then(|| view! {
                    <p class="fx-note" data-onecalc="only-in-workbook">
                        {format!("{} {} in the workbook but not in this trial. Apply the formula to the cell to see its result.",
                            names.join(", "), if names.len() == 1 { "works" } else { "work" })}
                    </p>
                })
            }}
        </section>
    };
    let rule_type = RwSignal::new("greater".to_owned());
    let rule_operand = RwSignal::new(String::new());
    let apply_rule = move |_| {
        let operand = rule_operand.get_untracked();
        let rule = match rule_type.get_untracked().as_str() {
            "less" => ConditionalRule::LessThan(operand),
            "equal" => ConditionalRule::EqualTo(operand),
            "formula" => ConditionalRule::Expression(operand),
            _ => ConditionalRule::GreaterThan(operand),
        };
        set_rule.run(Some(rule));
    };
    let presets = PRESETS
        .iter()
        .map(|code| {
            view! {
                <button type="button" class="fx-chip" data-skin0="format-preset"
                    aria-pressed=move || (format.get() == *code).to_string()
                    on:click=move |_| format.set((*code).to_owned())>{*code}</button>
            }
        })
        .collect_view();
    let display = view! {
        <section class="fx-display" id="fx-display" data-skin0="display"
            data-open=move || display_open.get().to_string() aria-label="Display and settings">
            <div class="fx-group">
                <h3>"Number format"</h3>
                <label class="fx-field">"Format code"
                    <input data-skin0="format" prop:value=move || format.get()
                        on:input=move |event| format.set(event_target_value(&event)) />
                </label>
                <div class="fx-chips" role="group" aria-label="Common formats">{presets}</div>
                <p class="fx-hint">"The format changes how the answer looks, never the value."</p>
            </div>
            <div class="fx-group">
                <h3>"Arrays"</h3>
                <label class="fx-check">
                    <input type="checkbox" data-skin0="array-headers" prop:checked=move || bench.headers.get()
                           on:change=move |event| {
                               bench.headers.set(event_target_checked(&event));
                               write_link(bench);
                           } />
                    "Row and column headers"
                </label>
                <p class="fx-hint">"Numbers the rows and columns of an array answer. Off, the array is plain."</p>
            </div>
            <div class="fx-group">
                <h3>"Conditional formatting"</h3>
                <div class="fx-row">
                    <label class="fx-field">"Rule"
                        <select data-skin0="rule" prop:value=rule_type on:change=move |event| rule_type.set(event_target_value(&event))>
                            <option value="greater">"Greater than"</option>
                            <option value="less">"Less than"</option>
                            <option value="equal">"Equal to"</option>
                            <option value="formula">"Formula"</option>
                        </select>
                    </label>
                    <label class="fx-field">{move || if rule_type.get() == "formula" { "Formula for the first result cell (A1)" } else { "Value or formula" }}
                        <input data-skin0="rule-operand" prop:value=rule_operand on:input=move |event| rule_operand.set(event_target_value(&event))/>
                    </label>
                </div>
                <div class="fx-row">
                    <button type="button" data-skin0="apply-rule"
                        disabled=move || pinned.with(Option::is_none) || rule_operand.with(|text| text.trim().is_empty())
                        on:click=apply_rule>"Apply rule"</button>
                    <button type="button" data-skin0="undo-rule" disabled=move || conditional.with(Option::is_none)
                        on:click=move |_| set_rule.run(None)>"Remove rule"</button>
                </div>
                <p class="fx-hint">"One rule; a cell it holds for is marked in the answer."</p>
            </div>
            <div class="fx-group fx-changes">
                <h3>"These change the answer"</h3>
                <label class="fx-field">"Locale"
                    <select data-skin0="locale" prop:value=move || culture.get()
                            on:change=move |event| culture.set(event_target_value(&event))>
                        <option value="en-US">"English (US)"</option>
                        <option value="en-ZA">"English (South Africa)"</option>
                        <option value="fr-FR">"French (France)"</option>
                        <option value="de-DE">"German (Germany)"</option>
                    </select>
                </label>
                <label class="fx-check">
                    <input type="checkbox" data-skin0="date-1904" prop:checked=move || date_1904.get()
                           on:change=move |event| date_1904.set(event_target_checked(&event)) />
                    "1904 date system: day 0 is 1 January 1904"
                </label>
                <label class="fx-check">
                    <input type="checkbox" data-skin0="legacy-form" prop:checked=move || legacy.get()
                           on:change=move |event| legacy.set(event_target_checked(&event)) />
                    "Legacy formula: implicit intersection, one value, as Excel 2019 and earlier"
                </label>
            </div>
            <div class="fx-group">
                {microscope::look_closer(bench, look_open)}
            </div>
        </section>
    };
    let starters = gallery::starters();
    let count = starters.len();
    let start_items = starters
        .iter()
        .enumerate()
        .map(|(index, starter)| {
            let text = starter.formula.clone();
            let title = starter.title.clone();
            view! {
                <li>
                    <button type="button" class="fx-starter" data-skin0="starter"
                        aria-current=move || (story.get() == Some(index)).then_some("step")
                        on:click=move |_| {
                            story.set(Some(index));
                            formula.set(text.clone());
                            assist.start_edit(text.clone());
                            commit.run(());
                        }>
                        <span class="fx-num">{index + 1}</span>{title}
                    </button>
                </li>
            }
        })
        .collect_view();
    let story_line = move || {
        let index = story.get()?;
        let starter = gallery::starters().into_iter().nth(index)?;
        let look = starter.opens == "look";
        Some(view! {
            <div class="fx-story" data-skin0="story">
                <p><b>"Notice: "</b>{starter.notice}</p>
                <p><b>"Try: "</b>{starter.try_this}</p>
                {look.then(|| view! {
                    <button type="button" data-skin0="look-closer-lesson" on:click=move |_| {
                        formula.set("=0.1+0.2".to_owned());
                        assist.start_edit("=0.1+0.2".to_owned());
                        commit.run(());
                        display_open.set(true);
                        look_open.set(true);
                        bench.tab.set(Tab::Display);
                    }>"Load =0.1+0.2 and look closer"</button>
                })}
                <p class="fx-hint">{format!("Start here · {} of {count}", index + 1)}</p>
            </div>
        })
    };
    let start = (!docked).then(|| {
        view! {
            <section class="fx-start" aria-labelledby="fx-start-heading" data-skin0="start">
                <h2 id="fx-start-heading">"Formula Examples - Start Here"</h2>
                <ol class="fx-starters">{start_items}</ol>
                {story_line}
            </section>
        }
    });
    let tab_button = move |which: Tab, label: &'static str| {
        view! {
            <button type="button" role="tab" data-skin0=format!("tab-{}", which.key())
                aria-selected=move || (tab.get() == which).to_string()
                on:click=move |_| {
                    tab.set(which);
                    if which == Tab::Steps { steps_open.set(true); }
                    if which == Tab::Display { display_open.set(true); }
                }>{label}</button>
        }
    };
    let tabs = view! {
        <div class="fx-tabs" role="tablist" aria-label="About this formula">
            {tab_button(Tab::Inputs, "Inputs")}
            {tab_button(Tab::Functions, "Functions")}
            {tab_button(Tab::Steps, "Steps")}
            {tab_button(Tab::Display, "Display")}
        </div>
    };
    // Compare (from the old microscope to Tools, fxi1 pick 10).
    let compare_view = view! {
        <details class="fx-compare" data-skin0="compare-tool">
            <summary>"Compare two formulas"</summary>
            {microscope::compare_tool(bench, other, other_result, allowance, compare)}
        </details>
    };
    // Mounted while closed, so the add-in list is known: Auto never runs a registered function.
    let module_changed = RwSignal::new(false);
    // Box the whole drawer once to keep the workbench mount within the wasm test stack.
    let more = view! {
        <section class="fx-more" id="fx-more" aria-label="Add-ins and tools" data-skin0="more-panel"
            hidden=move || !more_open.get()>
            <providers::Providers port catalogue=provider_catalogue module_changed changed=Callback::new(move |()| bench.paused.set(false)) draft
                insert=Callback::new(move |name: String| assist.insert_function(&name))/>
            <section class="dna-fe-section" aria-labelledby="fx-tools-heading">
                <h2 id="fx-tools-heading">"Tools"</h2>
                <tools::Files port draft open catalogue=provider_catalogue module_changed/>
                <tools::Suite port draft open provider_requirements/>
                {compare_view}
            </section>
        </section>
    }
    .into_any();
    let rail = rail::view(bench);
    let steps_view = steps::view(bench, commit);
    view! {
        <div class="fx-wrap">
            <div class="dna-fe-workbench fx-bench" data-skin0="bench" data-tab=move || tab.get().key()
                class:fx-docked=docked node_ref=workbench on:focusout=leave_workbench on:keydown=f9_on_bench
                on:mousedown=dna_kit::mac::pressed_button_takes_focus>
                <div class="fx-main">
                    {crate::rail::context_bar(bench, open)}
                    {caption}
                    {card}
                    {action_row}
                    {tabs}
                    {display}
                    {start}
                    {steps_view}
                    {more}
                </div>
                {rail}
            </div>
        </div>
    }
    .into_any()
}

/// The small box (Home, Play): the formula and its answer, and the page's link into the full
/// Explorer kept on the formula.
pub(crate) fn box_view(parts: Parts) -> AnyView {
    let Parts {
        bench,
        port,
        commit,
        page,
        auto_waiting,
        ..
    } = parts;
    let keys = Callback::new(move |event: leptos::ev::KeyboardEvent| {
        if event.key() == "Enter" && !event.shift_key() && !event.alt_key() {
            event.prevent_default();
            commit.run(());
        }
    });
    let f9_in_formula = move |event: leptos::ev::KeyboardEvent| {
        let (start, end) = bench.assist.selection();
        if event.key() == "F9" && !event.shift_key() && !event.ctrl_key() && !event.alt_key() && !event.meta_key() && start >= end {
            event.prevent_default();
            event.stop_propagation();
            commit.run(());
        }
    };
    Effect::new(move |_| {
        let fragment = ExplorerLink { formula: Some(bench.formula.get()), ..ExplorerLink::default() }.fragment();
        #[cfg(target_arch = "wasm32")]
        if let Some(link) = leptos::web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("onecalc-box-open"))
        {
            let _ = link.set_attribute("href", &format!("/onecalc/{fragment}"));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = fragment;
    });
    view! {
        <div class="fx-wrap">
            <div class="dna-fe-workbench fx-bench fx-boxed" data-skin0="box">
                <section class="fx-card" aria-label="Formula and answer">
                    <div class="dna-fe-editor" on:keydown:capture=f9_in_formula>
                        {bench.assist.anchored_field(Signal::derive(Vec::new), Some(keys), 2, "=SUM(1,2,3)")}
                    </div>
                    {answer::line(bench, port, page, auto_waiting)}
                </section>
            </div>
        </div>
    }
    .into_any()
}

fn crate_mode_key() -> &'static str {
    "dna-formula-explorer:calc"
}

/// The Calculation Options button and its menu (dc-scfr4), as on Excel's Formulas tab: Automatic
/// and Manual, the current one checked. Manual is the mode the link calls `calc=enter`: an edit
/// leaves the answer out of date until Enter, F9 or Calculate Now. Under them, as in Excel, the
/// Format Stale Values check (dc-1oo1j, on unless turned off): while it is on an out-of-date
/// answer is drawn struck through. It is the page's one setting, which the Classic grid reads too.
fn calc_options(bench: Bench) -> AnyView {
    use dna_kit::stale_values::{format_stale_values, set_format_stale_values};
    let mode = bench.mode;
    let open = RwSignal::new(false);
    let button = NodeRef::<leptos::html::Button>::new();
    let auto_item = NodeRef::<leptos::html::Button>::new();
    let manual_item = NodeRef::<leptos::html::Button>::new();
    let stale_item = NodeRef::<leptos::html::Button>::new();
    // The items in the order the arrow keys move through them.
    let items = [auto_item, manual_item, stale_item];
    let wrapper = NodeRef::<leptos::html::Div>::new();
    let item_of = move |which: CalcMode| if which == CalcMode::Auto { auto_item } else { manual_item };
    let focus = move |item: NodeRef<leptos::html::Button>| {
        if let Some(element) = item.get_untracked() {
            let _ = element.focus();
        }
    };
    let close = move |refocus: bool| {
        open.set(false);
        if refocus {
            focus(button);
        }
    };
    let choose = move |chosen: CalcMode| {
        mode.set(chosen);
        bench.paused.set(false);
        crate::remember(crate_mode_key(), chosen.key());
        close(true);
    };
    let toggle_stale = move |_| {
        set_format_stale_values(!format_stale_values());
        close(true);
    };
    let toggle = move |_| {
        let opening = !open.get_untracked();
        open.set(opening);
        if opening {
            // The menu is shown by the time a later task runs; the checked item takes focus.
            crate::later(0, move || focus(item_of(mode.get_untracked())));
        }
    };
    let keys = move |event: leptos::ev::KeyboardEvent| match event.key().as_str() {
        "Escape" => {
            event.prevent_default();
            event.stop_propagation();
            close(true);
        }
        "ArrowDown" | "ArrowUp" if !open.get_untracked() => {
            event.prevent_default();
            open.set(true);
            crate::later(0, move || focus(item_of(mode.get_untracked())));
        }
        key @ ("ArrowDown" | "ArrowUp" | "Home" | "End") => {
            event.prevent_default();
            let active = leptos::web_sys::window().and_then(|w| w.document()).and_then(|d| d.active_element());
            let at = items.iter().position(|item| {
                item.get_untracked().zip(active.as_ref()).is_some_and(|(item, active)| {
                    let item: &leptos::web_sys::Element = item.as_ref();
                    item == active
                })
            });
            let last = items.len() - 1;
            let next = match key {
                "Home" => 0,
                "End" => last,
                "ArrowDown" => at.map_or(0, |at| if at == last { 0 } else { at + 1 }),
                _ => at.map_or(last, |at| if at == 0 { last } else { at - 1 }),
            };
            focus(items[next]);
        }
        "Tab" => close(false),
        _ => {}
    };
    let leave = move |event: FocusEvent| {
        let next = event.related_target().and_then(|target| target.dyn_into::<Node>().ok());
        if !wrapper.get_untracked().is_some_and(|w| w.contains(next.as_ref())) {
            open.set(false);
        }
    };
    let check = move |checked: bool| if checked { "✓" } else { "" };
    let item = move |which: CalcMode, label: &'static str, key: &'static str| {
        view! {
            <button type="button" role="menuitemradio" class="fx-menu-item" data-skin0=format!("calc-{key}")
                node_ref=item_of(which) tabindex="-1"
                aria-checked=move || (mode.get() == which).to_string()
                on:click=move |_| choose(which)>
                <span class="fx-menu-check" aria-hidden="true">{move || check(mode.get() == which)}</span>
                {label}
            </button>
        }
    };
    view! {
        <div class="fx-calc" node_ref=wrapper on:focusout=leave on:keydown=keys>
            <button type="button" class="fx-calc-options" data-skin0="calc-options" node_ref=button
                aria-haspopup="menu" aria-controls="fx-calc-menu"
                aria-expanded=move || open.get().to_string()
                on:click=toggle>"Calculation Options"<span aria-hidden="true">" ▾"</span></button>
            <div class="fx-menu" role="menu" id="fx-calc-menu" data-skin0="calc-menu"
                aria-label="Calculation Options" hidden=move || !open.get()>
                {item(CalcMode::Auto, "Automatic", "auto")}
                {item(CalcMode::OnEnter, "Manual", "manual")}
                <div class="fx-menu-separator" role="separator"></div>
                <button type="button" role="menuitemcheckbox" class="fx-menu-item" data-skin0="calc-format-stale"
                    node_ref=stale_item tabindex="-1"
                    aria-checked=move || format_stale_values().to_string()
                    on:click=toggle_stale>
                    <span class="fx-menu-check" aria-hidden="true">{move || check(format_stale_values())}</span>
                    "Format Stale Values"
                </button>
            </div>
        </div>
    }
    // Boxed: as a concrete type the menu deepened the bench's view enough to overflow the 1 MiB
    // stack of a debug wasm test build while mounting.
    .into_any()
}

/// Inserts `text` at the caret of the formula field (the key bar, Alt+Enter).
pub(crate) fn insert_at_caret(bench: Bench, text: &str) {
    let (start, end) = bench.assist.selection();
    let current = bench.formula.get_untracked();
    let units: Vec<u16> = current.encode_utf16().collect();
    let (start, end) = (start.min(units.len()), end.min(units.len()).max(start.min(units.len())));
    let mut next: Vec<u16> = units[..start].to_vec();
    next.extend(text.encode_utf16());
    next.extend_from_slice(&units[end..]);
    let at = start + text.encode_utf16().count();
    bench.assist.place(String::from_utf16_lossy(&next), at);
}

/// The link of what is on screen: the formula, its inputs and the settings not at their default,
/// with the arrival's context kept (fxi1 pick 12). Written to the address bar without a new
/// history entry, and returned.
pub(crate) fn write_link(bench: Bench) -> String {
    let trial = Trial {
        formula: bench.formula.get_untracked(),
        culture: bench.culture.get_untracked(),
        number_format: bench.format.get_untracked(),
        inputs: bench.inputs.get_untracked(),
        date_1904: bench.date_1904.get_untracked(),
        legacy: bench.legacy.get_untracked(),
        ..Trial::default()
    };
    let mut link = ExplorerLink::of_trial(&trial);
    if let Some(arrived) = bench.arrival.with_untracked(|a| a.link.clone()) {
        link.from = arrived.from;
        link.guess = arrived.guess && bench.choice.get_untracked().is_none();
        link.choice = bench.choice.get_untracked();
    }
    if bench.mode.get_untracked() == CalcMode::OnEnter {
        link.calc = Some(CalcMode::OnEnter);
    }
    link.headers = bench.headers.get_untracked();
    let fragment = link.fragment();
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = leptos::web_sys::window() {
        let standalone = window
            .document()
            .and_then(|d| d.body())
            .is_some_and(|b| b.has_attribute("data-onecalc-standalone"));
        if standalone {
            if let Ok(history) = window.history() {
                let _ = history.replace_state_with_url(
                    &leptos::wasm_bindgen::JsValue::NULL,
                    "",
                    Some(&fragment),
                );
            }
        }
    }
    fragment
}

/// Copies `text` to the clipboard, where the browser allows it.
pub(crate) fn copy_text(text: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = leptos::web_sys::window() {
        let _ = window.navigator().clipboard().write_text(text);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = text;
}

/// Opens a page in a new tab (F1 on a function: its Handbook page).
pub(crate) fn open_page(url: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = leptos::web_sys::window() {
        let _ = window.open_with_url_and_target(url, "_blank");
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = url;
}
