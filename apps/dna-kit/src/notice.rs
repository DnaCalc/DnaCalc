//! The card for a gap between DNA Calc and Excel that a person can do something about. Its mark is a small amber (i) on
//! the corner of the control it concerns. The pointer on the mark, or the keyboard in that control, opens the card: what
//! differs, the choice, the way to more help and to all such settings, and the way to be rid of it. Every such gap uses
//! this one card, and has its entry in docs/design/COMPATIBILITY.md. The card for the steps kept for a report ([`crate::steps::card`]) is drawn here too.
use crate::ViewCommand;
use calc_skin::site::SitePage;
use dna_skin_runtime::commands::Args;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use std::time::Duration;
use web_sys::js_sys;

/// One of the answers a person can give.
#[derive(Clone, Copy)]
pub struct Choice {
    pub label: &'static str,
    pub chosen: bool,
    pub choose: fn(),
}

impl PartialEq for Choice {
    fn eq(&self, other: &Self) -> bool {
        (self.label, self.chosen) == (other.label, other.chosen)
    }
}

/// What a card says.
#[derive(Clone, Default, PartialEq)]
pub struct Gap {
    /// The name its hiding is remembered under. A card without one stays, and is not about Excel.
    pub notice: Option<&'static str>,
    pub title: String,
    pub text: String,
    pub choices: Vec<Choice>,
    /// Something to get elsewhere: its name, its address, and what to do with it.
    pub link: Option<(&'static str, &'static str, &'static str)>,
}

thread_local! {
    static REVISION: ArcRwSignal<u64> = ArcRwSignal::new(0);
}

/// Whether the person still wants this card, read reactively.
pub fn shown(notice: &str) -> bool {
    REVISION.with(ArcRwSignal::track);
    #[cfg(target_arch = "wasm32")]
    return window().local_storage().ok().flatten().and_then(|storage| storage.get_item(&key(notice)).ok().flatten()).as_deref() != Some("off");
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = notice;
        true
    }
}

#[cfg(target_arch = "wasm32")]
fn key(notice: &str) -> String {
    format!("dnacalc.notice.{notice}")
}

/// Shows a card or hides it, and remembers that in this browser.
pub fn show(notice: &str, on: bool) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = window().local_storage().ok().flatten() {
        let _ = if on { storage.remove_item(&key(notice)) } else { storage.set_item(&key(notice), "off") };
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (notice, on);
    REVISION.with(|revision| revision.update(|revision| *revision += 1));
}

/// The same levers for a key, a macro or an agent.
pub fn commands(session: crate::Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::global("compatibility.aptos", "Show Aptos in this font", &[], |invocation| {
            crate::fonts::choose(invocation.args.as_str() == Some("morrow"));
            Ok(())
        })
        .args(Args::Schema(serde_json::json!({ "type": "string", "enum": ["aptos", "morrow"] }))),
        ViewCommand::global("compatibility.font-card", "Show the card for a missing font", &[], |invocation| {
            show(crate::fonts::NOTICE, invocation.args.as_bool().unwrap_or(true));
            Ok(())
        })
        .args(Args::Schema(serde_json::json!({ "type": "boolean" }))),
        ViewCommand::global("compatibility.processor", "Calculate as this processor", &[], move |invocation| {
            let processor = invocation.args.as_str().and_then(crate::processor::named).ok_or("Say this, amd or intel.")?;
            let facts = untrack(|| session.summary()).and_then(|summary| summary.processor).ok_or("The processor cannot be chosen here.")?;
            if processor == calc_skin::Processor::This && !facts.this_available {
                return Err("This computer's own processor cannot be used here. Say amd or intel.".into());
            }
            crate::processor::choose(session, processor);
            Ok(())
        })
        .args(Args::Schema(serde_json::json!({ "type": "string", "enum": ["this", "amd", "intel"] }))),
        ViewCommand::global("compatibility.excel-version", "Answer as this version of Excel", &[], move |invocation| {
            let version = invocation.args.as_u64().and_then(|version| u32::try_from(version).ok()).ok_or("Say a version such as 2609.")?;
            let facts = untrack(|| session.summary()).and_then(|summary| summary.excel_version).ok_or("The version cannot be chosen here.")?;
            if !facts.known.contains(&version) {
                return Err(format!("DNA Calc knows these versions: {}.", facts.known.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")));
            }
            crate::excel_version::choose(session, version);
            Ok(())
        })
        .args(Args::Schema(serde_json::json!({ "type": "integer" }))),
    ]
}

/// Whether the panel is open. Something that leaves it waits a little, so that the pointer can cross to it.
#[derive(Clone, Copy)]
pub(crate) struct Panel {
    open: RwSignal<bool>,
    /// Opened from the control by the keyboard, which then needs a way in.
    by_keys: RwSignal<bool>,
    asked: StoredValue<u32>,
    pressed: StoredValue<f64>,
    /// The card, once it is drawn.
    pub node: NodeRef<leptos::html::Div>,
}

impl Panel {
    pub fn new() -> Self {
        Self { open: RwSignal::new(false), by_keys: RwSignal::new(false), asked: StoredValue::new(0),
            pressed: StoredValue::new(f64::NEG_INFINITY), node: NodeRef::new() }
    }

    pub fn is_open(self) -> bool {
        self.open.get()
    }

    pub fn stay(self) {
        self.asked.update_value(|asked| *asked += 1);
        self.open.set(true);
    }

    pub fn leave(self) {
        let asked = self.asked.try_update_value(|asked| { *asked += 1; *asked }).unwrap_or_default();
        set_timeout(move || {
            // A press on a choice doesn't bring Safari's keyboard to it, so the pointer holds the card open too.
            let inside = self.node.try_get_untracked().flatten().is_some_and(|panel| {
                document().active_element().is_some_and(|active| panel.contains(Some(&active)))
                    || panel.closest(".dna-notice:hover").is_ok_and(|under| under.is_some())
            });
            if self.asked.try_get_value() == Some(asked) && !inside {
                self.close();
            }
        }, Duration::from_millis(250));
    }

    pub fn close(self) {
        self.open.try_set(false);
        self.by_keys.try_set(false);
    }

    /// The pointer went down somewhere in the form: what has the keyboard next got it from the pointer.
    pub fn pressed(self) {
        self.pressed.set_value(js_sys::Date::now());
    }

    /// The control has the keyboard now.
    pub fn reached(self) {
        if js_sys::Date::now() - self.pressed.get_value() > 400. {
            self.by_keys.set(true);
            self.stay();
        }
    }

    /// Takes the keyboard into the open panel. Gives whether there is one.
    pub fn enter(self) -> bool {
        let first = self.node.get_untracked().and_then(|panel| panel.query_selector("input, a, button").ok().flatten())
            .and_then(|first| first.dyn_into::<web_sys::HtmlElement>().ok());
        let entered = first.is_some_and(|first| first.focus().is_ok());
        if entered {
            self.by_keys.set(false);
        }
        entered
    }
}

/// The card and its mark, at the upper right corner of the control that stands at `place` (left, top, width, height).
/// `more` is drawn below the text, and `settings` opens the place with all the settings of this kind.
pub(crate) fn card(panel: Panel, gap: Memo<Option<Gap>>, place: impl Fn() -> Option<[f64; 4]> + Copy + Send + Sync + 'static, back: Callback<()>,
    settings: Option<Callback<()>>, more: impl Fn() -> AnyView + Copy + Send + Sync + 'static) -> impl IntoView {
    let is_there = Memo::new(move |_| gap.with(Option::is_some) && place().is_some());
    let said = move |read: fn(&Gap) -> String| move || gap.with(|gap| gap.as_ref().map(read).unwrap_or_default());
    let choices = Memo::new(move |_| gap.with(|gap| gap.as_ref().map(|gap| gap.choices.clone()).unwrap_or_default()));
    let link = Memo::new(move |_| gap.with(|gap| gap.as_ref().and_then(|gap| gap.link)));
    let hides = Memo::new(move |_| gap.with(|gap| gap.as_ref().and_then(|gap| gap.notice)));
    let side = move |at: fn([f64; 4]) -> f64| move || place().map(|place| format!("{}px", at(place)));
    view! {
        <Show when=move || is_there.get()>
            <div class="dna-notice" data-dnacalc="compatibility-card" style:left=side(|[x, _, w, _]| x + w - 7.) style:top=side(|[_, y, ..]| y - 7.)
                on:pointerenter=move |_| panel.stay() on:pointerleave=move |_| panel.leave()
                on:focusin=move |_| panel.stay() on:focusout=move |_| panel.leave()
                on:keydown=move |event| if event.key() == "Escape" {
                    event.stop_propagation();
                    panel.close();
                    back.run(());
                }>
                <button type="button" class="dna-notice-mark" aria-label=said(|gap| if gap.notice.is_some() { format!("Compatibility: {}", gap.title) } else { gap.title.clone() })
                    aria-expanded=move || panel.open.get().to_string() on:click=move |_| panel.stay()>"i"</button>
                <Show when=move || panel.open.get()>
                    <div class="dna-notice-card" role="dialog" aria-label=said(|gap| gap.title.clone()) node_ref=panel.node>
                        <strong>{said(|gap| gap.title.clone())}</strong>
                        <p>{said(|gap| gap.text.clone())}</p>
                        {more()}
                        {move || choices.get().into_iter().map(|choice| view! {
                            <label><input type="radio" name="dna-notice-choice" prop:checked=choice.chosen
                                on:change=move |_| (choice.choose)()/>{choice.label}</label>
                        }).collect_view()}
                        {move || link.get().map(|(label, address, then)| view! {
                            <p><a href=address target="_blank" rel="noopener">{label}</a>". "{then}</p>
                        })}
                        {move || hides.get().map(|notice| view! {
                            <label class="dna-notice-hide"><input type="checkbox" on:change=move |_| {
                                panel.close();
                                show(notice, false);
                                back.run(());
                            }/>"Don't show this card again"</label>
                        })}
                        <div class="dna-notice-foot">
                            {move || hides.get().map(|_| view! {
                                <a href=SitePage::CompatibilityGuide.url() target="_blank" rel="noopener">"More about compatibility"</a>
                            })}
                            {settings.map(|settings| view! {
                                <button type="button" on:click=move |_| { panel.close(); settings.run(()); }>"All settings…"</button>
                            })}
                            <button type="button" on:click=move |_| { panel.close(); back.run(()); }>"Dismiss"</button>
                        </div>
                        <Show when=move || panel.by_keys.get()><small>"Press F1 to go into this card."</small></Show>
                    </div>
                </Show>
            </div>
        </Show>
    }
}
