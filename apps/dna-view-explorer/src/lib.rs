//! Skin zero, the Formula Explorer bench (fxi1: option B with the coordinator's picks). It receives
//! only the formula port.
//!
//! The main column holds the formula and its answer as one card, the Display disclosure, the Start
//! here strip and Steps; the rail beside it shows what the formula contains (Inputs, the function
//! under the caret with its Handbook link, the functions in the formula, Find a function). Below
//! the bench's two-column width (a container query, so the docked pane in DNA Calc folds too) the
//! rail becomes tabs under the answer.

mod answer;
mod bench;
pub mod daily;
pub mod gallery;
pub mod microscope;
mod providers;
mod rail;
mod steps;
mod tools;
mod workbook;
pub use workbook::install_docked;

use calc_formula_kernel::assist;
use calc_skin::{
    ArrayPosition, CalcGeneration, CalcMode, ConditionalRule, ExplorerLink, FormulaAnswer,
    FormulaQuery, FunctionList, FunctionSource, Provenance, ProviderCatalog, ProviderRequirement, Refusal,
    Shown, TestInput, Trial, TrialValue,
};
use std::sync::Arc;
use dna_formula_ui::formula_field::{FormulaAssist, TextBinding};
use dna_kit::{FormulaContext, FormulaView, Registry};
use dna_skin_runtime::{Live, RequestState};
use leptos::prelude::*;

pub const ID: &str = "skin-0";

/// The formula a first visit opens on: self-contained, so it pastes into Excel as it is.
pub const COLD_START: &str = "=PMT(6.5%/12, 30*12, -250000)";
/// What [`COLD_START`] is, said above the formula box while it is there.
pub const COLD_CAPTION: &str =
    "Monthly payment on a 250,000 loan at 6.5% over 30 years. Change any number.";

/// How long typing must pause before Auto calculates.
const AUTO_DELAY_MS: u32 = 300;
/// A calculation slower than this pauses Auto for the formula (fxi1 pick 6).
pub const SLOW_MS: f64 = 150.0;

const MODE_KEY: &str = "dna-formula-explorer:calc";
const STEPS_KEY: &str = "dna-formula-explorer:steps";

pub fn install(registry: &mut Registry) {
    registry.formula::<Explorer>();
}

struct Explorer;

/// Why a calculation runs: Auto after a pause in typing, or the reader asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    Auto,
    Asked,
}

/// The narrow layout's tabs under the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab {
    Inputs,
    Functions,
    Steps,
    Display,
}

impl Tab {
    fn key(self) -> &'static str {
        match self {
            Tab::Inputs => "inputs",
            Tab::Functions => "functions",
            Tab::Steps => "steps",
            Tab::Display => "display",
        }
    }
}

/// The milliseconds since an arbitrary origin, for timing a calculation.
fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        leptos::web_sys::js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.0
    }
}

/// The browser smoke's stand-in for a slow formula: `window.__onecalcSlowMs` adds that many
/// milliseconds to each measured calculation, so a test can show Auto pausing (fxi1 pick 6)
/// without a formula that is slow on every machine. Unset, it adds nothing.
fn test_delay_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        leptos::web_sys::window()
            .and_then(|window| {
                leptos::web_sys::js_sys::Reflect::get(&window, &"__onecalcSlowMs".into()).ok()
            })
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.0
    }
}

/// A value this browser remembers for the Explorer (the calculation mode, whether Steps is open).
pub(crate) fn remembered(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        leptos::web_sys::window()?
            .local_storage()
            .ok()
            .flatten()?
            .get_item(key)
            .ok()
            .flatten()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = key;
        None
    }
}

pub(crate) fn remember(key: &str, value: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = leptos::web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(key, value);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (key, value);
}

/// Runs `f` after `ms` milliseconds (in a browser; natively it never runs, and native tests drive
/// calculation through the buttons).
fn later(ms: u32, f: impl FnOnce() + 'static) {
    #[cfg(target_arch = "wasm32")]
    leptos::prelude::set_timeout(f, std::time::Duration::from_millis(u64::from(ms)));
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (ms, f);
}

/// The state a link or a context bar opened the bench with (fxi1 picks 12-14).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Arrival {
    pub link: Option<ExplorerLink>,
}

/// Everything the bench's parts share. Every field is a copyable handle.
#[derive(Clone, Copy)]
pub(crate) struct Bench {
    pub formula: RwSignal<String>,
    pub culture: RwSignal<String>,
    pub format: RwSignal<String>,
    pub date_1904: RwSignal<bool>,
    pub legacy: RwSignal<bool>,
    pub inputs: RwSignal<Vec<TestInput>>,
    /// The reader asked for the Inputs form with Add (dc-5z659); a new trial closes it again.
    pub inputs_open: RwSignal<bool>,
    pub result: RwSignal<RequestState<FormulaAnswer>>,
    /// The last answer that arrived, kept (dimmed) while an edit is pending.
    pub last: RwSignal<Live<FormulaAnswer>>,
    /// The formula text the last answer was calculated from.
    pub last_formula: RwSignal<String>,
    pub steps: RwSignal<RequestState<FormulaAnswer>>,
    pub mode: RwSignal<CalcMode>,
    pub paused: RwSignal<bool>,
    pub elapsed: RwSignal<Option<f64>>,
    pub steps_open: RwSignal<bool>,
    pub display_open: RwSignal<bool>,
    pub look_open: RwSignal<bool>,
    pub tab: RwSignal<Tab>,
    pub more_open: RwSignal<bool>,
    pub story: RwSignal<Option<usize>>,
    pub conditional: RwSignal<Option<ConditionalRule>>,
    pub pinned: RwSignal<Option<(CalcGeneration, ArrayPosition)>>,
    pub provider_catalogue: RwSignal<ProviderCatalog>,
    /// The functions of the workbook beside the Explorer, which the trial does not calculate with.
    pub workbook_functions: RwSignal<Option<Arc<FunctionList>>>,
    pub assist: FormulaAssist,
    pub arrival: RwSignal<Arrival>,
    /// A daily puzzle's choice, once the reader made one (`g`).
    pub choice: RwSignal<Option<u32>>,
    /// Row and column numbers around an array answer (Display, link key `hdr`; dc-zr6e1).
    pub headers: RwSignal<bool>,
}

/// The Inputs rows for `inputs`: one empty row when there are none, so there is a row to type in.
fn input_rows(inputs: Vec<TestInput>) -> Vec<TestInput> {
    if inputs.is_empty() {
        vec![TestInput {
            name: String::new(),
            constant: String::new(),
        }]
    } else {
        inputs
    }
}

impl Bench {
    /// The bench over `formula` and its field's `assist`, opened on `draft`'s settings and inputs.
    fn new(
        formula: RwSignal<String>,
        assist: FormulaAssist,
        draft: &Trial,
        mode: RwSignal<CalcMode>,
        steps_open: RwSignal<bool>,
    ) -> Self {
        Bench {
            formula,
            culture: RwSignal::new(draft.culture.clone()),
            format: RwSignal::new(draft.number_format.clone()),
            date_1904: RwSignal::new(draft.date_1904),
            legacy: RwSignal::new(draft.legacy),
            inputs: RwSignal::new(input_rows(draft.inputs.clone())),
            inputs_open: RwSignal::new(false),
            result: RwSignal::new(RequestState::default()),
            last: RwSignal::new(Live::Idle),
            last_formula: RwSignal::new(String::new()),
            steps: RwSignal::new(RequestState::default()),
            mode,
            paused: RwSignal::new(false),
            elapsed: RwSignal::new(None),
            steps_open,
            display_open: RwSignal::new(false),
            look_open: RwSignal::new(false),
            tab: RwSignal::new(Tab::Steps),
            more_open: RwSignal::new(false),
            story: RwSignal::new(None),
            conditional: RwSignal::new(None),
            pinned: RwSignal::new(None),
            provider_catalogue: RwSignal::new(ProviderCatalog::default()),
            workbook_functions: RwSignal::new(None),
            assist,
            arrival: RwSignal::new(Arrival::default()),
            choice: RwSignal::new(None),
            headers: RwSignal::new(false),
        }
    }

    /// The link the page opened with: its context bar, view, mode and a daily guess (fxi1 picks
    /// 12-14).
    pub(crate) fn arrive(self, link: ExplorerLink) {
        if let Some(calc) = link.calc {
            self.mode.set(calc);
        }
        self.choice.set(link.choice);
        self.headers.set(link.headers);
        self.arrive_view(link.view.as_deref());
        if let Some(step) = link
            .from
            .as_deref()
            .and_then(|from| from.strip_prefix("start:"))
            .and_then(|n| n.parse::<usize>().ok())
        {
            self.story.set(step.checked_sub(1));
        }
        self.arrival.set(Arrival { link: Some(link) });
    }

    /// Closes the context bar (dc-4lz0c): the bench forgets the link it arrived on, so the bar
    /// goes, an answer held back for a guess shows, and the address (what Share copies and a
    /// reload opens) keeps the formula without `from`, `g` or `guess`.
    pub(crate) fn close_context(self) {
        self.arrival.set(Arrival::default());
        self.choice.set(None);
        bench::write_link(self);
    }

    /// The setting markers beside the answer: settings that change it, when not at their default.
    pub fn markers(self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        let culture = self.culture.get();
        if culture != "en-US" {
            out.push(("locale", format!("Locale {culture}")));
        }
        if self.date_1904.get() {
            out.push(("date-1904", "1904 dates".to_owned()));
        }
        if self.legacy.get() {
            out.push(("legacy", "Legacy formula".to_owned()));
        }
        out
    }

    /// The functions of the formula that only the workbook beside the Explorer can calculate.
    pub(crate) fn only_in_workbook(self) -> Vec<String> {
        let held = |list: &[String], name: &str| list.iter().any(|one| one.eq_ignore_ascii_case(name));
        let own: Vec<String> = self.provider_catalogue.with(|info| info.functions.iter().map(|function| function.name.clone()).collect());
        self.workbook_functions.with(|list| {
            let Some(list) = list else { return Vec::new() };
            self.formula.with(|text| rail::functions_in(text)).into_iter()
                .filter(|(name, _)| !held(&own, name))
                .filter_map(|(name, _)| list.functions.iter().find(|function| {
                    function.source != FunctionSource::Name && function.name.eq_ignore_ascii_case(&name)
                }))
                .map(|function| function.name.clone())
                .collect()
        })
    }

    /// The Display disclosure's label: what it holds and its state.
    pub fn display_label(self) -> String {
        let locale = match self.culture.get().as_str() {
            "en-US" => "English (US)".to_owned(),
            "en-ZA" => "English (South Africa)".to_owned(),
            "fr-FR" => "French (France)".to_owned(),
            "de-DE" => "German (Germany)".to_owned(),
            other => other.to_owned(),
        };
        let dates = if self.date_1904.get() { "1904 dates" } else { "1900 dates" };
        let mut label = format!("Display & settings · {} · {locale} · {dates}", self.format.get());
        if self.legacy.get() {
            label.push_str(" · legacy formula");
        }
        if self.conditional.with(Option::is_some) {
            label.push_str(" · 1 rule");
        }
        if self.headers.get() {
            label.push_str(" · array headers");
        }
        label
    }
}

impl FormulaView for Explorer {
    fn mount(context: FormulaContext) -> AnyView {
        let formula = RwSignal::new(context.draft.formula.clone());
        let status = context.status;
        let clock = context.clock;
        let port = StoredValue::new_local(context.port);
        let caller = RwSignal::new(context.draft.caller.clone());
        let mode = RwSignal::new(
            remembered(MODE_KEY)
                .as_deref()
                .and_then(CalcMode::from_key)
                .unwrap_or_default(),
        );
        let steps_open = RwSignal::new(remembered(STEPS_KEY).as_deref() == Some("open"));
        let edits = RwSignal::new(0_u64);
        let text_binding = TextBinding::new(formula.into(), move |text| {
            formula.set(text);
            edits.update(|n| *n += 1);
        });
        let assist = FormulaAssist::new(text_binding);
        let bench = Bench::new(formula, assist, &context.draft, mode, steps_open);
        let Bench {
            culture,
            format,
            date_1904,
            legacy,
            inputs,
            result,
            last,
            last_formula,
            steps,
            paused,
            elapsed,
            conditional,
            pinned,
            provider_catalogue,
            workbook_functions,
            ..
        } = bench;
        if let Some(functions) = context.workbook_functions {
            Effect::new(move |_| {
                let functions = functions.get();
                assist.set_knows_functions(functions.is_some());
                workbook_functions.set(functions);
            });
        }
        let other = RwSignal::new(String::new());
        let other_result = RwSignal::new(RequestState::<FormulaAnswer>::default());
        let allowance = RwSignal::new("0".to_owned());
        // A second formula's verdict is not kept under text it was not computed from.
        Effect::new(move |_| {
            other.track();
            date_1904.track();
            legacy.track();
            culture.track();
            format.track();
            other_result.update(RequestState::edited);
        });
        let scratch = RwSignal::new(None);
        let snapshot = move || Trial {
            formula: formula.get_untracked(),
            culture: culture.get_untracked(),
            number_format: format.get_untracked(),
            // The 1900 serial; the host applies the date system.
            now: clock(),
            inputs: inputs.get_untracked(),
            caller: caller.get_untracked(),
            scratch: scratch.get_untracked(),
            date_1904: date_1904.get_untracked(),
            legacy: legacy.get_untracked(),
        };
        // What the trial depends on, without the clock: Auto compares it with the last request.
        let authored = move || {
            let mut trial = snapshot();
            trial.now = None;
            trial
        };
        let calculated = StoredValue::new(None::<Trial>);
        // An edit makes the answer and the steps out of date; the last answer stays to be shown
        // dimmed until the next one arrives (fxi1 pick 6).
        let edited = move || {
            other_result.update(RequestState::edited);
            pinned.set(None);
            result.update(RequestState::edited);
            steps.update(RequestState::edited);
            status.set("Ready");
        };
        if let Some(save) = context.persist {
            Effect::new(move |_| {
                save(Trial {
                    formula: formula.get(),
                    culture: culture.get(),
                    number_format: format.get(),
                    inputs: inputs.get(),
                    now: None,
                    caller: None,
                    scratch: None,
                    date_1904: date_1904.get(),
                    legacy: legacy.get(),
                })
            });
        }
        let draft = Callback::new(move |()| snapshot());
        let request = move |query: FormulaQuery,
                            state: RwSignal<RequestState<FormulaAnswer>>,
                            reason: Option<Reason>| {
            let Some(id) = state.try_update(RequestState::begin) else {
                return;
            };
            status.set("Calculating");
            let started = now_ms();
            let text = formula.get_untracked();
            port.with_value(|port| {
                port.ask(
                    query,
                    Box::new(move |answer| {
                        let took = now_ms() - started + test_delay_ms();
                        let outcome = if answer.is_ok() { "Ready" } else { "Needs attention" };
                        let coordinates = match (&answer, state == result) {
                            (Ok(FormulaAnswer::Evaluated(shown)), true) => current_result(shown),
                            (Ok(FormulaAnswer::Traced { result: shown, .. }), _) => {
                                current_result(shown)
                            }
                            _ => None,
                        };
                        // One pass answers both: the steps, and the answer they lead to.
                        let traced = match &answer {
                            Ok(FormulaAnswer::Traced { result: shown, trace }) => {
                                Some((shown.clone(), trace.clone()))
                            }
                            _ => None,
                        };
                        let kept = match &answer {
                            Ok(answer) => Live::Ready(answer.clone()),
                            Err(refusal) => Live::Refused(refusal.clone()),
                        };
                        let current = state.try_update(|state| state.finish(id, answer));
                        if current != Some(true) {
                            return;
                        }
                        if let Some(reason) = reason {
                            let _ = elapsed.try_set(Some(took));
                            let _ = paused.try_set(reason == Reason::Auto && took > SLOW_MS);
                            let shown = match (&traced, kept) {
                                (Some((shown, _)), _) => {
                                    Live::Ready(FormulaAnswer::Evaluated(shown.clone()))
                                }
                                (None, kept) => kept,
                            };
                            if state == steps {
                                // The answer line shows the traced pass's answer too.
                                if let Some((shown, _)) = &traced {
                                    let _ = result.try_update(|state| {
                                        let id = state.begin();
                                        state.finish(id, Ok(FormulaAnswer::Evaluated(shown.clone())));
                                    });
                                }
                            }
                            let _ = last.try_set(shown);
                            let _ = last_formula.try_set(text);
                        }
                        if let Some(coordinates) = coordinates {
                            let _ = pinned.try_set(Some(coordinates));
                        }
                        let _ = status.try_set(outcome);
                    }),
                )
            });
        };
        let calculate = move |reason: Reason| {
            let trial = snapshot();
            calculated.set_value(Some(authored()));
            if bench.steps_open.get_untracked() {
                request(FormulaQuery::Traced(trial), steps, Some(reason));
            } else {
                request(FormulaQuery::Evaluate(trial), result, Some(reason));
            }
        };
        // Auto (fxi1 pick 6): the ordinary cached Evaluate after a pause in typing. The browser
        // port answers synchronously on this thread, so a slow formula still holds the page for
        // its first run; the guard (`SLOW_MS`) pauses Auto after it, protecting the edits that
        // follow, not the first paste. A web worker would remove the wait; it is left for later.
        let uses_registered = move || {
            let names: Vec<String> = provider_catalogue.with(|info| {
                info.functions.iter().map(|f| f.name.to_ascii_uppercase()).collect()
            });
            !names.is_empty()
                && formula.with_untracked(|text| {
                    assist::highlight(text).iter().any(|run| {
                        run.role == assist::TokenRole::Function
                            && names.contains(&run.text.to_ascii_uppercase())
                    })
                })
        };
        let auto_waiting = RwSignal::new(false);
        Effect::new(move |_| {
            formula.track();
            inputs.track();
            culture.track();
            format.track();
            date_1904.track();
            legacy.track();
            bench.steps_open.track();
            let now = authored();
            if calculated.with_value(|done| done.as_ref() == Some(&now)) {
                return;
            }
            if mode.get_untracked() != CalcMode::Auto
                || paused.get_untracked()
                || formula.with_untracked(String::is_empty)
                || uses_registered()
            {
                auto_waiting.set(false);
                return;
            }
            auto_waiting.set(true);
            later(AUTO_DELAY_MS, move || {
                let _ = auto_waiting.try_set(false);
                let Some(current) = formula.try_get_untracked() else {
                    return;
                };
                let _ = current;
                // Manual chosen during the pause (dc-scfr4) leaves the edit out of date.
                if authored() != now
                    || bench.assist.composing.get_untracked()
                    || mode.get_untracked() != CalcMode::Auto
                {
                    return;
                }
                if calculated.with_value(|done| done.as_ref() == Some(&now)) {
                    return;
                }
                calculate(Reason::Auto);
            });
        });
        // An edit of any kind makes the answer out of date.
        Effect::new(move |previous: Option<()>| {
            edits.track();
            culture.track();
            format.track();
            date_1904.track();
            legacy.track();
            inputs.track();
            if previous.is_some() {
                edited();
            }
        });
        // A kept conditional rule follows each new answer (fxi1 pick 9): once a result is
        // pinned, the rule is asked of it, in a later turn (the local port is busy until then).
        let page_query = move |calc, position| {
            let query = match conditional.get_untracked() {
                Some(rule) => FormulaQuery::ConditionalFormat {
                    calc,
                    position,
                    rule,
                },
                None => FormulaQuery::ArrayWindow { calc, position },
            };
            request(query, result, None);
        };
        Effect::new(move |_| {
            let Some((calc, position)) = pinned.get() else {
                return;
            };
            let plain = result.with_untracked(|state| {
                matches!(state.live(), Live::Ready(FormulaAnswer::Evaluated(_)))
            });
            if plain && conditional.with_untracked(Option::is_some) {
                page_query(calc, position);
            }
        });
        let open = Callback::new(move |trial: Trial| {
            scratch.set(trial.scratch);
            formula.set(trial.formula);
            assist.start_edit(formula.get_untracked());
            culture.set(trial.culture);
            format.set(trial.number_format);
            inputs.set(input_rows(trial.inputs));
            bench.inputs_open.set(false);
            caller.set(trial.caller);
            date_1904.set(trial.date_1904);
            legacy.set(trial.legacy);
            paused.set(false);
            edits.update(|n| *n += 1);
        });
        let compare = move |_| {
            let mut trial = snapshot();
            pinned.set(None);
            request(FormulaQuery::Evaluate(trial.clone()), result, Some(Reason::Asked));
            trial.formula = other.get_untracked();
            request(FormulaQuery::EvaluateUnpinned(trial), other_result, None);
        };
        let page = Callback::new(move |position| {
            if let Some((calc, _)) = pinned.get_untracked() {
                page_query(calc, position);
            }
        });
        let set_rule = Callback::new(move |rule: Option<ConditionalRule>| {
            conditional.set(rule);
            if let Some((calc, position)) = pinned.get_untracked() {
                page_query(calc, position);
            }
        });
        let provider_requirements = Signal::derive(move || {
            provider_catalogue.with(|info| {
                info.libraries
                    .iter()
                    .map(|library| ProviderRequirement {
                        name: library
                            .path
                            .rsplit(['/', '\\'])
                            .next()
                            .unwrap_or(&library.path)
                            .to_owned(),
                        sha256: library.sha256.clone(),
                    })
                    .collect()
            })
        });
        Effect::new(move |_| {
            let names = inputs.with(|rows| {
                rows.iter()
                    .map(|row| row.name.trim().to_owned())
                    .filter(|name| !name.is_empty())
                    .collect()
            });
            // The trial's own functions first: those it calculates with.
            let mut list = provider_catalogue.with(|info| providers::described(&info.functions));
            workbook_functions.with(|held| list.functions.extend(held.iter().flat_map(|held| held.functions.iter().cloned())));
            let (functions, described) = dna_formula_ui::function_card::functions_in_scope(&list);
            assist.scope().set(assist::Scope { names, functions, described });
        });
        assist.enable_part_evaluation(move |start, len, done| {
            let trial = snapshot();
            port.with_value(|port| {
                port.ask(
                    FormulaQuery::EvaluatePart { trial, start, len },
                    Box::new(move |response| {
                        done(match response {
                            Ok(FormulaAnswer::Part(part)) => Ok(part.literal),
                            Err(refusal) => Err(refusal_reason(&refusal)),
                            _ => Err("Unexpected formula reply".into()),
                        });
                    }),
                )
            });
        });
        // A linked example, a first visit and a restored draft open calculated, with the built-in
        // catalogue only (registered functions run on an explicit request).
        // A link that opens on Steps gets both from one built-ins-only pass.
        let preview = move || {
            calculated.set_value(Some(authored()));
            if bench.steps_open.get_untracked() {
                request(FormulaQuery::TracedPreview(snapshot()), steps, Some(Reason::Asked));
            } else {
                request(FormulaQuery::Preview(snapshot()), result, Some(Reason::Asked));
            }
        };
        let commit = Callback::new(move |()| {
            paused.set(false);
            calculate(Reason::Asked);
        });
        // The link the page opened with. A later `hashchange` (another link opened in the same
        // tab) opens that link.
        if let Some(link) = context.link.clone() {
            bench.arrive(link);
        }
        if context.auto_preview && !formula.get_untracked().is_empty() {
            preview();
        }
        if context.apply.is_none() {
            #[cfg(target_arch = "wasm32")]
            {
                let handle = window_event_listener(leptos::ev::hashchange, move |_| {
                    let Some(link) = leptos::web_sys::window()
                        .and_then(|w| w.location().hash().ok())
                        .and_then(|hash| ExplorerLink::parse(&hash))
                        .filter(|link| link.formula.is_some())
                    else {
                        return;
                    };
                    open.run(link.trial());
                    bench.arrive(link);
                    preview();
                });
                on_cleanup(move || handle.remove());
            }
        }
        // An explicit action on the formula (Apply to cell) drops a pending Auto calculation, so
        // its outcome is not overwritten a moment later by a calculation nobody asked for.
        let settle_auto = Callback::new(move |()| calculated.set_value(Some(authored())));
        let parts = bench::Parts {
            settle_auto,
            bench,
            port,
            draft,
            open,
            commit,
            page,
            set_rule,
            compare: Box::new(compare),
            other,
            other_result,
            allowance,
            apply: context.apply,
            provider_requirements,
            auto_waiting,
        };
        if context.compact {
            return bench::box_view(parts);
        }
        bench::view(parts)
    }
}

/// A bench over `formula`, as a page opens it with no link, for the unit tests.
#[cfg(test)]
pub(crate) fn test_bench(formula: &str) -> Bench {
    let text = RwSignal::new(formula.to_owned());
    let draft = Trial {
        formula: formula.to_owned(),
        ..Trial::default()
    };
    Bench::new(
        text,
        FormulaAssist::new(text),
        &draft,
        RwSignal::new(CalcMode::Auto),
        RwSignal::new(false),
    )
}

fn current_result(shown: &Shown<TrialValue>) -> Option<(CalcGeneration, ArrayPosition)> {
    let Provenance::Calculated { calc } = shown.provenance else {
        return None;
    };
    let position = match shown.value {
        TrialValue::Array { position, .. } => position,
        TrialValue::Scalar(_) => ArrayPosition::default(),
    };
    Some((calc, position))
}

pub(crate) fn refusal_reason(refusal: &Refusal) -> String {
    match refusal {
        Refusal::Invalid { reason }
        | Refusal::Transport(reason)
        | Refusal::RequiresWorkbook { reason, .. } => reason.clone(),
        Refusal::NotAvailableHere {
            capability: calc_skin::Capability::NativeAddins,
            ..
        } => "Native add-ins require the Windows desktop app".into(),
        Refusal::NotModelled { owner, what } => format!("{what} ({owner})"),
        _ => format!("{refusal:?}"),
    }
}

