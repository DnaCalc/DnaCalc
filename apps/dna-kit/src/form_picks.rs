//! Pointing at cells for the boxes of a form that somebody else made: the panes and dialog boxes of add-ins. A box that
//! takes cells says so with [`wire::PICKS`]. All of it stays in the page, where the add-in may still be waiting.

use crate::Session;
use crate::dialog::Picks;
use crate::range_pick::{self, PickKeys, RangePick, Taker};
use dna_forms::{Event, Form, Handle, Kind, Value, wire};
use dna_skin_runtime::commands::KeyInput;
use leptos::{prelude::*, web_sys::Element};

/// What the box called `id` takes, where it takes cells.
fn picks(form: &Form, id: &str) -> Option<Picks> {
    let control = form.controls.iter().find(|control| control.id == id && control.enabled && control.shown)?;
    let mark = control.marks.iter().find(|(name, _)| name == wire::PICKS)?;
    Some(if mark.1 == wire::PICKS_FORMULA { Picks::Formula } else { Picks::Cells })
}

fn text(form: &Form, id: &str) -> Option<String> {
    match &form.controls.iter().find(|control| control.id == id)?.value {
        Value::Text(text) => Some(text.clone()),
        _ => None,
    }
}

/// The pointing for one form.
#[derive(Clone, Copy)]
pub(crate) struct FormPicks {
    form: RwSignal<Option<Form>>,
    handle: Handle,
    /// The box with the focus that takes cells.
    at: Memo<Option<String>>,
    keys: StoredValue<Option<PickKeys>>,
    /// The person folded the window to the box.
    folded: RwSignal<bool>,
    /// The window stands beside the sheet: it never folds, and the rest of the page goes on.
    beside: bool,
    drawing: Memo<bool>,
}

impl FormPicks {
    /// `inside`: the window of the form, while it is open. `changed` hears that a box has another text.
    pub(crate) fn new(
        session: Session,
        form: RwSignal<Option<Form>>,
        handle: Handle,
        beside: bool,
        inside: impl Fn() -> Option<Element> + Copy + 'static,
        changed: impl Fn(Event) + Copy + Send + Sync + 'static,
    ) -> Self {
        let at = Memo::new(move |_| {
            let id = handle.focused().get()?;
            form.with(|form| picks(form.as_ref()?, &id)).map(|_| id)
        });
        let keys = StoredValue::new(None);
        Effect::new(move |_| {
            keys.set_value(None);
            if at.with(Option::is_none) {
                return;
            }
            let read = move |id: &str| form.with_untracked(|form| text(form.as_ref()?, id));
            keys.set_value(Some(range_pick::start(session, Taker {
                beside,
                inside: Box::new(inside),
                takes: Box::new(move || {
                    let id = at.try_get_untracked().flatten()?;
                    form.with_untracked(|form| picks(form.as_ref()?, &id)).map(|picks| (id, picks))
                }),
                text: Box::new(read),
                caret: Box::new(range_pick::page_caret),
                put: Box::new(move |id, text, end| {
                    let event = Event::Changed { id: id.to_owned(), value: Value::Text(text) };
                    keep(form, &event);
                    handle.put_caret(id, end);
                    changed(event);
                }),
                focus: Box::new(move || if let Some(id) = at.get_untracked() { handle.focus(&id) }),
            })));
            // The cells that the box names are outlined, typed or picked.
            let pick = session.local::<RangePick>();
            Effect::new(move |_| {
                let named = session.active_sheet().zip(session.summary()).and_then(|(own, summary)| {
                    let id = at.get()?;
                    let sheets: Vec<_> = summary.sheets.iter().map(|sheet| (sheet.sheet, sheet.name.clone())).collect();
                    range_pick::read(&form.with(|form| text(form.as_ref()?, &id))?, &sheets, own)
                });
                pick.outline(named.unwrap_or_default());
            });
        });
        let drawing = Memo::new(move |_| at.with(Option::is_some) && session.local::<RangePick>().drawing());
        Self { form, handle, at, keys, folded: RwSignal::new(false), beside, drawing }
    }

    /// Whether the window is folded to its box now.
    pub(crate) fn folds(self) -> bool {
        !self.beside && self.at.with(Option::is_some) && (self.folded.get() || self.drawing.get())
    }

    /// The form as it is to be drawn.
    pub(crate) fn drawn(self) -> Option<Form> {
        let folds = self.folds();
        self.form.with(|form| {
            let form = form.as_ref()?;
            Some(match self.at.get().filter(|_| folds) {
                Some(id) => form.folded_to(&id),
                None => form.clone(),
            })
        })
    }

    /// Whether the key was for the pointing.
    pub(crate) fn key(self, input: &KeyInput) -> bool {
        if self.keys.get_value().is_some_and(|keys| keys.key(input)) {
            return true;
        }
        let unfolds = matches!(input.key.as_str(), "Enter" | "Escape") && self.folded.get_untracked();
        if unfolds {
            self.folded.set(false);
        }
        unfolds
    }

    /// Whether the event was the button of a box, which nobody else hears. A text that the person typed is kept.
    pub(crate) fn hear(self, event: &Event) -> bool {
        if let Event::Unfolded { id } = event
            && self.form.with_untracked(|form| form.as_ref().is_some_and(|form| picks(form, id).is_some()))
        {
            self.handle.focus(id);
            if !self.beside {
                self.folded.update(|folded| *folded = !*folded);
            }
            return true;
        }
        keep(self.form, event);
        false
    }
}

/// Writes a new text of a box that takes cells into the form, whose next version comes only when the add-in answers.
fn keep(form: RwSignal<Option<Form>>, event: &Event) {
    let Event::Changed { id, value } = event else { return };
    let is = |control: &dna_forms::Control| control.id == *id && matches!(control.kind, Kind::Reference { .. }) && control.value != *value;
    if form.with_untracked(|form| form.as_ref().is_some_and(|form| form.controls.iter().any(is))) {
        form.update(|form| if let Some(control) = form.as_mut().and_then(|form| form.controls.iter_mut().find(|control| is(control))) {
            control.value = value.clone();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_p1ef1__a_form_from_outside_says_which_boxes_take_cells() {
        let form = wire::form(r#"{ "width": 200, "height": 90, "controls": [
            { "id": "name", "kind": "text", "place": [6,6,90,18], "value": "x" },
            { "id": "cells", "kind": "text", "place": [6,30,90,18], "picks": "reference", "value": "$A$1" },
            { "id": "off", "kind": "text", "place": [6,54,90,18], "picks": "formula", "enabled": false }] }"#).unwrap();
        assert_eq!(["name", "cells", "off", "none"].map(|id| picks(&form, id)), [None, Some(Picks::Cells), None, None]);
        assert_eq!(text(&form, "cells").as_deref(), Some("$A$1"));
        let folded = form.folded_to("cells");
        assert_eq!((folded.width, folded.height, picks(&folded, "cells"), picks(&folded, "name")), (200., 27., Some(Picks::Cells), None));
    }
}
