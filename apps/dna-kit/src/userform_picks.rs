//! Pointing at cells for the RefEdit of a workbook's own form. The form runs in the workbook's runtime and its window is
//! userform.js's: that says which box has the focus and what it holds (`dnacalc-form-picks`), and hears what the person
//! pointed at (`dnacalc-form-pick`), which goes to the form as the turns `pick` and `fold`.

use crate::Session;
use crate::dialog::Picks;
use crate::range_pick::{self, PickKeys, RangePick, Taker};
use leptos::wasm_bindgen::{JsCast, JsValue, closure::Closure};
use leptos::{prelude::*, web_sys, web_sys::{Element, HtmlElement}};
use serde::Deserialize;
use serde_json::json;

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Told {
    name: String,
    folded: bool,
    selection: (i32, i32),
    text: String,
}

#[derive(Deserialize)]
struct Message {
    form: u64,
    picks: Option<Told>,
}

/// The box that takes cells, with the text it has here. The form's own answer to a pick comes later.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    form: u64,
    told: Told,
    /// The texts sent that the form has not told back yet.
    sent: Vec<String>,
}

impl Shown {
    fn new(form: u64, told: Told) -> Self {
        Self { form, told, sent: Vec::new() }
    }

    /// What is shown once the form has told `told`: an answer to an earlier pick doesn't take back a later one.
    fn hears(mut self, told: Told) -> Self {
        match self.sent.iter().position(|sent| *sent == told.text) {
            Some(at) if at + 1 < self.sent.len() && self.told.name == told.name => {
                self.sent.drain(..=at);
                self.told.folded = told.folded;
                self
            }
            _ => Self::new(self.form, told),
        }
    }
}

fn window_of(form: u64) -> Option<Element> {
    document().query_selector(&format!(".dnacalc-uf-window[data-form='{form}']")).ok().flatten()
}

fn send(form: u64, turn: &str) {
    let init = web_sys::CustomEventInit::new();
    init.set_detail(&JsValue::from_str(&json!({ "form": form, "turn": turn }).to_string()));
    if let Ok(event) = web_sys::CustomEvent::new_with_event_init_dict("dnacalc-form-pick", &init) {
        let _ = window().dispatch_event(&event);
    }
}

/// Listens for the forms of the page. The shell mounts it once.
pub fn mount(session: Session) {
    let shown = RwSignal::new(None::<Shown>);
    let hear = Closure::<dyn Fn(web_sys::CustomEvent)>::new(move |event: web_sys::CustomEvent| {
        let Some(Message { form, picks }) = event.detail().as_string().and_then(|text| serde_json::from_str(&text).ok()) else { return };
        let now = shown.get_untracked();
        match (now, picks) {
            (Some(now), Some(told)) if now.form == form => shown.set(Some(now.hears(told))),
            (_, Some(told)) => shown.set(Some(Shown::new(form, told))),
            (Some(now), None) if now.form == form => shown.set(None),
            _ => {}
        }
    });
    let _ = window().add_event_listener_with_callback("dnacalc-form-picks", hear.as_ref().unchecked_ref());
    let hear = StoredValue::new_local(hear);
    on_cleanup(move || {
        hear.try_with_value(|hear| window().remove_event_listener_with_callback("dnacalc-form-picks", hear.as_ref().unchecked_ref()));
    });
    let at = Memo::new(move |_| shown.with(|shown| shown.as_ref().map(|shown| (shown.form, shown.told.name.clone()))));
    Effect::new(move |_| {
        if let Some((form, name)) = at.get() {
            take(session, shown, form, name);
        }
    });
}

/// Pointing for one box, until another one has the focus.
fn take(session: Session, shown: RwSignal<Option<Shown>>, form: u64, name: String) {
    // The page's own element for the box, which has the keys.
    let focused = StoredValue::new_local(document().active_element().and_then(|element| element.dyn_into::<HtmlElement>().ok()));
    let keys: PickKeys = range_pick::start(session, Taker {
        beside: false,
        inside: Box::new(move || window_of(form)),
        takes: Box::new(move || Some((name.clone(), Picks::Sheet))),
        text: Box::new(move |_| shown.with_untracked(|shown| shown.as_ref().map(|shown| shown.told.text.clone()))),
        caret: Box::new(move || shown.with_untracked(|shown| {
            let (from, length) = shown.as_ref()?.told.selection;
            Some((from.try_into().ok()?, (from + length).try_into().ok()?))
        })),
        put: Box::new(move |_, text, end| {
            let turn = format!("pick\t{end}\t{text}");
            shown.update(|shown| if let Some(shown) = shown {
                shown.told.selection = (end as i32, 0);
                shown.told.text.clone_from(&text);
                shown.sent.push(text);
            });
            send(form, &turn);
        }),
        focus: Box::new(move || {
            if let Some(element) = focused.get_value() {
                let _ = element.focus();
            }
        }),
    });
    let listener = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(move |event: web_sys::KeyboardEvent| {
        let target = event.target().and_then(|target| target.dyn_into::<web_sys::Node>().ok());
        if window_of(form).is_some_and(|window| window.contains(target.as_ref())) && keys.key(&crate::session::key_input(&event)) {
            // Its code hears the key as 0, after the new text, as in Excel.
            let held = i32::from(event.shift_key()) + 2 * i32::from(event.ctrl_key());
            send(form, &format!("key\tkeydown\t0\t{held}"));
            event.prevent_default();
            event.stop_propagation();
        }
    });
    let _ = document().add_event_listener_with_callback_and_bool("keydown", listener.as_ref().unchecked_ref(), true);
    let listener = StoredValue::new_local(listener);
    on_cleanup(move || {
        listener.try_with_value(|listener| {
            document().remove_event_listener_with_callback_and_bool("keydown", listener.as_ref().unchecked_ref(), true)
        });
    });
    let pick = session.local::<RangePick>();
    // The cells that the box names are outlined, typed or picked.
    Effect::new(move |_| {
        let named = session.active_sheet().zip(session.summary()).and_then(|(own, summary)| {
            let sheets: Vec<_> = summary.sheets.iter().map(|sheet| (sheet.sheet, sheet.name.clone())).collect();
            shown.with(|shown| range_pick::read(&shown.as_ref()?.told.text, &sheets, own))
        });
        pick.outline(named.unwrap_or_default());
    });
    // The form folds out of the way of a mouse that draws over cells, and comes back.
    let drawing = Memo::new(move |_| pick.drawing());
    Effect::new(move |folded_here: Option<bool>| {
        let drawing = drawing.get();
        let folded = shown.with_untracked(|shown| shown.as_ref().is_some_and(|shown| shown.told.folded));
        match (drawing, folded_here == Some(true)) {
            (true, false) if !folded => {
                send(form, "fold\t1");
                true
            }
            (false, true) => {
                send(form, "fold\t0");
                false
            }
            (_, here) => here && drawing,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_p1ef1__a_late_answer_does_not_take_back_a_later_pick() {
        let told = |text: &str| Told { name: "RefEdit1".into(), folded: false, selection: (4, 0), text: text.into() };
        let mut shown = Shown::new(1, told("$A$3"));
        shown.sent = vec!["$A$1".into(), "$A$2".into(), "$A$3".into()];
        let after = shown.hears(told("$A$1"));
        assert_eq!((after.told.text.as_str(), after.sent.len()), ("$A$3", 2));
        // The last one, or what the form made of it itself, is as the form says.
        assert_eq!(after.clone().hears(told("$A$3")), Shown::new(1, told("$A$3")));
        assert_eq!(after.hears(told("Total")), Shown::new(1, told("Total")));
    }
}
