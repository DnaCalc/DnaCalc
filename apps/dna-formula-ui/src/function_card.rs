//! The help that a formula field shows while a function is chosen or its arguments are typed. Built-in functions and those of
//! add-ins, VBA code and LAMBDA names look the same: the signature with the argument at the caret, what that argument is
//! for, what the function does, and a link to more.
//!
//! The card and the completion list are one element of the field that owns them, in the browser's top layer: nothing cuts
//! them off, they stay inside the window, and they are gone with the field (docs/architecture/ADDIN_INTELLISENSE.md).

use crate::editor::Popup;
use crate::formula_field::{FormulaAssist, signature_pieces};
use calc_fml::assist::{self, Proposal};
use calc_fml::{CallableDescriptor, CallableParameter, parse_formula};
use calc_func::{FunctionCallTarget, help};
use calc_skin::{FunctionList, FunctionSource, site::handbook_page, web_page};
use leptos::prelude::*;
use std::sync::Arc;
use wasm_bindgen::{JsCast, JsValue, prelude::Closure};

/// The functions of `list` in the form that completion and argument help read.
pub fn functions_in_scope(list: &FunctionList) -> (Vec<String>, Vec<CallableDescriptor>) {
    let names = list.functions.iter().map(|function| function.name.clone()).collect();
    let described = list.functions.iter()
        .map(|function| CallableDescriptor {
            name: function.name.clone(),
            origin: match function.source {
                FunctionSource::Addin => function.origin.clone(),
                FunctionSource::Vba => format!("VBA, {}", function.origin),
                FunctionSource::Name => "Name in this workbook".to_owned(),
            },
            category: function.category.clone(),
            description: function.description.clone(),
            help_topic: function.help_topic.clone(),
            parameters: function.arguments.iter()
                .map(|argument| CallableParameter {
                    name: argument.name.clone(),
                    description: argument.description.clone(),
                    optional: argument.optional,
                    repeats: argument.repeats,
                })
                .collect(),
            ..CallableDescriptor::default()
        })
        .collect();
    (names, described)
}

/// Gives the field the workbook's functions as they become known.
pub fn attach_functions(assist: FormulaAssist, functions: Signal<Option<Arc<FunctionList>>>) {
    Effect::new(move |_| {
        let list = functions.get();
        assist.set_knows_functions(list.is_some());
        if let Some(list) = list {
            let (functions, described) = functions_in_scope(&list);
            assist.scope().update(|scope| {
                scope.functions = functions;
                scope.described = described;
            });
            // A person types faster than the first list comes.
            if untrack(|| assist.help_wanted()) {
                assist.complete_at(&assist.text.get_untracked(), assist.caret.get_untracked(), true);
            }
        }
    });
}

/// What the card says of one function.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FunctionCard {
    /// The signature before, at and after the argument at the caret.
    pub signature: (String, String, String),
    /// The argument at the caret: its name, whether a call may leave it out, and what it is for.
    pub argument: Option<(String, bool, String)>,
    pub description: String,
    /// The page that explains the function, and what the link says.
    pub link: Option<(String, &'static str)>,
    /// Where a function that is not built in comes from.
    pub origin: String,
}

impl FunctionCard {
    /// The card of a built-in function, with the argument that a call is at.
    pub fn built_in(target: FunctionCallTarget<'static>, active: Option<usize>) -> Self {
        let parameters = target.signature_help().parameters;
        let at = active.and_then(|active| {
            parameters.get(active).or_else(|| parameters.last().filter(|parameter| parameter.repeats))
        });
        let name = target.spelling();
        Self {
            signature: match active {
                Some(active) => signature_pieces(target, active),
                None => unmarked(signature_pieces(target, 0)),
            },
            argument: at.map(|parameter| {
                let text = help::argument_description(target, parameter.name).unwrap_or_default();
                (parameter.name.to_owned(), parameter.optional && !parameter.repeats, text.to_owned())
            }),
            description: help::description(target).unwrap_or_default().to_owned(),
            link: handbook_page(name).map(|page| (page.url.to_owned(), "Handbook"))
                .or_else(|| help::help(target)?.source.map(|url| (url.to_owned(), "Microsoft's article"))),
            origin: String::new(),
        }
    }

    /// The card of a function that is not built in.
    pub fn registered(function: &CallableDescriptor, active: Option<usize>) -> Self {
        let signature = if function.parameters.is_empty() && function.origin.is_empty() {
            // Nobody said which arguments it takes.
            (format!("{}(...)", function.name), String::new(), String::new())
        } else {
            match active {
                Some(active) => function.signature_pieces(active),
                None => unmarked(function.signature_pieces(0)),
            }
        };
        Self {
            signature,
            argument: active.and_then(|active| function.parameter_at(active))
                .map(|held| (held.name.clone(), held.optional && !held.repeats, held.description.trim().to_owned())),
            description: function.description.trim().to_owned(),
            link: web_page(&function.help_topic).map(|url| (url.to_owned(), "Help")),
            origin: function.origin.clone(),
        }
    }

    fn proposed(proposal: &Proposal) -> Option<Self> {
        proposal.target.map(|target| Self::built_in(target, None))
            .or_else(|| proposal.descriptor.as_ref().map(|function| Self::registered(function, None)))
    }

    /// The card. While a cell is pointed at only the signature stays, so that the card covers few of the cells.
    pub fn view(self, brief: bool) -> impl IntoView {
        let (before, current, after) = self.signature;
        let argument = self.argument.filter(|(_, optional, text)| !brief && (*optional || !text.is_empty()))
            .map(|(name, optional, text)| view! {
                <p class="oc-card-argument" data-onecalc="argument-help">
                    <b>{name}</b>
                    {optional.then(|| view! { <i>"optional"</i> })}
                    <span>{text}</span>
                </p>
            });
        let description = (!brief && !self.description.is_empty())
            .then(|| view! { <p class="oc-card-about" data-onecalc="card-description">{self.description}</p> });
        let link = self.link.filter(|_| !brief).map(|(url, label)| view! {
            <a href=url target="_blank" rel="noopener noreferrer" tabindex="-1" data-onecalc="card-link">{label}</a>
        });
        let origin = (!brief && !self.origin.is_empty())
            .then(|| view! { <span data-onecalc="card-origin">{self.origin}</span> });
        let more = (link.is_some() || origin.is_some())
            .then(|| view! { <footer>{origin}{link}</footer> });
        view! {
            <div class="oc-card" data-onecalc="function-card">
                <div class="oc-sig" data-onecalc="signature">
                    {before}
                    <strong data-onecalc="active-parameter">{current}</strong>
                    {after}
                </div>
                {argument}
                {description}
                {more}
            </div>
        }
    }
}

/// A signature with none of its arguments marked.
fn unmarked((before, current, after): (String, String, String)) -> (String, String, String) {
    (before + &current + &after, String::new(), String::new())
}

/// What the floating element holds now.
#[derive(Clone, PartialEq)]
enum Shown {
    Nothing,
    /// The completion list, with the card of the chosen function.
    List(Option<FunctionCard>),
    Call(FunctionCard, bool),
    /// A call of a function that nobody has.
    Unknown(String),
}

/// A listener on the window that goes with its owner.
fn on_window(event: &'static str, run: impl Fn() + 'static) {
    let listener = Closure::<dyn Fn()>::new(run);
    let _ = window().add_event_listener_with_callback_and_bool(event, listener.as_ref().unchecked_ref(), true);
    let listener = StoredValue::new_local(listener);
    on_cleanup(move || {
        listener.try_with_value(|listener| {
            let _ = window().remove_event_listener_with_callback_and_bool(event, listener.as_ref().unchecked_ref(), true);
        });
    });
}

/// Where the text that the card belongs to begins, in the window: its left edge, its top and its bottom.
pub type Place = (f64, f64, f64);

impl FormulaAssist {
    /// Where in the text the card belongs: the start of the name being typed, or of the call at the caret.
    pub fn card_start(self) -> usize {
        self.popup.with(|popup| match popup {
            Popup::Open { completion, .. } => Some(completion.replace.start),
            Popup::Hidden => None,
        })
        .or_else(|| self.call.with(|call| call.as_ref().map(|call| call.callee_span.start)))
        .unwrap_or_else(|| self.caret.get())
    }

    fn shown_now(self) -> Shown {
        if !self.help_wanted() {
            return Shown::Nothing;
        }
        if self.popup.with(Popup::is_open) {
            return Shown::List(self.popup.with(Popup::selected).as_ref().and_then(FunctionCard::proposed));
        }
        let Some(call) = self.call.get() else { return Shown::Nothing };
        let brief = self.points();
        let active = Some(call.active_argument);
        if let Some(target) = call.target {
            return Shown::Call(FunctionCard::built_in(target, active), brief);
        }
        if let Some(function) = &call.registered {
            return Shown::Call(FunctionCard::registered(function, active), brief);
        }
        // A LET name or a parameter can hold a LAMBDA, and until the workbook's functions are known nothing is unknown.
        let local = self.text.with(|text| {
            assist::locals_at(&parse_formula(text), text, call.call_span.end())
                .iter().chain(&assist::locals_at(&parse_formula(text), text, self.caret.get()))
                .any(|name| name.eq_ignore_ascii_case(&call.callee))
        });
        if local || !self.knows_functions() { Shown::Nothing } else { Shown::Unknown(call.callee) }
    }

    /// The help of a field that its owner draws, such as the formula bar: under the field, where the text begins that it is
    /// for. The owner tells the field's events with [`Self::follow`] and [`Self::set_focused`].
    pub fn help_beside(self) -> impl IntoView {
        let copy = NodeRef::<leptos::html::Span>::new();
        let before = move || {
            let at = self.card_start();
            self.text.with(|text| {
                let units: Vec<u16> = text.encode_utf16().take(at).collect();
                String::from_utf16_lossy(&units).rsplit('\n').next().unwrap_or_default().to_owned()
            })
        };
        let place = move || {
            let field = self.field.get_untracked()?;
            let held = field.get_bounding_client_rect();
            let width = copy.get_untracked()?.get_bounding_client_rect().width();
            let left = held.left() + width - f64::from(field.scroll_left());
            Some((left.clamp(held.left(), held.right()), held.top(), held.bottom()))
        };
        view! {
            <span class="oc-measure" aria-hidden="true" node_ref=copy>{before}</span>
            {self.floating(place)}
        }
    }

    /// The caret or the text of the owner's field changed.
    pub fn follow(self, text_changed: bool) {
        let Some(field) = self.field.get_untracked() else { return };
        let text = field.value();
        let at = field.selection_start().ok().flatten().map_or(0, |at| at as usize);
        self.caret.set(at);
        self.complete_at(&text, at, text_changed);
    }

    /// The completion list and the card, as one element that floats at `place`. Its owner mounts it once in the field.
    pub(crate) fn floating(self, place: impl Fn() -> Option<Place> + Copy + 'static) -> impl IntoView {
        let float = NodeRef::<leptos::html::Div>::new();
        let shown = Memo::new(move |_| self.shown_now());
        let open = Memo::new(move |_| shown.with(|shown| *shown != Shown::Nothing));
        let settle = move || {
            // The next frame can find the field gone.
            let Some(open) = open.try_get_untracked() else { return };
            let Some(float) = float.get_untracked() else { return };
            // The top layer, where the browser has it. An older one keeps the element above the page's other parts.
            let method = if open { "showPopover" } else { "hidePopover" };
            if let Ok(call) = js_sys::Reflect::get(&float, &JsValue::from_str(method))
                && let Some(call) = call.dyn_ref::<js_sys::Function>()
                && float.matches(":popover-open").unwrap_or(false) != open
            {
                let _ = call.call0(&float);
            }
            if let Some((left, top, bottom)) = place().filter(|_| open) {
                settle_at(&float, left, top, bottom);
            }
        };
        Effect::new(move |_| {
            shown.track();
            self.card_start();
            self.popup.track();
            settle();
        });
        on_window("scroll", settle);
        on_window("resize", settle);
        // A field whose own text takes a new size, or whose cell moves, ends its key with the frame.
        Effect::new(move |_| {
            self.text.track();
            request_animation_frame(settle);
        });
        let content = move || match shown.get() {
            Shown::Nothing => ().into_any(),
            Shown::List(card) => view! { {self.popup()}{card.map(|card| card.view(false))} }.into_any(),
            Shown::Call(card, brief) => card.view(brief).into_any(),
            Shown::Unknown(name) => view! {
                <div class="oc-card oc-err" data-onecalc="signature">{format!("DNA Calc knows no function named {name}")}</div>
            }.into_any(),
        };
        view! {
            <div class="oc-float" popover="manual" data-onecalc="formula-help" node_ref=float
                // The field keeps the keyboard and its caret, whatever is pressed here.
                on:mousedown=|event| event.prevent_default()
                on:pointerdown=|event| event.stop_propagation()
                on:click=|event| event.stop_propagation()
                on:dblclick=|event| event.stop_propagation()>
                {content}
            </div>
        }
    }
}

/// The room between the card and the text, and between the card and the window's edge.
const GAP: f64 = 3.0;

/// Puts the element under the text, or above it where the window ends, and keeps it inside the window.
fn settle_at(float: &web_sys::HtmlDivElement, left: f64, top: f64, bottom: f64) {
    let size = |value: Result<JsValue, JsValue>| value.ok().and_then(|value| value.as_f64()).unwrap_or(0.0);
    let (width, height) = (size(window().inner_width()), size(window().inner_height()));
    let style = web_sys::HtmlElement::style(float);
    // The chosen entry of a long list stays in sight.
    if let (Ok(Some(list)), Ok(Some(chosen))) = (float.query_selector(".oc-pop"), float.query_selector(".oc-sel"))
        && let Some(chosen) = chosen.dyn_ref::<web_sys::HtmlElement>()
    {
        let (from, to) = (chosen.offset_top() - list.client_top(), chosen.offset_top() + chosen.offset_height());
        if from < list.scroll_top() {
            list.set_scroll_top(from);
        } else if to > list.scroll_top() + list.client_height() {
            list.set_scroll_top(to - list.client_height());
        }
    }
    let own = float.get_bounding_client_rect();
    let x = left.min(width - own.width() - GAP).max(GAP);
    let under = bottom + GAP;
    let above = top - GAP - own.height();
    let y = if under + own.height() <= height || above < 0.0 { under } else { above };
    let _ = style.set_property("left", &format!("{x}px"));
    let _ = style.set_property("top", &format!("{y}px"));
    // The text can be out of sight, scrolled away.
    let _ = style.set_property("visibility", if bottom < 0.0 || top > height { "hidden" } else { "visible" });
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::{FunctionArgument, FunctionFacts};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn built_in_and_add_in_functions_have_the_same_card() {
        let round = FunctionCard::built_in(assist::function_named("round").unwrap(), Some(1));
        assert_eq!(round.signature, ("ROUND(number, ".into(), "num_digits".into(), ")".into()));
        assert_eq!(round.argument.unwrap().0, "num_digits");
        assert_eq!(round.link.unwrap().1, "Handbook");
        assert!(!round.description.is_empty());
        // In the list no argument is at the caret yet.
        let sum = FunctionCard::built_in(assist::function_named("sum").unwrap(), None);
        assert_eq!((sum.signature, sum.argument), (("SUM(number1, [number2], ...)".into(), String::new(), String::new()), None));

        let argument = |name: &str, repeats| FunctionArgument { name: name.into(), description: format!("About {name}."), optional: repeats, repeats };
        let list = FunctionList { functions: vec![FunctionFacts {
            name: "AddThem".into(),
            origin: "Adder64.xll".into(),
            description: "Adds numbers.".into(),
            help_topic: "https://example.com/add".into(),
            arguments: vec![argument("first", false), argument("more", true)],
            ..FunctionFacts::default()
        }] };
        let (names, described) = functions_in_scope(&list);
        assert_eq!(names, ["AddThem"]);
        let card = FunctionCard::registered(&described[0], Some(4));
        assert_eq!(card.signature, ("AddThem(first, ".into(), "[more]".into(), ", ...)".into()));
        assert_eq!(card.argument, Some(("more".into(), false, "About more.".into())));
        assert_eq!((card.link, card.origin.as_str()), (Some(("https://example.com/add".into(), "Help")), "Adder64.xll"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_help_file_is_not_a_link() {
        let function = CallableDescriptor { name: "F".into(), help_topic: "MyFile.chm!100".into(), ..CallableDescriptor::default() };
        assert_eq!(FunctionCard::registered(&function, None).link, None);
        let script = CallableDescriptor { name: "F".into(), help_topic: "javascript:alert(1)".into(), ..CallableDescriptor::default() };
        assert_eq!(FunctionCard::registered(&script, None).link, None);
    }
}
