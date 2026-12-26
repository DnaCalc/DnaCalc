//! Where an add-in's task pane is: what the add-in asks for ("place:" in xlcall.h) and what the person changes.

use crate::office_panes::POINTS;
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, closure::Closure};
use serde_json::{Value, json};
use web_sys::{Element, PointerEvent};

/// Until the add-in has said a place, the pane is at the right and its cross closes it.
#[derive(Clone, Copy)]
pub(crate) struct PanePlace {
    said: RwSignal<Option<Said>>,
    /// In CSS pixels. The pane's edge changes it too.
    width: RwSignal<f64>,
    /// How far the person has dragged the floating pane, and where the pointer took it, less what it had moved.
    moved: RwSignal<(f64, f64)>,
    dragged: StoredValue<Option<(f64, f64)>>,
    tell: Callback<Value>,
}

#[derive(Clone, PartialEq)]
struct Said {
    visible: bool,
    floating: bool,
    /// In CSS pixels.
    width: f64,
    /// In points.
    height: f64,
}

impl PanePlace {
    /// `sizing` is set while the pointer holds the pane's edge. `tell` gets each change by the person.
    pub(crate) fn new(width: RwSignal<f64>, sizing: RwSignal<Option<(f64, f64)>>, tell: Callback<Value>) -> Self {
        let place = Self { said: RwSignal::new(None), width, moved: RwSignal::new((0., 0.)), dragged: StoredValue::new(None), tell };
        Effect::new(move |_| {
            let (now, held) = (width.get(), sizing.with(Option::is_some));
            if !held && place.said.with_untracked(|said| said.as_ref().is_some_and(|said| said.width != now)) {
                place.change(|said| said.width = now);
            }
        });
        place
    }

    pub(crate) fn asked(&self, asked: &Value) {
        let mut said = self.said.get_untracked().unwrap_or(Said { visible: true, floating: false, width: self.width.get_untracked(), height: 300. });
        said.visible = asked["visible"].as_bool().unwrap_or(said.visible);
        said.height = asked["height"].as_f64().filter(|height| *height > 0.).unwrap_or(said.height);
        said.width = asked["width"].as_f64().filter(|width| *width > 0.).map_or(said.width, |width| width / POINTS);
        let dock = asked["dock"].as_str();
        said.floating = dock.map_or(said.floating, |dock| dock == "floating");
        // Before the width, whose change is the person's when it isn't known here.
        let width = said.width;
        self.said.set(Some(said));
        self.width.set(width);
        // The edges that no pane has yet.
        if matches!(dock, Some("left" | "top" | "bottom")) {
            self.change(|_| {});
        }
    }

    /// The person changes the place, and the add-in hears all of it.
    fn change(&self, change: impl FnOnce(&mut Said)) {
        let Some(mut said) = self.said.get_untracked() else { return };
        change(&mut said);
        let dock = if said.floating { "floating" } else { "right" };
        let told = json!({ "event": "placed", "visible": said.visible, "dock": dock, "width": said.width * POINTS, "height": said.height });
        self.said.set(Some(said));
        self.tell.run(told);
    }

    /// The person closes the pane. Whether that hides it, as one does whose add-in decides its place.
    pub(crate) fn hide(&self) -> bool {
        self.change(|said| said.visible = false);
        self.said.with_untracked(Option::is_some)
    }

    pub(crate) fn hidden(&self) -> bool {
        self.said.with(|said| said.as_ref().is_some_and(|said| !said.visible))
    }

    pub(crate) fn floating(&self) -> bool {
        self.said.with(|said| said.as_ref().is_some_and(|said| said.floating))
    }

    pub(crate) fn height(&self) -> Option<String> {
        self.said.with(|said| said.as_ref().filter(|said| said.floating).map(|said| format!("{}px", said.height / POINTS)))
    }

    pub(crate) fn moved(&self) -> Option<String> {
        let (x, y) = self.moved.get();
        self.floating().then(|| format!("translate({x}px, {y}px)"))
    }

    /// The pointer goes down on the pane's title.
    pub(crate) fn take(&self, event: &PointerEvent) {
        let on = event.target().and_then(|target| target.dyn_into::<Element>().ok());
        if !self.floating() || event.button() != 0 || on.is_none_or(|on| on.closest("button").ok().flatten().is_some()) {
            return;
        }
        if let Some(title) = event.current_target().and_then(|title| title.dyn_into::<Element>().ok()) {
            let _ = title.set_pointer_capture(event.pointer_id());
        }
        let (x, y) = self.moved.get_untracked();
        self.dragged.set_value(Some((f64::from(event.client_x()) - x, f64::from(event.client_y()) - y)));
    }

    pub(crate) fn drag(&self, event: &PointerEvent) {
        if let Some((x, y)) = self.dragged.get_value() {
            self.moved.set((f64::from(event.client_x()) - x, f64::from(event.client_y()) - y));
        }
    }

    pub(crate) fn leave(&self) {
        self.dragged.set_value(None);
    }
}

/// Tell where the program's own window goes that fills `room`, in device pixels from the page's corner, each time that changes, and
/// when it can't be seen: a window stands over the page, so it goes while a menu or a dialog covers a part of its room.
pub(crate) fn follow_native(room: NodeRef<leptos::html::Div>, native: RwSignal<bool>, tell: impl Fn(Value) + Copy + 'static) {
    const EVERY: i32 = 100;
    let known = StoredValue::new(None::<Option<[f64; 4]>>);
    let look = Closure::<dyn FnMut()>::new(move || {
        let Some(Some(element)) = room.try_get_untracked() else { return };
        let (Some(window), at) = (web_sys::window(), element.get_bounding_client_rect()) else { return };
        let Some(document) = window.document() else { return };
        let (left, top, width, height) = (at.left(), at.top(), at.width(), at.height());
        // The pane's own edge, which a person drags, reaches into the room.
        let pane = element.parent_element();
        let free = |x: f64, y: f64| {
            let there = document.element_from_point((left + 1. + x * (width - 2.)) as f32, (top + 1. + y * (height - 2.)) as f32);
            there.is_some_and(|there| pane.as_ref().is_some_and(|pane| pane.contains(Some(&there))))
        };
        let steps = [0., 0.25, 0.5, 0.75, 1.];
        let seen = width > 2. && height > 2. && steps.iter().all(|x| steps.iter().all(|y| free(*x, *y)));
        let scale = window.device_pixel_ratio();
        let now = seen.then(|| [left, top, width, height].map(|side| (side * scale).round()));
        if known.get_value() != Some(now) {
            known.set_value(Some(now));
            // The whole pane, which the add-in can ask the height of.
            let whole = element.closest("aside").ok().flatten().map(|pane| pane.get_bounding_client_rect().height());
            tell(json!({ "event": "native", "rect": now, "pane": whole.filter(|_| now.is_some()) }));
        }
    });
    let look = StoredValue::new_local(look);
    let timer = StoredValue::new(None::<i32>);
    let stop = move || {
        if let (Some(window), Some(Some(timer))) = (web_sys::window(), timer.try_get_value()) {
            window.clear_interval_with_handle(timer);
        }
    };
    Effect::new(move |_| {
        if native.get() && timer.get_value().is_none() {
            let asked = look.with_value(|look| {
                web_sys::window()?.set_interval_with_callback_and_timeout_and_arguments_0(look.as_ref().unchecked_ref(), EVERY).ok()
            });
            timer.set_value(asked);
        }
    });
    on_cleanup(stop);
}
